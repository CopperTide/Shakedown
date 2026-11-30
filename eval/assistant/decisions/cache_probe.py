"""Does a decision model reuse a long state it has read, and is asking many questions at once as
good as asking them one by one? Never reads data/labels.json; measures no accuracy.

1. repeat: one long trace (the longest that fits the model), asked 5 times in a row, each time
   with other questions. Per call: input tokens, `cached_tokens`, seconds, cost.
2. batch: one retail trace (the longest of development) with 1, 8, 32 and 64 `noul` questions
   in one call, against the same questions in as many calls of one question (each of the 64 is
   asked alone once; n calls are the first n of them). Per size: seconds
   (the one call against the sum of the single calls), cost, and agreement: the share of
   questions answered on the same side of 0.5, and the mean gap between the probabilities.
   The calls go in a seeded random order, since a warm cache would favour whatever comes later;
   every row keeps its `cached_tokens`, so that effect shows.

    python3 cache_probe.py --models jev pplx gemini --dry-run
    python3 cache_probe.py --models jev pplx gemini --max-usd 0.60
    python3 cache_probe.py --report
"""

import argparse
import random
import statistics
import sys
from collections import defaultdict

import designs
from client import DECISIONS_URL, Stop, cached_tokens, pin, provider_prefs, send
from common import RESULTS, Budget, append_jsonl, read_jsonl, sha, tokens
from decide import FITS, MODELS, estimate, load_cases

OUT = RESULTS / "cache_probe.jsonl"
REPEATS = 5
SIZES = (1, 8, 32, 64)
SEED = 2680


def question_pool(case, n=64):
    """n distinct yes-or-no questions on the trace: is each step needed, then does each step
    contradict an earlier result, until there are n."""
    pool = designs.need_questions([s["id"] for s in case["steps"]])
    for s in case["steps"]:
        if len(pool) >= n:
            break
        pool[f"contradicts_{s['id']}"] = {
            "type": "noul", "instructions": f"Does step {s['id']} contradict the result of an earlier step?",
            "criteria": {"true": "Yes.", "false": "No."}}
    return dict(list(pool.items())[:n])


def repeat_sets(case):
    """Five different question sets on one trace: a seeded sample of 16 steps each."""
    ids = [s["id"] for s in case["steps"]]
    out = []
    for i in range(REPEATS):
        picked = random.Random(f"{SEED}:{i}").sample(ids, min(16, len(ids)))
        out.append(designs.need_questions(sorted(picked, key=ids.index)))
    return out


def body_of(model, case, questions, session):
    body = {"model": MODELS[model]["slug"], "state": case["state"], "questions": questions,
            "provider": provider_prefs()}
    if session:
        body["session_id"] = session
    return body


def fits(model, body):
    return tokens(body) <= FITS * MODELS[model]["context"]


def longest_fitting(model, cases):
    for cid, case in sorted(cases.items(), key=lambda kv: -kv[1]["tokens_est"]):
        if fits(model, body_of(model, case, {}, None)):
            return cid, case
    return None, None


def jobs(model, long_cases, retail):
    """(part, label, case id, case, questions) of every call for one model."""
    out = []
    cid, case = longest_fitting(model, long_cases)
    if case:
        out += [("repeat", f"r{i}", cid, case, qs) for i, qs in enumerate(repeat_sets(case))]
    rid, rcase = retail
    pool = question_pool(rcase)
    batch = [("batch", f"n{n}:together", rid, rcase, dict(list(pool.items())[:n])) for n in SIZES]
    # Each question alone once: n calls of one question are the first n of these.
    single = [("batch", f"alone:{q}", rid, rcase, {q: pool[q]}) for q in pool]
    mixed = batch + single
    random.Random(f"{SEED}:{model}").shuffle(mixed)
    return out + mixed


def run(a):
    long_cases = load_cases("long")
    dev = load_cases("development")
    retail = max(dev.items(), key=lambda kv: kv[1]["tokens_est"])
    budget = Budget("cache_probe", a.max_usd)
    done = {(r["model"], r["label"]) for r in read_jsonl(OUT) if r["answered"]}
    total = 0.0
    for model in a.models:
        session = sha(f"cache-probe:{model}".encode())[:16] if a.session else None
        all_jobs = jobs(model, long_cases, retail)
        if not any(j[0] == "repeat" for j in all_jobs):
            print(f"{model}: no long trace fits; the repeat part is left out")
        for part, label, cid, case, qs in all_jobs:
            body = body_of(model, case, qs, session)
            if a.dry_run:
                total += estimate(model, body)
                continue
            if (model, label) in done:
                continue
            got = send(DECISIONS_URL, body, budget, MODELS[model]["slug"], estimate(model, body), "answers")
            payload = got["payload"] or {}
            pin(MODELS[model]["slug"], payload.get("model"))
            usage = payload.get("usage") or {}
            append_jsonl(OUT, {
                "stage": "cache_probe", "part": part, "label": label, "model": model, "case": cid,
                "state_sha": case["state_sha"], "session_id": session, "request_sha": got["request_sha"],
                "questions": list(qs), "answered": bool(payload.get("answers")), "error": got["error"],
                "seconds": got["seconds"], "tries": got["tries"], "input_tokens": usage.get("input_tokens"),
                "cached_tokens": cached_tokens(usage), "cost_usd": got["cost_usd"],
                "reported_model": payload.get("model"), "answers": payload.get("answers")})
    if a.dry_run:
        print(f"about ${total:.3f} for {', '.join(a.models)} (estimate)")


# ---------------------------------------------------------------- report


def report():
    rows = [r for r in read_jsonl(OUT) if r["answered"]]
    by_model = defaultdict(list)
    for r in rows:
        by_model[r["model"]].append(r)
    lines = ["Repeat: one long trace, 5 calls with other questions (in order)",
             "| Model | Call | Input tokens | Cached tokens | Seconds | Cost |", "|---|---|---|---|---|---|"]
    for model, rs in sorted(by_model.items()):
        for r in sorted((r for r in rs if r["part"] == "repeat"), key=lambda r: r["label"]):
            lines.append(f"| {model} | {r['label']} | {r['input_tokens']} | {r['cached_tokens']} "
                         f"| {r['seconds']:.2f} | {r['cost_usd']} |")
    lines += ["", "Batch: n questions in one call against n calls of one question",
              "| Model | n | One call: s / $ | n calls: s (sum) / $ | Same side of 0.5 | Mean gap |",
              "|---|---|---|---|---|---|"]
    for model, rs in sorted(by_model.items()):
        for n in SIZES:
            lines.append(batch_line(model, n, [r for r in rs if r["part"] == "batch"]))
    print("\n".join(lines))


def batch_line(model, n, rows):
    together = next((r for r in rows if r["label"] == f"n{n}:together"), None)
    singles = {r["label"].split(":", 1)[1]: r for r in rows if r["label"].startswith("alone:")}
    if not together:
        return f"| {model} | {n} | missing | | | |"
    alone = {q: singles[q] for q in together["questions"] if q in singles}
    if len(alone) < n:
        return f"| {model} | {n} | | {len(alone)} of {n} answered alone | | |"
    same, gaps = [], []
    for q, a in together["answers"].items():
        single = (alone.get(q) or {}).get("answers", {}).get(q)
        if a.get("type") == "noul" and single and single.get("type") == "noul":
            same.append((a["noul"] >= 0.5) == (single["noul"] >= 0.5))
            gaps.append(abs(a["noul"] - single["noul"]))
    cost = lambda rs: sum(r["cost_usd"] or 0 for r in rs)  # noqa: E731
    return (f"| {model} | {n} | {together['seconds']:.2f} / ${cost([together]):.5f} "
            f"| {sum(r['seconds'] for r in alone.values()):.2f} / ${cost(alone.values()):.5f} "
            f"| {sum(same)} of {len(same)} | {statistics.fmean(gaps) if gaps else float('nan'):.3f} |")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--models", nargs="+", choices=list(MODELS), default=["jev", "pplx", "gemini"])
    p.add_argument("--max-usd", type=float, default=0.60)
    p.add_argument("--no-session", dest="session", action="store_false",
                   help="send no session_id (by default each model's calls share one)")
    p.add_argument("--dry-run", action="store_true")
    p.add_argument("--report", action="store_true")
    a = p.parse_args()
    if a.report:
        return report()
    try:
        run(a)
    except Stop as e:
        print("stopped:", e, file=sys.stderr)
        raise SystemExit(2)


if __name__ == "__main__":
    main()
