"""Checks the numbers the assistant gave for the optimization round against the raw runs.

Reads the experiment it ran (32 Claude Code Haiku runs on retail task 27: four teams, 8 runs each,
on paired seeds) and works out pass rate, cost, time and tokens again, run by run. It also checks
its claim that the single agent was cheaper and faster on every run. Writes results/optimize.json.
Needs the database the experiment ran in; results/optimize.json keeps the runs.

    python3 optimize_check.py
"""

import json
import pathlib
import statistics as st
from math import comb

from shakedown import call

HERE = pathlib.Path(__file__).parent
EXPERIMENT = "4db08c79842c445faa378d685a2d119e"


def runs_of(setup):
    """Each run of a setup: how it ended, its cost, time and tokens."""
    out = []
    for r in call("GET", f"/api/suites/{setup['id']}")["runs"]:
        events = call("GET", f"/api/branches/{r['branch_id']}?lean=1")["events"]
        ends = [e["payload"] for e in events if e["kind"] == "agent_end"]
        out.append({"repeat": r["repeat"], "branch": r["branch_id"], "status": r["status"],
                    "cost": sum(e.get("cost_usd") or 0 for e in ends),
                    "seconds": (r.get("outcome") or {}).get("measured_s"),
                    "tokens": sum(e.get("tokens") or 0 for e in ends),
                    "cost_source": sorted({str(e.get("cost_source")) for e in ends})})
    return out


def fisher(a, n1, b, n2):
    """Fisher's exact test, two-sided, for a of n1 against b of n2."""
    total, k = n1 + n2, a + b
    chance = lambda x: comb(n1, x) * comb(n2, k - x) / comb(total, k)  # noqa: E731
    all_x = range(max(0, k - n2), min(n1, k) + 1)
    return sum(chance(x) for x in all_x if chance(x) <= chance(a) + 1e-12)


def mean(rows, key):
    return st.mean(r[key] for r in rows)


def main():
    experiment = call("GET", f"/api/experiments/{EXPERIMENT}")
    setups = experiment.get("setups") or experiment["suites"]
    runs = {s["name"]: runs_of(s) for s in setups}
    base = runs["Baseline"]
    for name, rows in runs.items():
        passed = sum(r["status"] == "passed" for r in rows)
        wins = {k: max(r[k] for r in rows) < min(r[k] for r in base) for k in ("cost", "seconds")}
        print(f"{name}: passed {passed}/{len(rows)}, ${mean(rows, 'cost'):.4f}, "
              f"{mean(rows, 'seconds'):.1f} s, {mean(rows, 'tokens') / 1000:.0f}k tokens; "
              f"its worst run beats the baseline's best: {wins}")
    ok = [sum(r["status"] == "passed" for r in runs[n]) for n in ("Baseline", "Single agent")]
    print(f"Fisher's exact test, {ok[0]}/8 against {ok[1]}/8: p = {fisher(ok[0], 8, ok[1], 8):.2f}")
    file = HERE / "results" / "optimize.json"
    file.write_text(json.dumps({"experiment": EXPERIMENT, "runs": runs}, indent=1) + "\n")


if __name__ == "__main__":
    main()
