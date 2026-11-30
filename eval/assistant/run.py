"""Asks the assistant, through the running app, why each case failed, and scores its diagnosis.

Every question is the one a person would type, "why did this fail?", with nothing but the open
run as its context. Conversations are blind: what the record says about planted faults is hidden
(see `Options::blind`). Every request for approval is declined. One line per answer goes to
results/<out>.jsonl; a line already there is not asked again, so a stopped evaluation goes on.

    python3 run.py --configs full always_big --repeats 3 --out main
    ANTHROPIC_API_KEY=... uv run --with anthropic python run.py --configs one_prompt ...
"""

import argparse
import json
import os
import pathlib
import threading
import time
from concurrent.futures import ThreadPoolExecutor

from shakedown import call

HERE = pathlib.Path(__file__).parent
QUESTION = "why did this fail?"
AT_ONCE = 3
MINUTES = 10

# Each changes one part of the default, so a difference is that part's.
CONFIGS = {
    "full": {},
    "no_router": {"routing": "off"},
    "router_each_step": {"routing": "step"},
    "always_big": {"routing": "off", "tier": "deep"},
    "no_cache": {"cache": False},
    "no_notes": {"notes": "off"},
    "truncated_notes": {"notes": "truncate"},
    "haiku_router": {"fast_router": True},
    "step_checks": {"step_checks": True},
    "no_screen": {},
    "named_run": {},
}
# What is asked differently: without the open run, and without it but naming the run.
NO_SCREEN = {"no_screen": QUESTION, "named_run": "why did the run with branch {branch} fail?"}
ONE_PROMPT = "one_prompt"
BIG = "claude-opus-5-5"


def asked(case, config):
    """The question and the screen that go with `config`."""
    if config in NO_SCREEN:
        return NO_SCREEN[config].format(branch=case["branch"]), {"path": "/"}
    page = f"/runs/{case['run']}/{case['branch']}" if case["branch"] else "/"
    screen = {"path": page}
    return case.get("question", QUESTION), screen


def ask(case, options, config="full"):
    """The conversation after one question, with every approval declined."""
    made = call("POST", "/api/assistant/sessions", {"options": {"blind": True, **options}})
    path = f"/api/assistant/sessions/{made['id']}"
    question, screen = asked(case, config)
    call("POST", f"{path}/messages", {"text": question, "screen": screen})
    until = time.monotonic() + MINUTES * 60
    while True:
        view = call("GET", path)
        for item in view["items"]:
            if item.get("state") == "waiting":
                decline(path, item["id"])
        if not view["running"]:
            return view
        if time.monotonic() > until:
            call("POST", f"{path}/stop", {})
        time.sleep(0.5)


def decline(path, item):
    try:
        note = "Not now. Only explain the failure."
        call("POST", f"{path}/decisions", {"item": item, "allow": False, "note": note})
    except RuntimeError:
        pass  # It was decided between two looks.


def answer_of(view):
    """What the conversation found and used."""
    items = view["items"]
    tools = [i for i in items if i["kind"] == "tool"]
    found = [t["result"] for t in tools if t["name"] == "report_diagnosis" and t["state"] == "done"]
    end = next(i for i in items if i["kind"] == "end")
    plan = next((i for i in items if i["kind"] == "plan"), {})
    text = "\n".join(i["text"] for i in items if i["kind"] == "text")
    return {
        "session": view["id"],
        "diagnosis": found[-1] if found else None,
        "end": end["end"],
        "seconds": end["seconds"],
        "usage": end["usage"],
        "helpers": end["helpers"],
        "tier": plan.get("tier"),
        "model": plan.get("model"),
        "router": plan.get("router"),
        "router_seconds": plan.get("seconds"),
        "read_first": plan.get("read_first"),
        "tools": [t["name"] for t in tools],
        "failed_tools": sum(t["state"] == "failed" for t in tools),
        "text": text,
    }


# ---------------------------------------------------------------- the one-prompt baseline

ASK_ONE = """Below is the whole record of a run in which AI agents failed a task. Find the step where \
it first went wrong: the earliest one that, done differently or answered truthfully, would have \
prevented the failure. If a system gave a wrong answer, lost a write or failed, that is the call that \
got it, and the source is "world"; if an agent made the mistake, the source is "agent"."""

ONE_SCHEMA = {
    "type": "object",
    "properties": {
        "cause": {"type": "string"},
        "step": {"type": "integer"},
        "source": {"type": "string", "enum": ["agent", "world"]},
    },
    "required": ["cause", "step", "source"],
    "additionalProperties": False,
}


def record_of(branch):
    """The overview and every step, as the assistant can read them, without what a blind
    conversation hides."""
    overview = call("GET", f"/api/branches/{branch}/overview")
    overview.pop("disruptions", None)
    overview.pop("world_events", None)
    lines, start = [], 1
    while start:
        page = call("GET", f"/api/branches/{branch}/steps?from={start}&detail=full")
        lines.append(page["steps"])
        start = page["next"]
    hidden = ("[world] world_event", "[setup]", "] run of task")
    steps = [s for s in "\n".join(lines).split("\n") if not any(h in s[:60] for h in hidden)]
    return json.dumps(overview) + "\n\n" + "\n".join(steps)


def one_prompt(case):
    import anthropic

    client = anthropic.Anthropic(api_key=os.environ["ANTHROPIC_API_KEY"])
    started = time.monotonic()
    reply = client.messages.create(
        model=BIG,
        max_tokens=16000,
        thinking={"type": "adaptive"},
        output_config={"effort": "medium", "format": {"type": "json_schema", "schema": ONE_SCHEMA}},
        messages=[{"role": "user", "content": f"{ASK_ONE}\n\n{record_of(case['branch'])}"}],
    )
    text = next((b.text for b in reply.content if b.type == "text"), "")
    u = reply.usage
    cost = (u.input_tokens * 4 + u.output_tokens * 20) / 1e6  # list price, docs/prices.toml
    return {
        "diagnosis": json.loads(text) if reply.stop_reason == "end_turn" else None,
        "end": reply.stop_reason,
        "seconds": time.monotonic() - started,
        "model": BIG,
        "usage": {"calls": 1, "input_tokens": u.input_tokens, "output_tokens": u.output_tokens,
                  "cache_read_tokens": 0, "cache_write_tokens": 0, "cost_usd": cost,
                  "uncached_cost_usd": cost, "first_token_seconds": None},
    }


# ---------------------------------------------------------------- scoring


def score(case, diagnosis):
    """Right means a step that names the planted cause (`right_steps` in make_cases.py). The
    source (an agent or the world) is scored apart."""
    if not diagnosis:
        return {"answered": False, "run_right": False, "step_right": False,
                "source_right": False}
    return {
        "answered": True,
        "run_right": (right_run := diagnosis.get("branch", case["branch"]) == case["branch"]),
        "step_right": right_run and diagnosis["step"] in case["right_steps"],
        "steps_off": diagnosis["step"] - case["step"],
        "source_right": diagnosis["source"] == case["source"],
    }


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--configs", nargs="+", default=list(CONFIGS), choices=[*CONFIGS, ONE_PROMPT])
    p.add_argument("--repeats", type=int, default=3)
    p.add_argument("--cases", default="cases.json")
    p.add_argument("--out", default="main")
    p.add_argument("--at-once", type=int, default=AT_ONCE, help="how many questions at a time")
    p.add_argument("--development", action="store_true",
                   help="ask the development cases instead of the others")
    p.add_argument("--max-usd", type=float, help="start no more questions once the answers, "
                   "those not counted too, cost this much (one under way may still end)")
    a = p.parse_args()
    cases = [c for c in json.loads((HERE / a.cases).read_text())
             if c.get("development", False) == a.development]
    out = HERE / "results" / f"{a.out}.jsonl"
    out.parent.mkdir(exist_ok=True)
    lines = out.read_text().splitlines() if out.exists() else []
    done = {(r["config"], r["branch"], r["repeat"]) for r in map(json.loads, lines)}
    # Configurations take turns, so a slow or busy hour falls on all of them.
    todo = [(c, case, n) for n in range(a.repeats) for case in cases for c in a.configs]
    todo = [t for t in todo if (t[0], t[1]["branch"], t[2]) not in done]
    write = threading.Lock()
    kept_apart = out.with_name(f"{a.out}_failed.jsonl")
    before = [*lines, *(kept_apart.read_text().splitlines() if kept_apart.exists() else [])]
    spent = [sum(json.loads(line)["usage"]["cost_usd"] for line in before)]

    def work(job):
        config, case, n = job
        with write:
            if a.max_usd is not None and spent[0] >= a.max_usd:
                return
        try:
            got = one_prompt(case) if config == ONE_PROMPT else answer_of(ask(case, CONFIGS[config], config))
        except Exception as e:  # One failure must not end the evaluation; it is asked again later.
            print(config, case["fault"], case["task"], f"not recorded: {type(e).__name__}", flush=True)
            return
        # An answer the provider cut off (a rate limit, an outage) says nothing about the
        # assistant, whatever the configuration. It is kept apart and asked again next time.
        kept = out if got["end"] != "failed" else kept_apart
        row = {"config": config, "repeat": n, "fault": case["fault"], "task": case["task"],
               "branch": case["branch"], "steps": case["steps"], "truth_step": case["step"],
               "truth_source": case["source"], **score(case, got["diagnosis"]), **got}
        with write, kept.open("a") as f:
            f.write(json.dumps(row) + "\n")
            spent[0] += got["usage"]["cost_usd"]
        print(config, case["fault"], case["task"], n, "NOT COUNTED" if kept != out else
              "right" if row["step_right"] else
              f"wrong ({(got['diagnosis'] or {}).get('step')}, not {case['step']})",
              f"${got['usage']['cost_usd']:.3f} {got['seconds']:.0f}s", flush=True)

    with ThreadPoolExecutor(a.at_once) as pool:
        list(pool.map(work, todo))
    if a.max_usd is not None and spent[0] >= a.max_usd:
        print(f"stopped at the cost limit: ${spent[0]:.2f}")


if __name__ == "__main__":
    main()
