"""The questions a decision model is asked, and how its answers become a ranking of steps.

Pure functions, no network and no labels: decide.py builds requests with them, report.py reads
the answers with them. Each design has a name and a version; a change to any question's wording,
to the order rule or to how answers are read makes a new version, and results of different
versions are never pooled.

    A  one call: is each step needed (a `noul` each), and which step is the first cause (`choice`).
       A trace of more than 255 steps is read in windows that overlap, then in a final call
       among the windows' best steps.
    B  A, with the matched passed run in the state, and a question on the first difference that
       matters.
    C  "reasoning" questions on each step of an agent: is its decision supported by what it had
       seen, does it contradict an earlier result, does a system's answer contradict another,
       did it hand something over wrong. A step's score is its worst answer.
    D  a cascade: A on a cheap model; accept its first cause when it is sure, else the main
       model reads only the top k steps (see decide.py).

Option order: a model may prefer some positions, so the options of every choice, and the order
of the questions, are shuffled by a seed. The steps in the state always stay in time order.
"""

import random

MAX_OPTIONS = 255  # the most options some models take in one choice
WINDOW, OVERLAP, KEEP_PER_WINDOW = 200, 50, 5
NONE = "none"

# ---------------------------------------------------------------- wording, by version

FIRST_CAUSE = {
    "A1": "The run failed its final check. Which step is the earliest cause of that: had this step "
          "gone differently, the run would have passed? It can be a step of an agent or an answer "
          "of a system.",
    # Hinted: names kinds of failure. They are general, but they fit our planted faults, so A2
    # is chosen over A1 only if it wins on development, and the risk is reported.
    "A2": "The run failed its final check. Which step is the earliest cause of that: had this step "
          "gone differently, the run would have passed? A system can answer wrongly: report a change "
          "it never made, give an old value, or fail. An agent can believe a wrong answer, pass on a "
          "wrong fact, or stop before the work is done.",
    "B1": "failed_run failed its final check; passed_run, the same task by the same team, passed it. "
          "Which step of failed_run is the earliest cause of the failure: had it gone differently, "
          "failed_run would have passed? The first difference from passed_run that matters is a "
          "good candidate, but not every difference matters.",
}
NEED = {
    "instructions": "Must someone read step {sid} to explain why the run failed its final check?",
    "criteria": {"true": "Yes: it is a cause, or evidence for or against a cause.",
                 "false": "No: it is routine and can be skipped."},
}
FIRST_DIFFERENCE = ("Which step of failed_run is the first one that differs from passed_run in a "
                    "way that matters for the final check?")
WINDOW_NOTE = (" Only steps {first} to {last} are options here; if the cause is not among them, "
               "answer none.")

# Design C: (question, which steps, instructions, true, false, which answer is bad).
REASONING = [
    ("supported", "decision", "Look at step {sid}. Is what its agent decides or claims there "
     "supported by what that agent had seen in earlier steps?",
     "Supported: earlier steps show it.",
     "Not supported: no earlier step shows it, or one shows otherwise.", "false"),
    ("contradicts", "agent", "Does step {sid} contradict the result of an earlier step?",
     "Yes, it contradicts an earlier result.", "No contradiction.", "true"),
    ("conflict", "tool_call", "Does what the system answered in step {sid} contradict what a "
     "system answered in another step, or the final check?",
     "Yes, the answers disagree.", "No, they agree or are unrelated.", "true"),
    ("handover", "handover", "Does step {sid} pass on something wrong, or leave out something "
     "the receiver needs?", "Yes, it passes on something wrong or incomplete.",
     "No, what it passes on is right and enough.", "true"),
]
DECISION_KINDS = {"model_call", "reasoning", "handoff", "message", "report", "delegation",
                  "finish", "idle"}
HANDOVER_KINDS = {"handoff", "message", "report", "delegation"}
C_THRESHOLD = 0.5  # a step at or above it counts as a likely cause; set on development only

# Design E (the second experiment, PLAN2.md): C's questions, with an independent passed run of the
# same task and team in the state. E1 asks nothing else. E2 also asks this about each agent step.
DIFFERS = ("differs", "agent", "passed_run did the same task and passed. Is step {sid} a difference "
           "from passed_run that matters for the final check?",
           "Yes, a difference that can change whether the check passes.",
           "No: passed_run did the same, or the difference doesn't matter.", "true")
PASSED_NOTE = ("passed_run is another run of the same task by the same team, which passed. Not every "
               "difference matters.")

VERSIONS = {"A": ["A1", "A2"], "B": ["B1"], "C": ["C1"], "D": ["D1"], "E": ["E1", "E2"]}


def state_e(case, passed):
    """Design E's state: the failed run as in A and C, then the matched passed run and its note."""
    return {**case["state"], "note": PASSED_NOTE,
            "passed_run": {s["id"]: f"[{s['agent']}] {s['text']}" for s in passed}}


def asked_of_steps(version):
    """The questions about each step that a version asks."""
    return [*REASONING, DIFFERS] if version == "E2" else REASONING


# ---------------------------------------------------------------- order


def shuffled(items, seed, salt):
    """`items` in an order fixed by the seed and the salt (the case and the question)."""
    out = list(items)
    random.Random(f"{seed}:{salt}").shuffle(out)
    return out


def ordered_dict(pairs, seed, salt):
    return dict(shuffled(pairs, seed, salt))


# ---------------------------------------------------------------- questions


def need_questions(ids):
    return {f"need_{sid}": {"type": "noul",
                            "instructions": NEED["instructions"].format(sid=sid),
                            "criteria": dict(NEED["criteria"])} for sid in ids}


def first_cause(ids, version, seed, salt, window=None, name="first_cause", text=None):
    instructions = text or FIRST_CAUSE[version]
    options = [(sid, f"{sid} is the earliest cause.") for sid in ids]
    if window:
        instructions += WINDOW_NOTE.format(first=window[0], last=window[-1])
        options.append((NONE, "The earliest cause is not among these steps."))
    return {name: {"type": "choice", "instructions": instructions,
                   "criteria": ordered_dict(options, seed, f"{salt}:{name}")}}


def windows(ids, size=WINDOW, overlap=OVERLAP):
    """Overlapping windows of step ids; one window when they fit in one choice."""
    if len(ids) <= MAX_OPTIONS:
        return [ids]
    step, out = size - overlap, []
    for start in range(0, len(ids), step):
        out.append(ids[start:start + size])
        if start + size >= len(ids):
            break
    return out


def calls_a(case, cid, version, seed, done):
    """The calls design A still needs: {call name: questions}. `done` maps a call name to its
    answers, so a windowed trace asks its final call once every window is answered."""
    ids = [s["id"] for s in case["steps"]]
    parts = windows(ids)
    if len(parts) == 1:
        qs = {**need_questions(ids), **first_cause(ids, version, seed, cid)}
        return {"all": ordered_dict(qs.items(), seed, f"{cid}:order")}
    out = {}
    for n, part in enumerate(parts):
        qs = {**need_questions(part), **first_cause(part, version, seed, f"{cid}:w{n}", window=part)}
        out[f"w{n}"] = ordered_dict(qs.items(), seed, f"{cid}:w{n}:order")
    if all(name in done for name in out):
        best = finalists(done, parts)
        return {"final": first_cause(best, version, seed, f"{cid}:final")}
    return {name: qs for name, qs in out.items() if name not in done}


def finalists(done, parts):
    """The best steps of every window, in time order, at most MAX_OPTIONS."""
    order = {sid: i for i, sid in enumerate(sid for part in parts for sid in part)}
    best = set()
    for n in range(len(parts)):
        probs = choice_probs(done[f"w{n}"].get("first_cause"))
        top = [s for s, _ in sorted(probs.items(), key=lambda kv: -kv[1]) if s != NONE]
        best |= set(top[:KEEP_PER_WINDOW])
    return sorted(best, key=order.get)[:MAX_OPTIONS]


def calls_b(case, cid, version, seed):
    ids = ["f" + s["id"][1:] for s in case["steps"]]
    if len(ids) > MAX_OPTIONS:
        return {}
    qs = {**need_questions(ids), **first_cause(ids, version, seed, cid),
          **first_cause(ids, version, seed, cid, name="first_difference", text=FIRST_DIFFERENCE)}
    return {"all": ordered_dict(qs.items(), seed, f"{cid}:order")}


def reasoning_targets(step, kind):
    if step["agent"] == "run":
        return False
    return {"agent": True, "decision": step["kind"] in DECISION_KINDS,
            "tool_call": step["kind"] == "tool_call",
            "handover": step["kind"] in HANDOVER_KINDS}[kind]


def calls_c(case, cid, version, seed, per_call=250):
    qs = {}
    for s in case["steps"]:
        for name, kind, text, yes, no, _ in asked_of_steps(version):
            if reasoning_targets(s, kind):
                qs[f"{name}_{s['id']}"] = {"type": "noul", "instructions": text.format(sid=s["id"]),
                                           "criteria": {"true": yes, "false": no}}
    items = shuffled(qs.items(), seed, f"{cid}:order")
    return {f"part{n}": dict(items[i:i + per_call]) for n, i in enumerate(range(0, len(items), per_call))}


# ---------------------------------------------------------------- reading answers


def choice_probs(answer):
    """{option: probability} of a choice answer; the chosen option alone when no
    probabilities came back (then with its confidence, or 1)."""
    if not answer or answer.get("type") != "choice":
        return {}
    probs = answer.get("probabilities")
    if probs:
        return {k: float(v) for k, v in probs.items()}
    return {answer["choice"]: float(answer.get("confidence") or 1.0)}


def noul(answer):
    if not answer or answer.get("type") != "noul":
        return None
    return float(answer["noul"])


def rank(ids, first, need):
    """Steps by the first-cause probability, then by need, then earliest first."""
    pos = {sid: i for i, sid in enumerate(ids)}
    return sorted(ids, key=lambda s: (-first.get(s, 0.0), -(need.get(s) or 0.0), pos[s]))


def read_a(case, answers, prefix="s", question="first_cause"):
    """A's (or B's) answers on one case: {ranking, top, confidence, need, probs}. `answers` maps
    a call name to that call's answers."""
    ids = [prefix + s["id"][1:] for s in case["steps"]]
    need, first = {}, {}
    windowed = "final" in answers
    for name, got in answers.items():
        for q, a in got.items():
            if q.startswith("need_"):
                need[q[5:]] = noul(a)
        if not windowed or name == "final":
            for k, p in choice_probs(got.get(question)).items():
                if k != NONE:
                    first[k] = max(first.get(k, 0.0), p)
    ranking = [("s" + sid[1:]) for sid in rank(ids, first, need)]
    top = ranking[0] if first else None
    return {"ranking": ranking, "top": top,
            "confidence": first.get(prefix + top[1:], 0.0) if top else 0.0,
            "need": {("s" + k[1:]): v for k, v in need.items()},
            "probs": {("s" + k[1:]): v for k, v in first.items()}}


def read_c(case, answers, threshold=C_THRESHOLD):
    """C's answers: a step's score is its worst answer (1 - supported, else the bad side's
    probability). Ranked: steps at or above the threshold in time order, then the rest by score."""
    bad_side = {name: bad for name, *_, bad in [*REASONING, DIFFERS]}
    score = {}
    for got in answers.values():
        for q, a in got.items():
            name, sid = q.split("_", 1)
            p = noul(a)
            if p is None:
                continue
            worst = 1 - p if bad_side[name] == "false" else p
            score[sid] = max(score.get(sid, 0.0), worst)
    ids = [s["id"] for s in case["steps"]]
    above = [s for s in ids if score.get(s, 0.0) >= threshold]
    rest = sorted((s for s in ids if s not in above), key=lambda s: (-score.get(s, 0.0), ids.index(s)))
    ranking = above + rest
    top = ranking[0] if score else None
    return {"ranking": ranking, "top": top, "confidence": score.get(top, 0.0) if top else 0.0,
            "scores": score}
