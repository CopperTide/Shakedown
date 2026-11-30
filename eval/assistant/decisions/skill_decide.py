"""Can a decision model pick the skill, instead of the router (gpt-oss-120b)?

It asks the same questions as skill_eval.py (skill_labels.json) and compares with that script's
saved answers of the router: results/skills.jsonl (held-out) and skills_dev.jsonl. Both are
given the skills' descriptions and the question. This script gives only the page's path; the
router also got the text of the screen and, on later questions, the conversation.

Two designs, chosen on development only and written to skill_comparison.json before any
held-out call (a run of held-out questions is refused before that):

- S1: one choice among the skills and `none`.
- S2: a yes/no for each skill, and the most likely one if it is at least 0.5, else `none`.

    python3 skill_decide.py --set development --models jev clef pplx gemini ultra luna
    python3 skill_decide.py --set development --report
    python3 skill_decide.py --set held_out --models <the chosen one>
"""

import argparse
import math
import pathlib
import re
from collections import defaultdict

import designs
from client import DECISIONS_URL, pin, send
from common import HERE, RESULTS, Budget, append_jsonl, read_json, read_jsonl, sha
from decide import MODELS, estimate, request_of

ASSISTANT = HERE.parent
KIT = ASSISTANT.parents[1] / "core/crates/shaked/kit/skills"
OUT = RESULTS / "skills.jsonl"
FROZEN = HERE / "skill_comparison.json"
SAVED = {"development": "skills_dev.jsonl", "held_out": "skills.jsonl"}
NONE = "none"
# The router's own words (router.rs), so that the two are told the same rule.
RULE = ("A skill is for a piece of work with several steps, such as finding why a run failed or "
        "setting up an experiment. Opening or showing a page, a tab, a step or an item, a lookup, "
        "a question, or one small change needs none.")


def descriptions():
    found = {}
    for path in sorted(KIT.glob("*/SKILL.md")):
        head = path.read_text().split("---")[1]
        found[path.parent.name] = re.search(r"^description: (.*)$", head, re.M).group(1)
    return found


def questions(split):
    page = next(c for c in read_json(ASSISTANT / "cases.json") if not c.get("development"))
    run = f"/runs/{page['run']}/{page['branch']}"
    return [{**q, "page": q["page"].replace("{run}", run), "label": q["skill"] or NONE}
            for q in read_json(ASSISTANT / "skill_labels.json")["questions"] if q["split"] == split]


def state_of(q):
    return {"about": "A person asks the assistant in Shakedown, an app that tests teams of AI agents.",
            "rule": RULE, "page": q["page"], "question": q["q"]}


def asked(design, skills, seed, qid):
    if design == "S1":
        options = [*skills.items(), (NONE, "None of the skills clearly fits. Also when in doubt.")]
        criteria = dict(designs.shuffled(options, seed, qid))
        return {"skill": {"type": "choice", "criteria": criteria,
                          "instructions": "Which one skill clearly fits the piece of work asked for?"}}
    items = designs.shuffled(skills.items(), seed, qid)
    return {name: {"type": "noul", "instructions": f"Does this skill clearly fit the piece of work asked for? {about}",
                   "criteria": {"true": "It clearly fits.", "false": "It doesn't, or it is unclear."}}
            for name, about in items}


def read(design, answers):
    """(skill, its probability)."""
    if design == "S1":
        probs = designs.choice_probs(answers.get("skill"))
        best = max(probs, key=probs.get, default=NONE)
        return best, probs.get(best, 0.0)
    probs = {name: designs.noul(a) or 0.0 for name, a in answers.items()}
    best = max(probs, key=probs.get)
    return (best, probs[best]) if probs[best] >= 0.5 else (NONE, 1 - probs[best])


def run(split, names, designs_, seeds, max_usd):
    if split == "held_out" and not FROZEN.exists():
        raise SystemExit("skill_comparison.json isn't written yet: held-out questions stay unasked")
    skills = descriptions()
    done = {(r["id"], r["design"], r["model"], r["seed"]) for r in read_jsonl(OUT) if r["answered"]}
    budget = Budget(f"skills:{split}", max_usd)
    for name in names:
        for design in designs_:
            for seed in seeds:
                for q in questions(split):
                    if (q["id"], design, name, seed) in done:
                        continue
                    body = request_of(name, state_of(q), asked(design, skills, seed, q["id"]))
                    slug = MODELS[name]["slug"]
                    got = send(DECISIONS_URL, body, budget, slug, estimate(name, body), "answers")
                    answers = (got["payload"] or {}).get("answers")
                    pin(slug, (got["payload"] or {}).get("model"))
                    picked, p = read(design, answers) if answers else (None, None)
                    append_jsonl(OUT, {
                        "id": q["id"], "set": split, "design": design, "model": name, "seed": seed,
                        "label": q["label"], "hard": q.get("hard", False), "picked": picked, "p": p,
                        "answered": bool(answers), "error": got["error"], "seconds": got["seconds"],
                        "cost_usd": got["cost_usd"], "request_sha": got["request_sha"],
                        "frozen_sha": sha(read_json(FROZEN)) if FROZEN.exists() else None})


def wilson(right, n, z=1.96):
    middle = (right / n + z * z / (2 * n)) / (1 + z * z / n)
    half = z * math.sqrt(right / n * (1 - right / n) / n + z * z / (4 * n * n)) / (1 + z * z / n)
    return middle - half, middle + half


def exact_sign(wins, losses):
    """The two-sided exact sign test (McNemar's) on the questions where the two differ."""
    n = wins + losses
    if not n:
        return 1.0
    tail = sum(math.comb(n, k) for k in range(min(wins, losses) + 1)) / 2 ** n
    return min(1.0, 2 * tail)


def report(split):
    if split == "held_out" and not FROZEN.exists():
        raise SystemExit("skill_comparison.json isn't written yet")
    groups = defaultdict(list)
    for r in read_jsonl(OUT):
        if r["set"] == split and r["answered"]:
            groups[r["design"], r["model"], r["seed"]].append(r)
    router = {r["id"]: r for r in read_jsonl(ASSISTANT / "results" / SAVED[split]) if r["repeat"] == 0}
    n = len(questions(split))
    print(f"{split}: {n} questions\n")
    print("| Method | Right | 95% range | None right | Median s | $ per question | Only it right / only router right, p |")
    print("|---|---|---|---|---|---|---|")
    rows = {"router (saved)": [{**r, "seconds": r["router_seconds"]} for r in router.values()]}
    rows.update({f"{d} {m} seed {s}": v for (d, m, s), v in sorted(groups.items())})
    for name, got in rows.items():
        right = [r["picked"] == r["label"] for r in got]
        low, high = wilson(sum(right), len(got))
        none = [r["picked"] == NONE for r in got if r["label"] == NONE]
        mine = {r["id"]: r["picked"] == r["label"] for r in got}
        wins = sum(ok and not router[i]["right"] for i, ok in mine.items() if i in router)
        losses = sum(not ok and router[i]["right"] for i, ok in mine.items() if i in router)
        cost = sum(r.get("cost_usd") or 0 for r in got) / len(got)
        versus = "-" if "router" in name else f"{wins} / {losses}, p={exact_sign(wins, losses):.2f}"
        print(f"| {name} | {sum(right)}/{len(got)} | {low:.2f}-{high:.2f} | {sum(none)}/{len(none)} "
              f"| {sorted(r['seconds'] for r in got)[len(got) // 2]:.2f} | {cost:.6f} | {versus} |")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--set", choices=["development", "held_out"], default="development")
    p.add_argument("--models", nargs="+", default=["jev"], choices=list(MODELS))
    p.add_argument("--designs", nargs="+", default=["S1", "S2"], choices=["S1", "S2"])
    p.add_argument("--seeds", nargs="+", type=int, default=[0])
    p.add_argument("--max-usd", type=float, default=0.20)
    p.add_argument("--report", action="store_true")
    a = p.parse_args()
    if not a.report:
        run(a.set, a.models, a.designs, a.seeds, a.max_usd)
    report(a.set)


if __name__ == "__main__":
    main()
