"""How often the docs search finds a file that answers a question, with no model involved.

docs_questions.json lists, for each question, every file that answers it. They were written down
before the search was run on them. Writes results/docs.json.

    python3 docs_eval.py
"""

import json
import pathlib
import urllib.parse

from shakedown import call

HERE = pathlib.Path(__file__).parent
DEPTHS = (1, 3, 5)


def rank_of(question, limit):
    """The place (from 1) of the first section from an expected file; None when there is none."""
    query = urllib.parse.urlencode({"query": question["q"], "limit": limit})
    sections = call("GET", f"/api/docs/search?{query}")["sections"]
    wanted = {f"shakedown/{f}" for f in question["files"]}
    places = (i for i, s in enumerate(sections, 1) if s["file"] in wanted)
    return next(places, None)


def main():
    questions = json.loads((HERE / "docs_questions.json").read_text())
    rows = [{**q, "rank": rank_of(q, max(DEPTHS))} for q in questions]
    found = {k: sum(r["rank"] is not None and r["rank"] <= k for r in rows) for k in DEPTHS}
    out = {"questions": len(rows), "found_within": found, "rows": rows}
    (HERE / "results").mkdir(exist_ok=True)
    (HERE / "results" / "docs.json").write_text(json.dumps(out, indent=1) + "\n")
    for k, n in found.items():
        print(f"within the first {k}: {n} of {len(rows)}")
    for r in rows:
        if r["rank"] is None:
            print("not found:", r["q"])


if __name__ == "__main__":
    main()
