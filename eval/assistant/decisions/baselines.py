"""Baselines for the step ranking. Never reads data/labels.json.

Without a model (free, `python3 baselines.py`), each a ranking of the steps of every trace:

- last_before_check  the steps before the final check, the latest first
- last_write         calls that change something, the latest first, then the rest the latest first
- error_words        steps with words of trouble, the most first, then the earliest
- bm25               BM25 of the failed check's words (the rows it names) against every step
- random             a seeded shuffle
(The position rule needs the share of the trace where right steps sit on development, so
report.py fits and applies it; it reads the labels.)

With a model (`--generative`, paid): the assistant's router, gpt-oss-120b, asked for the same
typed answers as design A (first cause, probabilities, steps needed) as JSON, with the same
client, cost limit and seeds. Writes results/baselines.jsonl and results/generative.jsonl.

    python3 baselines.py
    python3 baselines.py --generative --set development --seeds 0 1 2 --max-usd 0.30
"""

import argparse
import math
import re
import sys
from collections import Counter

import chat
import designs
from client import Stop
from common import RESULTS, Budget, append_jsonl, read_jsonl, sha, write_json
from decide import load_cases

OUT = RESULTS / "baselines.json"
GENERATIVE = RESULTS / "generative.jsonl"

WRITE = re.compile(r"^(cancel|modify|exchange|return|update|create|write|set|delete|add|place|"
                   r"book|transfer|opcua_write|raise)", re.I)
# Generic words of trouble, fixed before any result; none chosen for one of our faults.
TROUBLE = re.compile(r"\b(error|errors|failed|fail|fails|failure|timeout|timed out|not found|unable|"
                     r"cannot|can't|refused|denied|invalid|exception|sorry|unavailable)\b", re.I)
TOKEN = re.compile(r"[a-z0-9#_]+", re.I)


def ids_of(case):
    return [s["id"] for s in case["steps"]]


def last_before_check(case):
    ids = ids_of(case)
    return list(reversed(ids[:-1])) + ids[-1:]


def tool_name(step):
    if step["kind"] != "tool_call":
        return ""
    return step["text"].removeprefix("used ").split("(", 1)[0]


def last_write(case):
    steps = case["steps"]
    writes = [s["id"] for s in reversed(steps) if WRITE.match(tool_name(s))]
    return writes + [s["id"] for s in reversed(steps) if s["id"] not in writes]


def error_words(case):
    hits = {s["id"]: len(TROUBLE.findall(s["text"])) for s in case["steps"][:-1]}
    ids = ids_of(case)
    return sorted(ids, key=lambda sid: (-hits.get(sid, 0), ids.index(sid)))


def bm25(case, k1=1.2, b=0.75):
    """The final check's words (the rows it names, split into ids) as the query; every other
    step a document."""
    check, docs = case["steps"][-1], case["steps"][:-1]
    query = set(TOKEN.findall(check["text"].lower())) - set(TOKEN.findall(
        "the final check failed. rows unlike the expected end state named checks"))
    bags = [Counter(TOKEN.findall(s["text"].lower())) for s in docs]
    avg = sum(sum(b_.values()) for b_ in bags) / max(1, len(bags))
    df = Counter(t for bag in bags for t in set(bag))

    def score(bag):
        size = sum(bag.values())
        total = 0.0
        for t in query:
            if bag[t]:
                idf = math.log(1 + (len(bags) - df[t] + 0.5) / (df[t] + 0.5))
                total += idf * bag[t] * (k1 + 1) / (bag[t] + k1 * (1 - b + b * size / avg))
        return total

    scored = [(score(bag), i, s["id"]) for i, (bag, s) in enumerate(zip(bags, docs))]
    return [sid for _, _, sid in sorted(scored, key=lambda x: (-x[0], x[1]))] + [check["id"]]


def random_order(case, seed):
    return designs.shuffled(ids_of(case), seed, "random-baseline")


RULES = {"last_before_check": last_before_check, "last_write": last_write,
         "error_words": error_words, "bm25": bm25}


def rule_rankings(cases, seeds):
    out = {}
    for cid, case in cases.items():
        out[cid] = {name: rule(case) for name, rule in RULES.items()}
        out[cid].update({f"random:{seed}": random_order(case, seed) for seed in seeds})
    return out


# ---------------------------------------------------------------- the router, as JSON


def prompt_for(case):
    """Design A's questions in words, with the steps of the same state. (The order of the step
    ids in the answer's enum is shuffled by the seed, as a decision model's options are.)"""
    return (f"{case['state']['about']} {case['state']['outcome']}\n\n"
            + "\n".join(f"{sid}: {text}" for sid, text in case["state"]["steps"].items())
            + f"\n\n{designs.FIRST_CAUSE['A1']}\n"
            "Give: first_cause, the step id; probabilities, up to five steps with your probability "
            "that each is the earliest cause; needed, every step someone must read to explain why "
            "the run failed its final check (a cause, or evidence for or against a cause).")


def generative(a, cases):
    budget = Budget(f"generative:{a.set}", a.max_usd)
    done = {(r["case"], r["seed"]) for r in read_jsonl(GENERATIVE) if r["answered"]}
    for seed in a.seeds:
        for cid, case in cases.items():
            if (cid, seed) in done:
                continue
            ids = designs.shuffled(ids_of(case), seed, f"{cid}:enum")
            prompt = prompt_for(case)
            call = chat.ask(chat.ROUTER, prompt, ids, budget)
            answers = chat.as_answers(call["answer"], ids)
            append_jsonl(GENERATIVE, {
                "stage": "generative", "design": "G", "version": "G1", "model": "router",
                "slug": chat.ROUTER["slug"], "case": cid, "task": case["task"], "set": a.set,
                "seed": seed, "call": "all", "state_sha": case["state_sha"], "prompt_sha": sha(prompt),
                "enum_order": ids, "answered": bool(answers), "answers": answers,
                **{k: call[k] for k in ("request_sha", "status", "error", "tries", "seconds", "cost_usd",
                                        "estimate_usd", "reported_model", "provider", "input_tokens",
                                        "output_tokens", "cached_tokens")},
                "response": call["payload"]})
            print(cid, seed, "answered" if answers else f"no answer: {call['error']}", flush=True)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--generative", action="store_true", help="ask the router model (paid)")
    p.add_argument("--set", choices=["development", "held_out"], default="development")
    p.add_argument("--seeds", nargs="+", type=int, default=[0, 1, 2])
    p.add_argument("--max-usd", type=float, default=0.30)
    a = p.parse_args()
    if not a.generative:
        cases = {**load_cases("development"), **load_cases("held_out")}
        write_json(OUT, rule_rankings(cases, a.seeds))
        print(f"rankings of {len(cases)} cases in {OUT}")
        return
    try:
        generative(a, load_cases(a.set))
    except Stop as e:
        print("stopped:", e, file=sys.stderr)
        raise SystemExit(2)


if __name__ == "__main__":
    main()
