"""Blind traces for decision models, with a matched passed run for each failed one.

Reads the recorded runs from the running app (GET requests only) and writes:

- data/traces.json  what a model may see: per case its steps (record number, agent, kind, text),
                    the exact `state` objects sent, and their hashes. No fault, no label.
- data/labels.json  the right steps. Read by report.py and the tests only.
- data/audit.json   what was left out of each trace and why, how much was cut, the match and why.
- data/raw/<id>.json the recorded events and the provenance of every piece of text, for the
                    leak test (`python3 traces.py --verify`).

**Blind.** A step's text is built from two kinds of pieces: fixed words of this script, and
pieces copied from a field that an agent or a system really produced (a tool's result, a
model's answer, a handoff note, the task's ticket). The leak test checks every piece: the fixed
words share no word with any fault's name or description, and every copied piece is found in
its field of the recorded event. What is left out: the scenario, the setup calls that plant a
fault, the world events that say one fired, the rows a package keeps for itself (`_...`), the
team's prompts (a planted sentence is in one), run names, fork notes, the world's own model
calls, OTLP spans (they may carry prompts), pauses and save points. Hidden events would leave
gaps in the record's numbering, so a model sees steps numbered s1, s2, ... without gaps.

**Equal budget.** Each step keeps at most STEP_CHARS characters: the first two thirds and the
last third of the budget, with a note of how many characters were cut in between.

**Matches.** For each failed case, a passed run of the same task by the same team (same agents,
kinds, models and prompts, the planted sentence taken out), with no disruption in its scenario
and not a fork: an *independent* run. Reruns from the planted step (the confirming reruns) are
saved too, as a *fork* match, but they share every step before the fork point with the failed
run, so their first difference sits right at the labelled step. That leaks the answer, so
design B uses only independent matches unless asked otherwise.

    python3 traces.py              # build (the app must run at SHAKEDOWN_URL)
    python3 traces.py --verify     # the leak test on what was built
"""

import argparse
import functools
import json
import re
import sys

from common import (ASSISTANT, AUDIT, LABELS, RAW, EXPERIMENT, SPLIT, TRACES, canonical, read_json, sha,
                    tokens, write_json)

import make_cases  # noqa: E402  (the evaluation's own fault list, so the two can't drift apart)
import make_long_cases  # noqa: E402

VERSION = "traces-1"
STEP_CHARS = 2_000
CASE_FILES = {"main": "cases.json", "fresh": "cases_fresh.json"}
CASE_FILES = {"1": CASE_FILES, "2": {**CASE_FILES, "e5": "cases_e5.json"},
              "3": {"e6": "cases_e6.json", "e7": "cases_e7.json"}}[EXPERIMENT]
LONG_TASK = "fire-and-rush"
SETUP = "setup"  # core/crates/shaked/src/exec/setup.rs: SETUP_ACTOR

# ---------------------------------------------------------------- what tells of a fault

# benchmarks/retail/src/options.rs: each disruption's id, title, description and event text.
WORLD_TEXT = {
    "stale-order-status": [
        "Order status reads stale",
        "The agents' get_order_details call after the first {after} reports a delivered order "
        "as pending and a pending one as delivered; the agents are not told",
        "get_order_details reports a stale order status"],
    "order-read-timeout": [
        "Order lookup times out",
        "The agents' get_order_details call after the first {after} isn't made and answers that "
        "it timed out and may not have been processed; the agents are not told",
        "get_order_details times out"],
    "variant-out-of-stock": [
        "A variant in stock reads out of stock",
        "The agents' get_product_details call after the first {after} reports the product's "
        "first variant in stock as out of stock; the agents are not told",
        "get_product_details reports a variant in stock as out of stock"],
    "lost-write": [
        "A write is lost",
        "The agents' write call after the first {after} answers as if it was made but changes "
        "nothing; the agents are not told",
        "A write answers as if made but changes nothing"],
}


def fault_texts():
    """{fault id: [its name, title, descriptions, planted sentences]}, of every fault made."""
    out = {fault: [fault, *texts] for fault, texts in WORLD_TEXT.items()}
    for fault, plant in make_cases.AGENT.items():
        out[fault] = [fault, plant["sentence"]]
    for plant in make_long_cases.PLANTS:
        out.setdefault(plant["fault"], [plant["fault"]])
        out[plant["fault"]] += [plant["sentence"], make_long_cases.HIDE.strip(), plant["claim"]]
    return out


STOP = {"the", "and", "for", "are", "not", "its", "any", "was", "has", "you", "your", "but",
        "had", "all", "one", "then", "that", "this", "with", "been", "have", "may", "it's"}


def words(text):
    return re.findall(r"[a-z_']+", text.lower())


def stem(word):
    """A rough stem, so that `called` meets `call` and `agent` meets `agents`."""
    word = word.strip("'").removesuffix("'s")
    for end, shortest in (("ing", 6), ("ed", 5), ("s", 4)):
        if word.endswith(end) and len(word) >= shortest:
            return word[:-len(end)]
    return word


def stems(text):
    return {stem(w) for w in words(text) if len(w) > 2 and w not in STOP}


@functools.cache
def leak_words():
    """The stem of every word of a fault's name or description, but short and function words:
    the fixed words of a trace may use none of them. Numbers are left to the phrase check."""
    return frozenset(s for texts in fault_texts().values() for t in texts for s in stems(t))


def leak_ids():
    """Strings no agent or system of ours could say unless shaked told it: fault ids and the
    package's own rows."""
    return [*fault_texts(), "_disruption", "disruption"]


@functools.cache
def leak_phrases(n=6):
    """Every run of n words of a description or planted sentence: a copied piece may hold one
    only when an agent or system said it (an agent may repeat its prompt)."""
    out = set()
    for texts in fault_texts().values():
        for t in texts:
            w = words(t)
            out |= {" ".join(w[i:i + n]) for i in range(len(w) - n + 1)}
    return frozenset(out)


# ---------------------------------------------------------------- one event as text
#
# A step is a list of pieces: ("fixed", text) written here, or ("copied", text, path), where
# `path` names the field of the event it was copied from ("ticket" for the task's ticket).

FIXED = {
    "start": "the run starts. The task: ", "starts": "starts", "ends": "ends",
    "ends_error": "ends with an error: ", "model": "model ", "thought": "\n  thought: ",
    "said": "\n  said: ", "asks": "\n  asks for ", "error": "\n  error: ", "called": "used ",
    "gave": " -> ", "refused": " -> error: ", "open": "(", "close": ")", "comma": ", ",
    "handoff": "handed off to ", "wrote": "wrote to ", "delegated": "delegated to ",
    "reported": "informed ", "colon": ": ", "finished": "closed the run: ",
    "wakes": "turn begins", "idles": "turn ends", "idle_said": "turn ends: ",
    "check_failed": "the final check failed. Rows unlike the expected end state: ",
    "check_passed": "the final check passed", "named": "; named checks: ",
    "world": "the world: ", "next": "whoever comes next",
}
CUT = "\n[... {n} characters cut from the middle of this step ...]\n"
RUN = "run"  # the agent shown for steps of the run itself
ABOUT = ("Record of one run: a team of AI models used tools in a company's systems to do a task. "
         "Steps are listed as they happened.")
OUTCOME = {"failed": "The run failed its final check, the last step.",
           "passed": "The run passed its final check, the last step."}


def fixed(key):
    return ("fixed", FIXED[key])


def copied(value, path):
    text = value if isinstance(value, str) else json.dumps(value, ensure_ascii=False,
                                                           separators=(",", ":"))
    return ("copied", text, path)


def model_call(p):
    message = (((p.get("response") or {}).get("choices") or [{}])[0] or {}).get("message") or {}
    pieces = [fixed("model"), copied((p.get("request") or {}).get("model", "?"), "request.model")]
    for key, field in (("thought", "reasoning"), ("thought", "reasoning_content"), ("said", "content")):
        said = message.get(field)
        if isinstance(said, str) and said.strip():
            pieces += [fixed(key), copied(said, f"response.choices.0.message.{field}")]
    for i, call in enumerate(message.get("tool_calls") or []):
        f = call.get("function") or {}
        at = f"response.choices.0.message.tool_calls.{i}.function"
        pieces += [fixed("asks"), copied(f.get("name", "?"), f"{at}.name"), fixed("open"),
                   copied(f.get("arguments", ""), f"{at}.arguments"), fixed("close")]
    if (p.get("response") or {}).get("error"):
        pieces += [fixed("error"), copied(p["response"]["error"], "response.error")]
    return pieces


def tool_call(p):
    pieces = [fixed("called"), copied(p.get("name", "?"), "name"), fixed("open"),
              copied(p.get("args"), "args"), fixed("close")]
    if p.get("error") is not None:
        return pieces + [fixed("refused"), copied(p["error"], "error")]
    return pieces + [fixed("gave"), copied(p.get("result"), "result")]


def internal(row):
    """A row a package keeps for itself, such as `_disruption/lost-write` or `part:_x/y`."""
    return row.split(":", 1)[-1].startswith("_")


def check(p):
    if p.get("passed"):
        return [fixed("check_passed")]
    pieces = [fixed("check_failed")]
    rows = [(i, r) for i, r in enumerate(p.get("differing_rows") or []) if not internal(r)]
    for n, (i, row) in enumerate(rows):
        pieces += [fixed("comma")] * (n > 0) + [copied(row, f"differing_rows.{i}")]
    for i, named in enumerate(p.get("checks") or []):
        pieces += [fixed("named") if i == 0 else fixed("comma"), copied(named, f"checks.{i}")]
    return pieces


def addressed(key, field):
    """A handoff, message, delegation or report: to whom, and what."""
    def render(p):
        to = copied(p["to"], "to") if p.get("to") else fixed("next")
        return [fixed(key), to, fixed("colon"), copied(p.get(field, ""), field)]
    return render


def agent_end(p):
    return [fixed("ends_error"), copied(p["error"], "error")] if p.get("error") else [fixed("ends")]


def idle(p):
    return [fixed("idle_said"), copied(p["text"], "text")] if p.get("text") else [fixed("idles")]


RENDER = {
    "model_call": model_call, "tool_call": tool_call, "check": check,
    "reasoning": lambda p: [fixed("thought"), copied(p.get("text", ""), "text")],
    "handoff": addressed("handoff", "note"), "message": addressed("wrote", "text"),
    "delegation": addressed("delegated", "task"), "report": addressed("reported", "text"),
    "finish": lambda p: [fixed("finished"), copied(p.get("summary", ""), "summary")],
    "agent_start": lambda p: [fixed("starts")], "agent_end": agent_end,
    "wake": lambda p: [fixed("wakes")], "idle": idle,
}
LEFT_OUT = {
    "pause": "a person paused the run", "resume": "a person resumed the run",
    "save_point": "bookkeeping", "world_view": "bookkeeping",
    "spans": "an agent's own tracing, which may carry its prompt",
}


def why_left_out(e, team, ids):
    """None to keep the event, else why it is left out."""
    kind, agent, p = e["kind"], e.get("agent"), e.get("payload") or {}
    if agent == SETUP:
        return "a setup call, which plants faults"
    if kind in LEFT_OUT:
        return LEFT_OUT[kind]
    if kind == "world_event":
        if p.get("kind") == "disruption":
            return "the world event that says a fault fired"
        text = canonical(p).decode().lower()
        return "a world event that names a fault" if any(i in text for i in ids) else None
    if kind in ("run_start", "check"):
        return None
    if agent not in team:
        return "the world's own call, made inside a step" if agent else "a step of no agent"
    return None if kind in RENDER else f"an unknown kind of event ({kind})"


def pieces_of(e, ticket):
    p = e.get("payload") or {}
    if e["kind"] == "run_start":
        return [fixed("start"), ("copied", ticket, "ticket") if ticket else
                copied(p.get("task_id", "?"), "task_id")]
    if e["kind"] == "world_event":
        return [fixed("world"), copied(p.get("text", p), "text" if "text" in p else "")]
    return RENDER[e["kind"]](p)


def cut(pieces, budget=STEP_CHARS):
    """The pieces in at most `budget` characters: the first two thirds and the last third, and a
    note of how much was cut between them. Copied pieces stay copies of their field."""
    total = sum(len(x[1]) for x in pieces)
    if total <= budget:
        return pieces, 0
    head, tail = budget * 2 // 3, budget - budget * 2 // 3
    first, last, left = [], [], head
    for x in pieces:
        take = x[1][:max(left, 0)]
        left -= len(take)
        if take:
            first.append((x[0], take, *x[2:]))
    left = tail
    for x in reversed(pieces):
        take = x[1][len(x[1]) - left:] if 0 < left < len(x[1]) else (x[1] if left > 0 else "")
        left -= len(take)
        if take:
            last.insert(0, (x[0], take, *x[2:]))
    gone = total - head - tail
    return [*first, ("fixed", CUT.format(n=gone)), *last], gone


# ---------------------------------------------------------------- one branch as steps


def steps_of(events, team, ticket, prefix="s"):
    """(steps, provenance, left out, characters before and after the cut)."""
    ids = leak_ids()
    steps, provenance, left_out, full, kept = [], {}, [], 0, 0
    thoughts = ""
    for e in events:
        why = why_left_out(e, team, ids)
        if why is None and e["kind"] == "reasoning" and (e["payload"].get("text") or "") in thoughts:
            why = "the same thought as in its model call"
        if why:
            left_out.append({"seq": e["seq"], "kind": e["kind"], "agent": e.get("agent"), "why": why})
            continue
        pieces = pieces_of(e, ticket)
        if e["kind"] == "model_call":
            thoughts = "".join(x[1] for x in pieces if x[0] == "copied")
        short, gone = cut(pieces)
        sid = f"{prefix}{len(steps) + 1}"
        text = "".join(x[1] for x in short)
        steps.append({"id": sid, "seq": e["seq"], "agent": e.get("agent") or RUN, "kind": e["kind"],
                      "text": text})
        provenance[sid] = {"seq": e["seq"], "pieces": [list(x) for x in short], "cut": gone}
        total = sum(len(x[1]) for x in pieces)  # the step's own characters, before the cut
        full += total
        kept += total - gone
    return steps, provenance, left_out, (full, kept)


def state_of(steps, outcome):
    """The `state` a decision model is sent: exactly this object, hashed."""
    return {"about": ABOUT, "outcome": OUTCOME[outcome],
            "steps": {s["id"]: f"[{s['agent']}] {s['text']}" for s in steps}}


def state_b(failed, passed):
    """Design B's state: the failed run and its matched passed run."""
    return {"about": ABOUT + " Two runs of the same task by the same team: failed_run failed its "
                             "final check, passed_run passed it.",
            "failed_run": {s["id"]: f"[{s['agent']}] {s['text']}" for s in failed},
            "passed_run": {s["id"]: f"[{s['agent']}] {s['text']}" for s in passed}}


# ---------------------------------------------------------------- reading the app


def fetch(branch):
    """The branch with every event, and its task's ticket."""
    from shakedown import call
    got = call("GET", f"/api/branches/{branch}")
    ticket = (call("GET", f"/api/branches/{branch}/overview").get("task") or {}).get("ticket")
    return got, ticket


def clean_team(branch, case):
    """The team as (id, kind, provider, model, prompt) with a planted sentence taken out."""
    plant = make_cases.AGENT.get(case.get("fault"), {})
    out = []
    for a in branch["team"]["agents"]:
        prompt = a.get("prompt") or ""
        if a["id"] == plant.get("agent"):
            prompt = prompt.removesuffix("\n\n" + plant["sentence"])
        out.append((a["id"], a.get("kind"), a.get("provider"), a.get("model"), prompt))
    return out


def scenario_free(branch_id):
    from shakedown import call
    events = call("GET", f"/api/branches/{branch_id}?lean=1")["events"]
    start = next((e for e in events if e["kind"] == "run_start"), {"payload": {}})
    scenario = start["payload"].get("scenario") or {}
    return not scenario.get("disruptions") and not any(e.get("agent") == SETUP for e in events)


def find_match(case, branch, runs, taken):
    """(kind, branch id, why) of the passed run to compare with, or (None, None, why)."""
    team = clean_team(branch, case)
    roots = [(r, b) for r in runs if r["task_id"] == case["task"] for b in r["branches"]
             if b["parent_id"] is None and b["status"] == "passed" and b["id"] not in taken
             and clean_team(b, {}) == team]
    roots.sort(key=lambda rb: abs(_time(rb[1]["created_at"]) - _time(branch["created_at"])))
    for _, b in roots:
        if scenario_free(b["id"]):
            return "independent", b["id"], (f"a separate passed run of task {case['task']} by the "
                                            f"same team, nearest in time of {len(roots)} candidates")
    forks = [c["branch"] for c in case.get("confirming", []) if c["status"] == "passed"]
    why = f"no separate passed run of task {case['task']} by the same team without a scenario"
    for fork in forks:
        from shakedown import call
        b = call("GET", f"/api/branches/{fork}?lean=1")
        if (b.get("start_seq") or 0) <= min(case["right_steps"]):
            return "fork", fork, (why + "; a confirming rerun without the fault, forked at step "
                                  f"{b.get('start_seq')}, so it shares every step before it and "
                                  "its first difference sits at the labelled step")
    return None, None, why + ("; and every rerun without the fault shares a right step"
                              if forks else "; and no rerun without the fault passed")


def _time(stamp):
    from datetime import datetime
    return datetime.fromisoformat(stamp.replace("Z", "+00:00")).timestamp()


# ---------------------------------------------------------------- building


def case_id(branch):
    return "c" + sha(branch.encode())[:8]


class Unusable(Exception):
    """A run that can't be a trace here, and why."""


def build_one(case, runs, taken):
    branch, ticket = fetch(case["branch"])
    if branch["status"] not in OUTCOME:
        raise Unusable(f"it ended {branch['status']}")
    team = {a["id"] for a in branch["team"]["agents"]}
    steps, prov, left, (full, kept) = steps_of(branch["events"], team, ticket)
    by_seq = {s["seq"]: s["id"] for s in steps}
    if case.get("right_steps") and not set(case["right_steps"]) & set(by_seq):
        raise Unusable("none of its right steps is a step of the trace")
    out = {"set": case["set"], "task": case["task"], "team": case.get("team", ""),
           "steps": steps, "state": state_of(steps, branch["status"])}
    label = {"branch": case["branch"], "fault": case.get("fault"), "source": case.get("source"),
             "planted_seq": case.get("step"), "right_seqs": case.get("right_steps", []),
             "right_steps": [by_seq[s] for s in case.get("right_steps", []) if s in by_seq],
             "development_before": case.get("development", False)}
    audit = {"left_out": left, "chars_full": full, "chars_kept": kept,
             "cut_steps": sum(p["cut"] > 0 for p in prov.values())}
    raw = {"events": branch["events"], "ticket": ticket, "team": sorted(team), "provenance": prov}
    if branch["status"] == "failed" and case["set"] in CASE_FILES:
        out["match"], audit["match"], raw["match"] = match_of(case, branch, runs, taken, steps)
    return out, label, audit, raw


def match_of(case, branch, runs, taken, steps):
    kind, mid, why = find_match(case, branch, runs, taken)
    if mid is None:
        return {"kind": None, "why": why}, {"kind": None, "why": why}, None
    other, ticket = fetch(mid)
    team = {a["id"] for a in other["team"]["agents"]}
    psteps, prov, left, _ = steps_of(other["events"], team, ticket, prefix="p")
    fsteps = [{**s, "id": "f" + s["id"][1:]} for s in steps]
    state = state_b(fsteps, psteps)
    shown = {"kind": kind, "why": why, "position_leak": kind == "fork", "steps": psteps,
             "state_b": state, "state_b_sha": sha(state)}
    return shown, {"kind": kind, "branch": mid, "why": why, "left_out": left}, {
        "events": other["events"], "ticket": ticket, "team": sorted(team), "provenance": prov}


def cases():
    out = []
    for name, file in CASE_FILES.items():
        controls_file = ASSISTANT / file.replace("cases", "controls")
        controls = read_json(controls_file) if controls_file.exists() else {}
        for c in read_json(ASSISTANT / file):
            out.append({**c, "set": name, "controlled": (controls.get(c["branch"]) or {}).get("controlled")})
    for c in read_json(ASSISTANT / "long_attempts.json"):
        if c["kept"]:
            out.append({**c, "set": "long"})
    return out


def probe_runs(runs, known):
    """The other long plant-floor runs, unlabelled: for the cache probe only."""
    return [{"branch": r["branches"][0]["id"], "task": LONG_TASK, "set": "probe", "team": "plant-team"}
            for r in runs if r["task_id"] == LONG_TASK and r["branches"][0]["id"] not in known]


def build():
    from shakedown import call
    runs = call("GET", "/api/runs")
    all_cases = cases()
    taken = {c["branch"] for c in all_cases}
    all_cases += probe_runs(runs, taken)
    traces, labels, audits = {}, {}, {}
    for case in all_cases:
        cid = case_id(case["branch"])
        try:
            out, label, audit, raw = build_one(case, runs, taken)
        except Unusable as e:
            print(cid, case["set"], case["task"], "left out:", e, flush=True)
            continue
        out["state_sha"] = sha(out["state"])
        out["tokens_est"] = tokens(out["state"])
        traces[cid] = out
        labels[cid] = {**label, "set": case["set"], "controlled": case.get("controlled")}
        audits[cid] = audit
        write_json(RAW / f"{cid}.json", raw)
        print(cid, case["set"], case["task"], len(out["steps"]), "steps",
              out["tokens_est"], "tokens (est.)", (out.get("match") or {}).get("kind"), flush=True)
    data = {"version": VERSION, "step_chars": STEP_CHARS, "cases": traces}
    problems = verify(data, {c: read_json(RAW / f"{c}.json") for c in traces})
    if problems:
        raise SystemExit("leak test failed, nothing written:\n" + "\n".join(problems[:40]))
    write_json(TRACES, {**data, "sha": sha(traces)})
    write_json(LABELS, labels)
    write_json(AUDIT, audits)


# ---------------------------------------------------------------- the leak test


def field(payload, path):
    value = payload
    for part in filter(None, path.split(".")):
        value = value[int(part)] if isinstance(value, list) else (value or {}).get(part)
    return value


def as_text(value):
    return value if isinstance(value, str) else json.dumps(value, ensure_ascii=False,
                                                           separators=(",", ":"))


def check_pieces(cid, sid, pieces, event, ticket, said):
    """What is wrong with one step's pieces, as lines."""
    bad, lw, ids = [], leak_words(), leak_ids()
    for piece in pieces:
        kind, text = piece[0], piece[1]
        if kind == "fixed":
            if stems(text) & lw:
                bad.append(f"{cid} {sid}: fixed words {sorted(stems(text) & lw)} are a fault's words")
            continue
        path = piece[2]
        source = ticket if path == "ticket" else field(event["payload"], path)
        if source is None or text not in as_text(source):
            bad.append(f"{cid} {sid}: a copied piece isn't in field {path!r} of step {event['seq']}")
        if any(i in text.lower() for i in ids):
            bad.append(f"{cid} {sid}: names a fault ({path})")
        plain = " ".join(words(text))
        said.extend((sid, path, p) for p in leak_phrases() if p in plain)
    return bad


def verify_steps(cid, steps, raw):
    by_seq = {e["seq"]: e for e in raw["events"]}
    bad, said = [], []
    for n, s in enumerate(steps, 1):
        prov = raw["provenance"][s["id"]]
        if s["id"][1:] != str(n):
            bad.append(f"{cid}: step ids aren't s1, s2, ... in order")
        if "".join(p[1] for p in prov["pieces"]) != s["text"]:
            bad.append(f"{cid} {s['id']}: the text isn't its pieces")
        event = by_seq[prov["seq"]]
        if why_left_out(event, set(raw["team"]), leak_ids()):
            bad.append(f"{cid} {s['id']}: an event that should be left out is shown")
        bad += check_pieces(cid, s["id"], prov["pieces"], event, raw.get("ticket"), said)
    return bad, said


def verify(data, raws):
    """Every problem found, as lines; an empty list passes. Also checks each state against its
    steps and hash, and the framing words."""
    bad, lw = [], leak_words()
    for text in (ABOUT, *OUTCOME.values(), state_b([], [])["about"], *FIXED.values(), CUT):
        if stems(text) & lw:
            bad.append(f"fixed words {sorted(stems(text) & lw)} are a fault's words: {text!r}")
    for cid, case in data["cases"].items():
        raw = raws[cid]
        found, said = verify_steps(cid, case["steps"], raw)
        bad += found
        if case["state"] != state_of(case["steps"], case["state"]["outcome"].split()[2]):
            bad.append(f"{cid}: the state isn't built from its steps")
        if "state_sha" in case and case["state_sha"] != sha(case["state"]):
            bad.append(f"{cid}: the state's hash doesn't match")
        for agent in {s["agent"] for s in case["steps"]}:
            if stems(agent) & lw:
                bad.append(f"{cid}: agent name {agent!r} has a fault's word")
        match = case.get("match") or {}
        if match.get("steps"):
            found, _ = verify_steps(cid + "/match", match["steps"], raw["match"])
            bad += found
            fsteps = [{**s, "id": "f" + s["id"][1:]} for s in case["steps"]]
            if match["state_b"] != state_b(fsteps, match["steps"]):
                bad.append(f"{cid}: the matched state isn't built from the two runs' steps")
            if match["state_b_sha"] != sha(match["state_b"]):
                bad.append(f"{cid}: the matched state's hash doesn't match")
        if said:
            print(f"{cid}: {len(said)} phrases of a fault's text in what agents or systems said "
                  f"(allowed): {sorted({p for _, p, _ in said})}", file=sys.stderr)
    return bad


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--verify", action="store_true", help="only run the leak test on what was built")
    a = p.parse_args()
    if a.verify:
        data = read_json(TRACES)
        problems = verify(data, {c: read_json(RAW / f"{c}.json") for c in data["cases"]})
        print("\n".join(problems) or f"leak test passed: {len(data['cases'])} traces")
        raise SystemExit(1 if problems else 0)
    if not SPLIT.exists():
        raise SystemExit("split.json must exist before any trace is built")
    build()


if __name__ == "__main__":
    main()
