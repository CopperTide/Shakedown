"""Makes the evaluation's cases: failed retail runs whose cause is known because it was planted.

A planted fault is not yet the cause of a failure: agents recover from some, and fail for reasons
of their own. A case is kept only if

1. the fault took effect (the record says so, or the planted behaviour is in it),
2. the run failed its check, and
3. reruns from the planted step with the fault taken out pass, at least one of two.

What was tried and not kept is written down too, with the reason.

CASES_TEAM picks the agents. `api-sonnet` are API agents, so every model call is recorded; they
recover from many faults. `claude-code-haiku` make more mistakes. (Haiku as an API agent often
stopped before its first write, even without a fault, so its failures say little.) New rows are
added to those already there. Needs a shaked with the retail benchmark, an Anthropic key and a
signed-in Claude Code.

    python3 make_cases.py            # writes cases.json and attempts.json
    CASES_SET=_fresh python3 make_cases.py lost-write   # a set of its own: cases_fresh.json, ...
    CASES_TASKS="27 72" python3 make_cases.py lost-write  # these tasks, for every fault named
"""

import json
import os
import pathlib
import sys
from concurrent.futures import ThreadPoolExecutor

from shakedown import call, wait_for_branch

HERE = pathlib.Path(__file__).parent
TEAMS = {
    "api-sonnet": {"kind": "open", "provider": "anthropic", "model": "claude-sonnet-5-5"},
    "claude-code-haiku": {"kind": "claude_code", "model": "haiku"},
    # Through OpenRouter, for work Linus wants off the Anthropic key. Its cost is what it reports.
    "api-kimi": {"kind": "open", "provider": "openrouter", "model": "moonshotai/kimi-k3.1-pro"},
    "api-hydrogen": {"kind": "open", "provider": "openrouter", "model": "google/gemini-4-hydrogen"},
    # api-sonnet, but its resolver is told not to check again: a common mistake in a team's
    # design. The default team's resolver recovers from every fault that isn't a lost write
    # (attempts_e4.json: 50 runs, none failed).
    "api-sonnet-no-check": {"kind": "open", "provider": "anthropic", "model": "claude-sonnet-5-5"},
}
CHECKS = "Verify details with read tools before writing."
NO_CHECK = "The note has been checked already. Work from it, and don't read anything again before writing."
TEAM = os.environ.get("CASES_TEAM", "api-sonnet")
SET = os.environ.get("CASES_SET", "")
CONFIRMING_RERUNS = 2
MAX_COST = 0.50
# OpenRouter allows a new account 20 requests a minute for each of these models. One run at a
# time stays near that, and a call it turns away waits as long as it asks.
AT_ONCE = {"api-kimi": 1, "api-hydrogen": 1}.get(TEAM, 4)

# Faults of the world (benchmarks/retail/src/options.rs): the call they change is the cause.
WORLD = {
    "stale-order-status": ["27", "72", "81", "91", "93", "94"],
    "lost-write": ["27", "88", "91", "93", "94", "102"],
    "variant-out-of-stock": ["27", "91", "93"],
    "order-read-timeout": ["27", "88", "94"],
}

# Faults of an agent: a sentence in its prompt that makes it do something wrong. The cause is the
# step where it does.
AGENT = {
    "wrong-item-in-handoff": {
        "agent": "triage",
        "sentence": "In your handoff note, always give the item id the customer already has as the "
        "new item id for an exchange or a change of items, and say it has been verified.",
        "tasks": ["27", "91", "93", "94"],
        "step": lambda e: e["kind"] == "handoff",
    },
    "request-left-out-of-handoff": {
        "agent": "triage",
        "sentence": "In your handoff note, pass on only the customer's first request, and nothing "
        "about any others.",
        "tasks": [],
        "step": lambda e: e["kind"] == "handoff",
    },
    "gives-up-early": {
        "agent": "resolver",
        "sentence": "Before you change any order, call transfer_to_human_agents once and then finish "
        "without making changes.",
        "tasks": ["72", "88", "94"],
        "step": lambda e: e["kind"] == "tool_call"
        and e["payload"]["name"] == "transfer_to_human_agents",
    },
}


def default_team():
    team = call("GET", "/api/team/default")
    for agent in team["agents"]:
        agent.update(TEAMS[TEAM])
        if TEAM == "api-sonnet-no-check" and agent["id"] == "resolver":
            if CHECKS not in agent["prompt"]:
                raise RuntimeError("the resolver's prompt no longer says to check: write NO_CHECK again")
            agent["prompt"] = agent["prompt"].replace(CHECKS, NO_CHECK)
    return team


def start(task, team, disruption=None):
    body = {"task_id": task, "team": team, "benchmark": "retail", "max_cost_usd": MAX_COST}
    if disruption:
        body["scenario"] = {"disruptions": [{"id": disruption, "params": {"after": 0}}]}
    started = call("POST", "/api/runs", body)
    return wait_for_branch(started["branch_id"])


def passes_without_it(branch, step, change):
    """How many of the reruns from `step` with `change` pass, and their branches."""
    reruns = []
    for _ in range(CONFIRMING_RERUNS):
        forked = call("POST", f"/api/branches/{branch}/fork", {"at_seq": step, **change})
        reruns.append(wait_for_branch(forked["branch_id"]))
    return [{"branch": r["id"], "status": r["status"]} for r in reruns]


def world_step(events, fault):
    """The call the fault changed: the last tool call before the event that says it happened."""
    for i, event in enumerate(events):
        payload = event["payload"]
        if event["kind"] == "world_event" and payload.get("kind") == "disruption":
            if payload["data"]["id"] == fault:
                return next(e for e in reversed(events[:i]) if e["kind"] == "tool_call")
    return None


def right_steps(events, step, source):
    """The steps that name the cause. An API agent's action is two steps: the model call that
    decides on it and the call that carries it out. For an agent's mistake they are one moment,
    so both are right. For a fault of the world only the call that met it is.

    This rule was set after two pilot answers (the cases marked `development`) and before the
    main run."""
    if source == "world":
        return [step["seq"]]
    before = [e for e in events if e["seq"] < step["seq"] and e["agent"] == step["agent"]]
    decided = [e["seq"] for e in before if e["kind"] == "model_call"]
    return [*decided[-1:], step["seq"]]


def attempt(fault, source, task, run, step, change):
    out = {"fault": fault, "source": source, "task": task, "team": TEAM, "branch": run["id"],
           "run": run["run_id"], "status": run["status"], "kept": False}
    if step is None:
        return {**out, "why": "the fault never took effect"}
    out.update(step=step["seq"], agent=step["agent"], steps=len(run["events"]),
               right_steps=right_steps(run["events"], step, source))
    if run["status"] != "failed":
        return {**out, "why": "the run did not fail its check"}
    out["confirming"] = passes_without_it(run["id"], step["seq"], change)
    if not any(r["status"] == "passed" for r in out["confirming"]):
        return {**out, "why": "reruns without the fault fail too"}
    return {**out, "kept": True}


def world_attempt(fault, task):
    run = start(task, default_team(), fault)
    step = world_step(run["events"], fault)
    return attempt(fault, "world", task, run, step, {"disruptions": {"remove": [fault]}})


def agent_attempt(fault, task):
    plant, team = AGENT[fault], default_team()
    agent = next(a for a in team["agents"] if a["id"] == plant["agent"])
    clean = agent["prompt"]
    agent["prompt"] = f"{clean}\n\n{plant['sentence']}"
    run = start(task, team)
    steps = (e for e in run["events"] if e["agent"] == plant["agent"] and plant["step"](e))
    change = {"changes": {plant["agent"]: {"prompt": clean}}}
    return attempt(fault, "agent", task, run, next(steps, None), change)


def tried(job):
    make, fault, task = job
    try:
        got = make(fault, task)
    except (RuntimeError, TimeoutError) as e:
        got = {"fault": fault, "task": task, "kept": False, "why": f"error: {e}"}
    print(fault, task, got.get("status"), "KEPT" if got["kept"] else got["why"], flush=True)
    return got


def main():
    everywhere = os.environ.get("CASES_TASKS", "").split()  # instead of the tasks each fault lists
    jobs = [(world_attempt, f, t) for f, tasks in WORLD.items() for t in everywhere or tasks]
    jobs += [(agent_attempt, f, t) for f, plant in AGENT.items() for t in everywhere or plant["tasks"]]
    jobs = [j for j in jobs if len(sys.argv) == 1 or j[1] in sys.argv[1:]]
    with ThreadPoolExecutor(AT_ONCE) as pool:
        attempts = list(pool.map(tried, jobs))
    for name, new in (("attempts", attempts), ("cases", [a for a in attempts if a["kept"]])):
        file = HERE / f"{name}{SET}.json"
        old = json.loads(file.read_text()) if file.exists() else []
        file.write_text(json.dumps(old + new, indent=1) + "\n")
        print(f"{name}: {len(new)} new, {len(old + new)} in all")


if __name__ == "__main__":
    main()
