"""Asks decision models about the blind traces (OpenRouter's alpha decisions API).

Reads data/traces.json and split.json (only its task lists). Never reads data/labels.json.
Writes one line per call to results/decide.jsonl: the design and its version, the model and the
dated model it reported, the case, the seed, the exact request hash (the bytes are kept in
results/requests/<hash>.json), the option order sent, the raw answer, latency, tokens,
`cached_tokens` and cost. A call already answered is never sent again, so a stopped run goes on.

Held-out cases are asked only once main_comparison.json exists: the main comparison is written
down, from development results alone, before any held-out answer (PLAN.md).

    python3 decide.py --set development --designs A B C --models jev pplx --seeds 0 1 2 --dry-run
    python3 decide.py --set development --designs A --models jev --seeds 0 1 2 --max-usd 0.50
    python3 decide.py --set held_out --designs D --models jev --seeds 0 1 2 --max-usd 1.00
"""

import argparse
import sys
from collections import defaultdict

import chat
import designs
from client import DECISIONS_URL, Stop, cached_tokens, nothing_answered, pin, provider_prefs, send
from common import FROZEN, RESULTS, SPLIT, TRACES, Budget, append_jsonl, read_json, read_jsonl, sha, tokens

OUT = RESULTS / "decide.jsonl"
# Models: OpenRouter slug, longest input in tokens, and input price per million tokens (output is
# free). Prices from OpenRouter's list on 30 Nov 2026 (night/DECISION-MODELS.md). d1.2-ultra's
# price wasn't found: it is estimated high, and its reported cost counts.
MODELS = {
    "jev": {"slug": "typesafe/jev-1.14", "context": 262_144, "usd_per_m": 0.042},
    "clef": {"slug": "cloudflare/clef", "context": 65_537, "usd_per_m": 0.192},
    "pplx": {"slug": "perplexity/pplx-decider-v1.2", "context": 262_144, "usd_per_m": 0.02},
    "gemini": {"slug": "google/gemini-decision-1", "context": 262_144, "usd_per_m": 0.10},
    "ultra": {"slug": "liquid/d1.2-ultra", "context": 65_536, "usd_per_m": 0.30},
    "luna": {"slug": "openai/gpt-6-luna-decisions", "context": 1_050_000, "usd_per_m": 0.10},
}
FITS = 0.85  # the share of a model's input a request may fill, since our token count is rough
SETS = {"development": "development", "held_out": "held_out"}


# ---------------------------------------------------------------- what to ask


def load_cases(which):
    """{case id: trace} of one set, after checking every state against its hash."""
    traces = read_json(TRACES)
    for cid, case in traces["cases"].items():
        if sha(case["state"]) != case["state_sha"]:
            raise Stop(f"{cid}: its state no longer matches its hash; build the traces again")
    if which == "long":
        return {c: t for c, t in traces["cases"].items() if t["set"] in ("long", "probe")}
    side = read_json(SPLIT)[SETS[which]]
    tasks, sets = set(side["tasks"]), side.get("sets", ["main", "fresh"])
    return {c: t for c, t in traces["cases"].items() if t["task"] in tasks and t["set"] in sets}


def state_for(design, case, forks):
    if design not in ("B", "E"):
        return case["state"]
    match = case.get("match") or {}
    if not match.get("steps") or (match.get("position_leak") and not forks):
        return None
    return match["state_b"] if design == "B" else designs.state_e(case, match["steps"])


def planned(design, version, case, cid, seed, done):
    """{call name: questions} still to ask."""
    if design == "A":
        return designs.calls_a(case, cid, version, seed, done)
    if design == "B":
        return designs.calls_b(case, cid, version, seed)
    if design in ("C", "E"):
        return designs.calls_c(case, cid, version, seed)
    raise ValueError(design)


def request_of(model, state, questions):
    return {"model": MODELS[model]["slug"], "state": state, "questions": questions,
            "provider": provider_prefs()}


def fits(model, body):
    return tokens(body) <= FITS * MODELS[model]["context"]


def estimate(model, body):
    return tokens(body) * MODELS[model]["usd_per_m"] / 1e6


# ---------------------------------------------------------------- results


def key(row):
    return (row["design"], row["version"], row["model"], row["case"], row["seed"], row["call"])


def finished(rows):
    """Calls that need no new try: answered, or refused for good (not a retryable error)."""
    return {key(r): r for r in rows if r["answered"] or r.get("final")}


def answers_of(rows, design, version, model, cid, seed):
    """{call name: answers} of the answered calls of one case."""
    return {r["call"]: (r["response"] or {}).get("answers") or {} for r in rows
            if r["answered"] and key(r)[:5] == (design, version, model, cid, seed)}


def record(base, got, questions):
    payload = got["payload"] or {}
    usage = payload.get("usage") or {}
    return {**base, "request_sha": got["request_sha"], "questions_sha": sha(questions),
            "question_order": list(questions),
            "option_order": {q: list(v["criteria"]) for q, v in questions.items() if v["type"] == "choice"},
            "http_status": got["status"], "answered": bool(payload.get("answers")),
            # Refused for good (a 4xx, or billed without answers): not sent again.
            "final": not payload.get("answers") and not nothing_answered(got["status"], payload, "answers"),
            "error": got["error"], "tries": got["tries"], "seconds": got["seconds"],
            "reported_model": payload.get("model"), "provider": payload.get("provider"),
            "input_tokens": usage.get("input_tokens"), "output_tokens": usage.get("output_tokens"),
            "cached_tokens": cached_tokens(usage), "cost_usd": got["cost_usd"],
            "estimate_usd": got["estimate_usd"], "response": payload}


# ---------------------------------------------------------------- asking


def ask_case(a, design, version, model, cid, case, seed, rows, budget, frozen):
    """Asks every call one case still needs; returns the new rows."""
    state = state_for(design, case, a.forks)
    if state is None:
        return []
    base = {"stage": "decide", "design": design, "version": version, "model": model,
            "slug": MODELS[model]["slug"], "case": cid, "task": case["task"], "set": a.set,
            "seed": seed, "state_sha": sha(state), "frozen_sha": frozen}
    new = []
    while True:
        done = finished(rows + new)
        answers = answers_of(rows + new, design, version, model, cid, seed)
        todo = {n: q for n, q in planned(design, version, case, cid, seed, answers).items()
                if (design, version, model, cid, seed, n) not in done}
        if not todo:
            return new
        for name, questions in todo.items():
            body = request_of(model, state, questions)
            row = {**base, "call": name}
            if not fits(model, body):
                new.append({**row, "answered": False, "final": True, "response": None,
                            "error": f"doesn't fit: about {tokens(body)} tokens, "
                                     f"{MODELS[model]['context']} at most"})
                append_jsonl(OUT, new[-1])
                continue
            got = send(DECISIONS_URL, body, budget, MODELS[model]["slug"], estimate(model, body), "answers")
            pin(MODELS[model]["slug"], (got["payload"] or {}).get("model"))
            new.append(record(row, got, questions))
            append_jsonl(OUT, new[-1])
        if any(not r["answered"] and not r.get("final") for r in new[-len(todo):]):
            return new  # nothing answered even after its retries: asked again next run


def cascade(a, case, cid, seed, rows, budget, frozen):
    """Design D: accept the screen's first cause when it is sure enough, else the main model
    reads only the top k steps (with the task and the final check). Returns the new row."""
    screen = answers_of(rows, "A", a.screen_version, a.screen_model, cid, seed)
    windowed = len(designs.windows([s["id"] for s in case["steps"]])) > 1
    if not screen or (windowed and "final" not in screen):
        return None
    got = designs.read_a(case, screen)
    base = {"stage": "decide", "design": "D", "version": "D1", "model": a.screen_model,
            "case": cid, "task": case["task"], "set": a.set, "seed": seed, "call": "cascade",
            "tau": a.tau, "k": a.k, "screen_version": a.screen_version, "frozen_sha": frozen}
    if got["confidence"] >= a.tau:
        return {**base, "answered": True, "escalated": False, "top": got["top"],
                "read": [], "read_share": 0.0, "cost_usd": 0.0, "seconds": 0.0, "response": None}
    ids = [s["id"] for s in case["steps"]]
    chosen = sorted(set(got["ranking"][:a.k]) | {ids[0], ids[-1]}, key=ids.index)
    prompt = escalation_prompt(case, chosen, a.k)
    top_k = [s for s in chosen if s in got["ranking"][:a.k]]
    call = chat.ask(chat.MAIN, prompt, top_k, budget)
    answers = chat.as_answers(call["answer"], top_k)
    read = sum(len(s["text"]) for s in case["steps"] if s["id"] in chosen)
    return {**base, "answered": bool(answers), "escalated": True, "read": chosen,
            "read_share": read / max(1, sum(len(s["text"]) for s in case["steps"])),
            "screen_ranking": got["ranking"], "answers": answers,
            **{k: call[k] for k in ("request_sha", "status", "error", "tries", "seconds", "cost_usd",
                                    "reported_model", "provider", "input_tokens", "output_tokens",
                                    "cached_tokens")},
            "response": call["payload"]}


def escalation_prompt(case, chosen, k):
    shown = "\n".join(f"{s['id']} [{s['agent']}] {s['text']}" for s in case["steps"] if s["id"] in chosen)
    return (f"{case['state']['about']} {case['state']['outcome']}\n\n"
            f"Only some steps are shown: the task, the final check, and the {k} steps a screening "
            f"model found most likely to be the cause.\n\n{shown}\n\n"
            f"{designs.FIRST_CAUSE['A1']} Answer with one of the {k} candidate steps, up to five "
            "steps with your probability that each is the earliest cause, and the steps that must "
            "be read to explain the failure.")


# ---------------------------------------------------------------- planning and the dry run


def dry_run(a, cases):
    totals = defaultdict(lambda: [0, 0, 0.0, 0])  # calls, tokens, dollars, too long
    for design in a.designs:
        for version in versions(a, design):
            for model in a.models:
                for cid, case in cases.items():
                    state = state_for(design, case, a.forks)
                    if design == "D" or state is None:
                        continue
                    for seed in a.seeds:
                        for qs in planned(design, version, case, cid, seed, {}).values():
                            body = request_of(model, state, qs)
                            t = totals[design, version, model]
                            if not fits(model, body):
                                t[3] += 1
                                continue
                            t[0], t[1], t[2] = t[0] + 1, t[1] + tokens(body), t[2] + estimate(model, body)
    if "D" in a.designs:
        prompts = [escalation_prompt(c, [s["id"] for s in c["steps"][:a.k + 2]], a.k) for c in cases.values()]
        t = totals["D", "D1", "main model, if every case escalates"]
        t[0] = len(prompts) * len(a.seeds)
        t[1] = sum(map(tokens, prompts)) * len(a.seeds)
        t[2] = sum(chat.estimate(chat.MAIN, p) for p in prompts) * len(a.seeds)
    print(f"{len(cases)} cases of {a.set}; seeds {a.seeds}")
    for (design, version, model), (n, tok, usd, long) in sorted(totals.items()):
        print(f"{design} {version} {model}: {n} calls, ~{tok:,} tokens, ~${usd:.3f}"
              + (f"; {long} calls don't fit" if long else ""))
    print(f"all: ~${sum(t[2] for t in totals.values()):.3f} (estimate, token counts are rough)")


def versions(a, design):
    """The versions asked of `design`: those named that are its own, else all of its own."""
    own = designs.VERSIONS[design]
    return [v for v in (a.versions or []) if v in own] or own


def frozen_for(which):
    """The hash of the written-down main comparison; held-out needs one."""
    if which != "held_out":
        return None
    if not FROZEN.exists():
        raise Stop("held-out cases are asked only after main_comparison.json is written from "
                   "development results (PLAN.md)")
    return sha(read_json(FROZEN))


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--set", choices=["development", "held_out", "long"], required=True)
    p.add_argument("--designs", nargs="+", choices=["A", "B", "C", "D", "E"], default=["A"])
    p.add_argument("--versions", nargs="*", help="only these versions (A1, A2, B1, C1, E1, E2)")
    p.add_argument("--models", nargs="+", choices=list(MODELS), default=["jev"])
    p.add_argument("--seeds", nargs="+", type=int, default=[0, 1, 2])
    p.add_argument("--cases", nargs="*", help="only these case ids")
    p.add_argument("--max-usd", type=float, default=0.50, help="the limit of this stage")
    p.add_argument("--forks", action="store_true", help="B may use fork matches (they leak the step)")
    p.add_argument("--screen-model", default="jev", choices=list(MODELS))
    p.add_argument("--screen-version", default="A1")
    p.add_argument("--tau", type=float, default=0.8, help="D accepts the screen at or above it")
    p.add_argument("--k", type=int, default=5, help="D's main model reads this many steps")
    p.add_argument("--dry-run", action="store_true", help="count calls, tokens and dollars; ask nothing")
    a = p.parse_args()
    cases = load_cases(a.set)
    if a.cases:
        cases = {c: t for c, t in cases.items() if c in a.cases}
    if a.dry_run:
        return dry_run(a, cases)
    frozen = frozen_for(a.set)
    budget = Budget(f"decide:{a.set}", a.max_usd)
    rows = read_jsonl(OUT)
    try:
        for design in [d for d in a.designs if d != "D"]:
            for version in versions(a, design):
                for model in a.models:
                    for seed in a.seeds:
                        for cid, case in cases.items():
                            rows += ask_case(a, design, version, model, cid, case, seed, rows, budget, frozen)
        if "D" in a.designs:
            done = {(r["case"], r["seed"]) for r in rows if r["design"] == "D" and r["answered"]
                    and (r["tau"], r["k"], r["model"], r["screen_version"])
                    == (a.tau, a.k, a.screen_model, a.screen_version)}
            for seed in a.seeds:
                for cid, case in cases.items():
                    rows += ask_case(a, "A", a.screen_version, a.screen_model, cid, case, seed, rows, budget, frozen)
                    if (cid, seed) in done:
                        continue
                    row = cascade(a, case, cid, seed, rows, budget, frozen)
                    if row:
                        append_jsonl(OUT, row)
                        rows.append(row)
    except Stop as e:
        print("stopped:", e, file=sys.stderr)
        raise SystemExit(2)
    print(f"done: {sum(r.get('cost_usd') or 0 for r in rows if r.get('set') == a.set):.4f} $ "
          f"reported on {a.set} in {OUT.name}")


if __name__ == "__main__":
    main()
