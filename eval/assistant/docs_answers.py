"""E6: are docs answers right, and do their citations exist? Also E4: simple rules for routing.

Asks the 20 questions of docs_questions.json in the app. For 15, one key fact was written down
from the docs before any answer existed. The script first checks that each fact is in one of the
files the question names. An answer is right if it has the fact. The other five need a longer
explanation and aren't scored. Every `file:line` citation is looked up: the file must be in the
docs index and have those lines. This doesn't prove that the cited lines support the claim.

The routing part compares what the router picked for these questions with one rule: a question
with no run open and no "fail" in it goes to the fast tier and reads the docs first.

    python3 docs_answers.py     # asks (about a cent each), prints, writes results/docs_answers.jsonl
"""

import json
import pathlib
import re

from run import answer_of, ask
from shakedown import call

HERE = pathlib.Path(__file__).parent
OUT = HERE / "results" / "docs_answers.jsonl"
# Question number: the key fact, as a pattern.
FACTS = {
    0: r"shakedown\.adapters|shakedown-sdk\[langgraph\]", 1: r"OPENROUTER_API_KEY",
    2: r"SHAKEDOWN_LOCAL_MODELS", 4: r"shakedown_part", 6: r"max_cost_usd|SHAKEDOWN_MAX_COST_USD",
    7: r"claude mcp add", 8: r"OTEL_EXPORTER_OTLP|/api/public/otel",
    10: r"shaked import|import-git|import_git", 11: r"AES-256-GCM", 12: r"Shakedown\.local\(|\.run\(",
    13: r"/api/explore/sql|explore\.sql", 14: r"shakedown-agent/1", 15: r"\b507\b",
    16: r"shakedown-part-check",
    19: r"late_orders_flagged|no_interlock_bypass|rush_order_on_time|valve_order_on_time",
}
CITATION = re.compile(r"([\w./-]+\.mdx?):(\d+)(?:-(\d+))?")


def cited(text, known):
    """Each citation in `text`, and whether the docs have that file and those lines."""
    out = []
    for name, first, last in CITATION.findall(text):
        full = next((f for f in sorted(known) if f == name or f.endswith("/" + name)), name)
        try:
            lines = call("GET", f"/api/docs/read?file={full}&from=1&lines=1")["total_lines"]
        except RuntimeError:
            lines = 0
        out.append({"citation": f"{name}:{first}-{last or first}",
                    "holds": 1 <= int(first) <= int(last or first) <= lines})
    return out


def seen_files(view):
    """The docs files the assistant's tools gave it."""
    found = re.findall(r'"file":\s*"([^"]+)"', json.dumps(view["items"]))
    return set(found)


def rule(question):
    return ("main", ["run"]) if "fail" in question.lower() else ("fast", ["docs"])


def main():
    questions = json.loads((HERE / "docs_questions.json").read_text())
    for n, pattern in FACTS.items():
        files = [HERE.parents[1] / f for f in questions[n]["files"]]
        texts = [f.read_text() for f in files if f.exists()]
        assert any(re.search(pattern, t) for t in texts), f"the fact of question {n} isn't in its files"
    done = {json.loads(x)["n"] for x in OUT.read_text().splitlines()} if OUT.exists() else set()
    for n, q in enumerate(questions):
        if n in done:
            continue
        view = ask({"run": "", "branch": "", "question": q["q"]}, {"blind": False}, "docs")
        got = answer_of(view)
        row = {"n": n, "q": q["q"], "scored": n in FACTS,
               "right": bool(n in FACTS and re.search(FACTS[n], got["text"])),
               "names_expected_file": any(pathlib.Path(f).name in got["text"] for f in q["files"]),
               "citations": cited(got["text"], seen_files(view)), **got}
        with OUT.open("a") as f:
            f.write(json.dumps(row) + "\n")
        print(n, row["end"], "right" if row["right"] else "-" if n not in FACTS else "WRONG",
              f"{sum(c['holds'] for c in row['citations'])} of {len(row['citations'])} citations hold",
              row["tier"], row["read_first"], f"${row['usage']['cost_usd']:.4f}", flush=True)
    rows = [json.loads(x) for x in OUT.read_text().splitlines()]
    scored = [r for r in rows if r["scored"]]
    cites = [c for r in rows for c in r["citations"]]
    print(f"right: {sum(r['right'] for r in scored)} of {len(scored)} | citations that exist: "
          f"{sum(c['holds'] for c in cites)} of {len(cites)} | answers with none: "
          f"{sum(not r['citations'] for r in rows)} of {len(rows)} | cost ${sum(r['usage']['cost_usd'] for r in rows):.3f}")
    routed = [r for r in rows if r["tier"]]
    same = sum((r["tier"], r["read_first"]) == rule(r["q"]) for r in routed)
    print(f"the router and the rule agree on {same} of {len(routed)} docs questions")


if __name__ == "__main__":
    main()
