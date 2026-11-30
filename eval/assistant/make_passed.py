"""Runs each retail task from the start, with nothing planted, to have passed runs that are no
forks: a fork of a failed run starts with the failed run's steps, so where the two first differ
gives the planted step away. A failed run is compared with one of these (decisions/traces.py).

Uses the team and the cost limit of make_cases.py. Every run is written down, passed or not.
Only for a copy of the project's data: it starts paid runs.

    SHAKEDOWN_URL=http://127.0.0.1:4512 python3 make_passed.py --repeats 2
"""

import argparse
import json
import pathlib
from concurrent.futures import ThreadPoolExecutor

from make_cases import AT_ONCE, TEAM, default_team, start
from shakedown import BASE, call

OUT = pathlib.Path(__file__).parent / "passed_runs.json"


def one(task):
    try:
        run = start(task, default_team())
    except (RuntimeError, TimeoutError) as e:
        return {"task": task, "team": TEAM, "status": "error", "why": str(e)[:300]}
    print(task, run["status"], flush=True)
    return {"task": task, "team": TEAM, "branch": run["id"], "run": run["run_id"], "status": run["status"]}


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--repeats", type=int, default=2)
    p.add_argument("--tasks", nargs="+")
    a = p.parse_args()
    if BASE.endswith(":4510"):
        raise SystemExit("this starts paid runs: set SHAKEDOWN_URL to a copy")
    tasks = a.tasks or [t["id"] for t in call("GET", "/api/tasks")]
    with ThreadPoolExecutor(AT_ONCE) as pool:
        made = list(pool.map(one, [t for t in tasks for _ in range(a.repeats)]))
    old = json.loads(OUT.read_text()) if OUT.exists() else []
    OUT.write_text(json.dumps(old + made, indent=1) + "\n")
    print(f"{sum(m['status'] == 'passed' for m in made)} of {len(made)} passed")


if __name__ == "__main__":
    main()
