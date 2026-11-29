"""How much of a long run's notes does a fork reuse? Forks a long run late, then has the assistant
read the parent and the fork. Writes results/notes_reuse.json.

    python3 notes_reuse.py <branch> <step>
"""

import json
import pathlib
import sys
import time

from shakedown import call, wait_for_branch

HERE = pathlib.Path(__file__).parent
ASK = "Use read_run on the open run once, then say in one sentence how it ended. Nothing else."


def wait_for_answer(path):
    while True:
        view = call("GET", path)
        if not view["running"]:
            return view
        time.sleep(0.5)


def read(run, branch):
    """What reading `branch` took. Not blind: a blind conversation can't open a fork."""
    path = f"/api/assistant/sessions/{call('POST', '/api/assistant/sessions', {})['id']}"
    screen = {"path": f"/runs/{run}/{branch}"}
    call("POST", f"{path}/messages", {"text": ASK, "screen": screen})
    items = wait_for_answer(path)["items"]
    reads = [i for i in items if i.get("name") == "read_run" and i["state"] == "done"]
    end = next(i for i in items if i["kind"] == "end")
    return {"branch": branch, "helpers_cost_usd": end["helpers"]["cost_usd"],
            "reads": [[r["result"]["how"], round(r["seconds"], 1)] for r in reads]}


def main():
    branch, step = sys.argv[1], int(sys.argv[2])
    parent = call("GET", f"/api/branches/{branch}?lean=1")
    forked = call("POST", f"/api/branches/{branch}/fork", {"at_seq": step})
    fork = wait_for_branch(forked["branch_id"])
    out = {"parent_events": len(parent["events"]), "forked_at": forked["start_seq"],
           "fork_events": len(fork["events"]), "fork_status": fork["status"],
           "answers": [read(parent["run_id"], b) for b in (branch, fork["id"])]}
    (HERE / "results" / "notes_reuse.json").write_text(json.dumps(out, indent=1) + "\n")
    print(json.dumps(out, indent=1))


if __name__ == "__main__":
    main()
