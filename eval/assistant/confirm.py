"""Checks every case against a control: did the planted fault really make the run fail?

make_cases.py kept a case when reruns without the fault passed at least once in two. That is too
weak: some tasks fail now and then anyway, so a pass can be luck. Here each case is rerun from its
planted step four times with the fault still there and four times without it. It is `controlled`
if at least three of the four without it pass and at least three of the four with it fail.

The rule was written after the main evaluation had started, when three cases were missed by nearly
every configuration. It looks only at these reruns, never at an answer, and is applied to every
case alike. Results are reported for all cases and for the controlled ones. Writes
controls.json; a case already in it is not rerun.

    python3 confirm.py               # CASES_SET=_fresh for cases_fresh.json
"""

import json
import pathlib
from concurrent.futures import ThreadPoolExecutor

from make_cases import AGENT, SET
from shakedown import call, wait_for_branch

HERE = pathlib.Path(__file__).parent
RERUNS = 4
NEEDED = 3
AT_ONCE = 4


def without_fault(case):
    """The fork change that takes the case's fault out."""
    if case["source"] == "world":
        return {"disruptions": {"remove": [case["fault"]]}}
    agent = AGENT[case["fault"]]["agent"]
    team = call("GET", f"/api/branches/{case['branch']}?lean=1")["team"]
    prompt = next(a["prompt"] for a in team["agents"] if a["id"] == agent)
    clean = prompt.removesuffix("\n\n" + AGENT[case["fault"]]["sentence"])
    if clean == prompt:
        raise RuntimeError("the planted sentence isn't at the end of the prompt")
    return {"changes": {agent: {"prompt": clean}}}


def rerun(job):
    case, change = job
    body = {"at_seq": case["step"], **change}
    try:
        forked = call("POST", f"/api/branches/{case['branch']}/fork", body)
        return wait_for_branch(forked["branch_id"])["status"]
    except (RuntimeError, TimeoutError) as e:
        return f"error: {e}"


def check(case):
    kinds = {"with_fault": {}, "without_fault": without_fault(case)}
    jobs = [(case, change) for change in kinds.values() for _ in range(RERUNS)]
    with ThreadPoolExecutor(AT_ONCE) as pool:
        ended = list(pool.map(rerun, jobs))
    with_fault, without = ended[:RERUNS], ended[RERUNS:]
    failed, passed = with_fault.count("failed"), without.count("passed")
    return {"with_fault": with_fault, "without_fault": without,
            "controlled": failed >= NEEDED and passed >= NEEDED}


def main():
    file = HERE / f"controls{SET}.json"
    controls = json.loads(file.read_text()) if file.exists() else {}
    for case in json.loads((HERE / f"cases{SET}.json").read_text()):
        if case["branch"] in controls:
            continue
        got = check(case)
        controls[case["branch"]] = {"fault": case["fault"], "task": case["task"], **got}
        file.write_text(json.dumps(controls, indent=1) + "\n")
        print(case["fault"], case["task"], "with:", got["with_fault"], "without:",
              got["without_fault"], "CONTROLLED" if got["controlled"] else "not controlled",
              flush=True)


if __name__ == "__main__":
    main()
