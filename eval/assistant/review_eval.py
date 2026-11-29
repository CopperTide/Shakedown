"""E1: Shakedown's built-in AI review (Sonnet through Claude Code, in one prompt) on the new cases.

The review is not blind: it reads the planted disruptions and what the parts report of them. So
this favours it over the assistant, which must find the cause without that. It may name several
steps for each thing that went wrong. It is right when the first thing names a right step; "any"
counts every thing. That was fixed before the first result.

Uses the machine's Claude login, no API key. Stored reviews are read, not made again.

    python3 review_eval.py            # makes results/review.jsonl and prints the numbers
"""

import json
import pathlib
import re
import statistics as st
import time

from report import wilson
from shakedown import call

HERE = pathlib.Path(__file__).parent
OUT = HERE / "results" / "review.jsonl"
MINUTES = 6


def review_of(branch):
    """The stored review of `branch` once it is there, made if needed."""
    path = f"/api/branches/{branch}/review"
    got, until = call("POST", path, {}), time.monotonic() + MINUTES * 60
    while got.get("status") in ("running", "pending") and time.monotonic() < until:
        time.sleep(5)
        got = call("GET", path)
    return got


def steps_in(finding):
    """Every step number a finding names."""
    return {int(n) for n in re.findall(r"\d+", json.dumps(finding.get("steps", [])))}


def main():
    done = {json.loads(line)["branch"] for line in OUT.read_text().splitlines()} if OUT.exists() else set()
    for case in json.loads((HERE / "cases_fresh.json").read_text()):
        if case["branch"] in done:
            continue
        got = review_of(case["branch"])
        review = got.get("review") or got.get("result") or {}
        found = [steps_in(f) for f in review.get("went_wrong", [])]
        right = set(case["right_steps"])
        row = {"branch": case["branch"], "fault": case["fault"], "task": case["task"],
               "right_steps": case["right_steps"], "status": got.get("status"), "named": [sorted(f) for f in found],
               "first_right": bool(found) and bool(found[0] & right),
               "any_right": any(f & right for f in found), "stored": got}
        with OUT.open("a") as f:
            f.write(json.dumps(row) + "\n")
        print(row["fault"], row["task"], row["status"], "named", row["named"], "right", case["right_steps"],
              row["first_right"], row["any_right"], flush=True)
    rows = [json.loads(line) for line in OUT.read_text().splitlines()]
    for key in ("first_right", "any_right"):
        k, n = sum(r[key] for r in rows), len(rows)
        print(f"{key}: {k} of {n} ({wilson(k, n)[0]:.0%} to {wilson(k, n)[1]:.0%})")
    sizes = [len(set().union(*map(set, r["named"]))) if r["named"] else 0 for r in rows]
    print("steps named in a review (median):", st.median(sizes))


if __name__ == "__main__":
    main()
