"""Do subagents and a warm cache help? (A4 in section 8 of the design.)

Questions about three recorded runs at once, whose answers code works out from the record: each
run's status, how many tool calls its agents made, the step of their first tool call that returned
an error, what the run cost, and how often its agents called one tool. Each fact is scored on its
own. The runs are named in the question; none is open.

Every configuration is blind (`blind: true`). A run's overview names its planted disruptions, and
a subagent reads runs with the same options as the assistant, so without it both could read the
label of a fault instead of the record. Blind also hides forks, the project brief and the setup's
own steps, and offers only the first 12 operations, the same for every configuration. No fact
asked here depends on what blind hides: status, the agents' own tool calls and their errors stay,
and a cost is asked only for runs whose setup made no model call. Configurations, each changing
one thing:
- `full`: the default.
- `cold`: `warm: false`, so subagents that share a prompt start together, instead of the rest after
  the first one's first output.
- `no_delegate`: `delegate: false`, without the tool.

A group has three runs, the most one `delegate` call takes. For each answer it records the facts
that are right, the `delegate` calls, their tasks and how they ended, the claims that were checked
and verified (`checked` in the result), the cost, the share of the prompt read from the cache, and
the time. Every card is declined: nothing here needs one.

The runs are picked once from the newest finished first branches (half passed where possible) and
kept in delegate_runs.json with their facts, so every later answer is about the same runs. A line
already in results/<out>.jsonl is not asked again. An answer that doesn't count (see answers.py)
goes to results/<out>_failed.jsonl and is asked again next time.

    python3 delegate_eval.py --pick                   # only picks the runs and prints their facts
    python3 delegate_eval.py --repeats 3 --out delegate
    python3 delegate_eval.py --report --out delegate
"""

import argparse
import json
import pathlib
import re
import statistics
import traceback
from collections import Counter

import answers
from answers import Ledger, cost
from shakedown import RUNNING, call
from stats import bootstrap_mean, share

HERE = pathlib.Path(__file__).parent
RUNS = HERE / "delegate_runs.json"
BLIND = {"blind": True}
CONFIGS = {"full": BLIND, "cold": {**BLIND, "warm": False}, "no_delegate": {**BLIND, "delegate": False}}
# `delegate` takes 1 to 3 tasks, so one call can give each run of a group its own subagent.
GROUPS, PER_GROUP = 2, 3
# Subagents that share a prompt start one after another only from this many on (warm.rs).
WARM_FROM = 3
MINUTES = 10
SETUP = "setup"  # The actor of the setup's steps, which blind hides (exec/setup.rs).
DECLINE = "Not now. Only answer the question."
QUESTIONS = {
    "overview": "for these runs: {ids}. did each pass or fail, how many tool calls did its agents make, "
                "and at which step did a tool call first return an error (none if no call did)? end with "
                "one line per run, exactly: ANSWER <branch id>: status=<status>; tool_calls=<number>; "
                "first_error=<step or none>",
    "spend": "what did each of these runs cost, and how many times did its agents call {tool}? {ids}. "
             "end with one line per run, exactly: ANSWER <branch id>: cost=<dollars>; calls=<number>",
}
# Which facts each question asks for, by the name the ANSWER line gives them.
ASKED = {"overview": ("status", "tool_calls", "first_error"), "spend": ("cost", "calls")}


# ---------------------------------------------------------------- the runs and their facts


def agents_calls(branch):
    """The tool calls of the team's agents, in order: what the overview counts per agent."""
    ids = {a.get("id") for a in (branch.get("team") or {}).get("agents") or []}
    return [e for e in branch["events"] if e["kind"] == "tool_call" and e.get("agent") in ids]


def error_of(event):
    """A call's error as the overview reads it: a string that isn't empty."""
    error = (event.get("payload") or {}).get("error")
    return error if isinstance(error, str) and error else None


def cost_of(branch):
    """What shaked reports the run cost; None when it isn't known, or when the setup made a model
    call, which a blind reading leaves out of the cost."""
    setup_paid = any(e.get("agent") == SETUP and e["kind"] in ("model_call", "agent_end") for e in branch["events"])
    usd = (((branch.get("metrics") or {}).get("cost")) or {}).get("usd")
    return None if setup_paid or usd is None else round(usd, 4)


def disrupted(branch):
    """Whether a disruption was planted: what blind hides, kept to split the results by."""
    start = next((e["payload"] for e in branch["events"] if e["kind"] == "run_start"), {}) or {}
    said = any(e["kind"] == "world_event" and (e.get("payload") or {}).get("kind") == "disruption"
               for e in branch["events"])
    return bool(start.get("scenario")) or said


def facts(branch):
    calls = agents_calls(branch)
    errors = [e["seq"] for e in calls if error_of(e)]
    return {"status": branch["status"], "tool_calls": len(calls),
            "first_error": errors[0] if errors else None, "cost": cost_of(branch),
            "tools": dict(Counter((e.get("payload") or {}).get("name") for e in calls)),
            "disrupted": disrupted(branch)}


def pick():
    """Finished first branches with agent tool calls, newest first: half passed where possible,
    in groups of PER_GROUP, each with the tool its agents called most."""
    found = {"passed": [], "other": []}
    for run in call("GET", "/api/runs?limit=200"):
        first = next((b for b in run["branches"] if not b.get("parent_id")), None)
        if not first or first["status"] in RUNNING or not first.get("ended_at"):
            continue
        branch = call("GET", f"/api/branches/{first['id']}?lean=1")
        known = facts(branch)
        if known["tool_calls"]:
            found["passed" if known["status"] == "passed" else "other"].append({"branch": branch["id"], **known})
    need = GROUPS * PER_GROUP
    passed = found["passed"][:need // 2]
    chosen = passed + found["other"][:need - len(passed)]
    if len(chosen) < need:
        raise SystemExit(f"only {len(chosen)} finished runs with tool calls; {need} are needed. Make some first.")
    groups = [chosen[i::GROUPS] for i in range(GROUPS)]  # Interleaved, so each mixes both kinds.
    return [{"name": f"g{n + 1}", "runs": g, "tool": most_called(g)} for n, g in enumerate(groups)]


def most_called(runs):
    total = Counter()
    for r in runs:
        total.update(r["tools"])
    return min(total, key=lambda name: (-total[name], name))


def groups():
    if not RUNS.exists():
        RUNS.write_text(json.dumps({"groups": pick()}, indent=1) + "\n")
    return json.loads(RUNS.read_text())["groups"]


def truth(group, question):
    """Each run's facts the question asks for, under the names the ANSWER line uses. A cost that
    isn't known is left out."""
    out = {}
    for r in group["runs"]:
        known = {**r, "calls": r["tools"].get(group["tool"], 0)}
        out[r["branch"]] = {k: known[k] for k in ASKED[question] if not (k == "cost" and known[k] is None)}
    return out


# ---------------------------------------------------------------- scoring


def said(text, branches):
    """What the ANSWER lines say, by the full branch id their (possibly short) id names."""
    out = {}
    for given, rest in re.findall(r"ANSWER\W*([0-9a-f]{6,})\W*:?\s*(.+)", text):
        matches = [b for b in branches if b.startswith(given)]
        if len(matches) == 1:
            pairs = (p.split("=", 1) for p in rest.split(";") if "=" in p)
            out[matches[0]] = {k.strip().strip("`*").lower(): v.strip().strip("`*").strip() for k, v in pairs}
    return out


def first_number(text):
    found = re.search(r"-?\d[\d,]*(?:\.\d+)?", text or "")
    return float(found[0].replace(",", "")) if found else None


def fact_right(name, want, got):
    if got is None:
        return False
    if name == "status":
        return got.lower().strip(".") == str(want).lower()
    if name == "first_error" and want is None:
        return got.lower().strip(".") in ("none", "no", "-", "n/a", "no error")
    number = first_number(got)
    if number is None:
        return False
    if name == "cost":
        return abs(number - want) <= max(0.001, 0.05 * want)
    return number == want


def score(text, truths):
    """How many facts are right, of how many were asked, and each one's verdict."""
    answers_ = said(text, list(truths))
    verdicts = {f"{b[:8]}.{k}": fact_right(k, v, answers_.get(b, {}).get(k))
                for b, wanted in truths.items() for k, v in wanted.items()}
    return sum(verdicts.values()), len(verdicts), verdicts


def results_of(tool):
    """The `results` of a `delegate` item: one entry per task (docs/assistant.md)."""
    value = tool.get("result")
    if isinstance(value, str):
        try:
            value = json.loads(value)
        except ValueError:
            return []
    return value.get("results") or [] if isinstance(value, dict) else []


def delegations(tools):
    """What the `delegate` calls did: tasks, how each ended, claims checked and verified."""
    calls = [t for t in tools if t["name"] == "delegate"]
    results = [r for t in calls for r in results_of(t)]
    tasks = [(t.get("input") or {}).get("tasks") or [] for t in calls]
    shared = [Counter(task.get("agent") for task in ts) for ts in tasks]
    return {
        "delegate_calls": len(calls), "delegate_failed": sum(t["state"] != "done" for t in calls),
        "subagents": sum(map(len, tasks)),
        "subagent_ends": dict(Counter(r.get("state") or "unknown" for r in results)),
        "limits": dict(Counter(r["limit"] for r in results if r.get("limit"))),
        "claims": sum((r.get("checked") or {}).get("claims", 0) for r in results),
        "claims_verified": sum((r.get("checked") or {}).get("verified", 0) for r in results),
        # Whether a call could warm the cache: enough tasks of one agent, so of one prompt.
        "warm_applies": any(max(c.values(), default=0) >= WARM_FROM for c in shared),
    }


# ---------------------------------------------------------------- one answer


def cached_share(usage):
    prompt = usage["input_tokens"] + usage["cache_read_tokens"] + usage["cache_write_tokens"]
    return usage["cache_read_tokens"] / prompt if prompt else 0.0


def ask(job, text):
    """Asks `text` in a new conversation of the job's configuration; the line for it."""
    config, group, question, repeat = job
    before = answers.branches()
    session = call("POST", "/api/assistant/sessions", {"options": CONFIGS[config]})["id"]
    try:
        call("POST", f"/api/assistant/sessions/{session}/messages", {"text": text, "screen": {"path": "/runs"}})
        view, how = answers.follow(session, lambda _: {"allow": False, "note": DECLINE}, MINUTES)
    except Exception as e:
        answers.stop(session)
        e.session = session
        raise
    row = row_of(job, view)
    row["not_counted"] = answers.not_counted(view, how, answers.branches() - before)
    return row


def row_of(job, view):
    config, group, question, repeat = job
    tools = [i for i in view["items"] if i["kind"] == "tool"]
    end = next((i for i in view["items"] if i["kind"] == "end"), {})
    usage = end.get("usage") or {}
    text = "\n".join(i["text"] for i in view["items"] if i["kind"] == "text")
    right, asked, verdicts = score(text, truth(group, question))
    return {
        "config": config, "group": group["name"], "question": question, "repeat": repeat,
        "session": view["id"], "facts_right": right, "facts": asked, "verdicts": verdicts,
        **delegations(tools), "declined": sum(t["state"] == "denied" for t in tools),
        "end": end.get("end"), "seconds": end.get("seconds"), "usage": end.get("usage"),
        "helpers": end.get("helpers"), "cached": cached_share(usage) if usage else None,
        "tools": [t["name"] for t in tools], "failed_tools": sum(t["state"] == "failed" for t in tools),
        "text": text,
    }


# ---------------------------------------------------------------- the table


def line_of(config, g):
    right, asked = sum(r["facts_right"] for r in g), sum(r["facts"] for r in g)
    mean, (low, high) = bootstrap_mean([cost(r) for r in g], groups=[f"{r['group']}/{r['question']}" for r in g])
    warm = [r["cached"] or 0 for r in g if r["warm_applies"]]
    return (f"| {config} | {share(right, asked)} | {sum(r['facts_right'] == r['facts'] for r in g)} of {len(g)} "
            f"| {sum(r['delegate_calls'] > 0 for r in g)} of {len(g)} | {sum(r['subagents'] for r in g)} "
            f"| {sum(r['claims_verified'] for r in g)} of {sum(r['claims'] for r in g)} "
            f"| ${mean:.3f} (${low:.3f} to ${high:.3f}) | {statistics.fmean(r['cached'] or 0 for r in g):.0%} "
            f"| {f'{statistics.fmean(warm):.0%} ({len(warm)})' if warm else '-'} "
            f"| {statistics.median(r['seconds'] or 0 for r in g):.0f} s |")


def by_disruption(rows):
    """Facts right on runs with and without a planted disruption, over every configuration."""
    runs = {r["branch"]: r["disrupted"] for g in groups() for r in g["runs"]}
    tally = {True: [0, 0], False: [0, 0]}
    for row in rows:
        for key, right in row["verdicts"].items():
            branch = next(b for b in runs if b.startswith(key.split(".")[0]))
            tally[runs[branch]][0] += right
            tally[runs[branch]][1] += 1
    return (f"Facts right on runs with a planted disruption: {share(*tally[True])}; "
            f"without one: {share(*tally[False])}.")


def report(rows, apart):
    lines = ["| Configuration | Facts right (95% range) | Answers all right | Used delegate | Subagents "
             "| Claims verified | Cost (95% range, by question) | Cached | Cached where warm applies (answers) "
             "| Median time |", "|---|---|---|---|---|---|---|---|---|---|"]
    lines += [line_of(c, g) for c in CONFIGS if (g := [r for r in rows if r["config"] == c])]
    reasons = Counter(r["not_counted"] for r in apart)
    lines += ["", by_disruption(rows),
              "The range of facts treats every fact as independent; facts of one answer are not, so it is "
              "too narrow. The cost range draws whole questions. `cold` differs from `full` only in answers "
              "where warm applies: a delegate call with 3 or more tasks of one agent.",
              f"Not counted, asked again: {', '.join(f'{n} ({why})' for why, n in reasons.items()) or 'none'}."]
    return "\n".join(lines) + "\n"


# ---------------------------------------------------------------- main


def usable(configs):
    """The configurations shaked accepts; for the others, the option it doesn't know."""
    out = []
    for config in configs:
        try:
            made = call("POST", "/api/assistant/sessions", {"options": CONFIGS[config]})
            call("DELETE", f"/api/assistant/sessions/{made['id']}")
            out.append(config)
        except RuntimeError as e:
            print(f"skipped {config}: shaked doesn't take the options {CONFIGS[config]} ({e}).")
    return out


def ask_all(a, ledger):
    done = ledger.done(lambda r: (r["config"], r["group"], r["question"], r["repeat"]))
    configs = usable(a.configs)
    # Configurations take turns, so a slow or busy hour falls on all of them.
    todo = [(c, g, q, n) for n in range(a.repeats) for g in groups() for q in QUESTIONS for c in configs
            if (c, g["name"], q, n) not in done]
    for job in todo:
        config, group, question, repeat = job
        if answers.over(ledger, a.max_usd):
            return
        ids = ", ".join(r["branch"] for r in group["runs"])
        try:
            row = ask(job, QUESTIONS[question].format(ids=ids, tool=group["tool"]))
        except Exception as e:  # The evaluation or shaked failed, not the answer: asked again.
            traceback.print_exc(limit=2)
            lost = answers.broke_off({"config": config, "group": group["name"], "question": question,
                                      "repeat": repeat}, e)
            if lost:
                ledger.write(lost)  # What it cost still counts against the limit.
            print(config, group["name"], question, repeat, f"not recorded: {type(e).__name__}: {e}", flush=True)
            continue
        counts = ledger.write(row)
        print(f"{'ok' if counts else 'NOT COUNTED':11} {config:11} {group['name']} {question:8} #{repeat} "
              f"{row['facts_right']}/{row['facts']} facts, {row['subagents']} subagents, ${cost(row):.3f}, "
              f"{row['cached'] or 0:.0%} cached, {row['seconds'] or 0:.0f}s {row['not_counted'] or ''}", flush=True)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--configs", nargs="+", default=list(CONFIGS), choices=list(CONFIGS))
    p.add_argument("--repeats", type=int, default=3)
    p.add_argument("--out", default="delegate")
    p.add_argument("--max-usd", type=float, default=8.0, help="start no answer once the answers cost this much")
    p.add_argument("--pick", action="store_true", help="only pick the runs and print their facts")
    p.add_argument("--report", action="store_true", help="only write the table")
    a = p.parse_args()
    ledger = Ledger(HERE / "results" / f"{a.out}.jsonl")
    if a.pick:
        print(json.dumps(groups(), indent=1))
        return
    if not a.report:
        answers.guard()
        ask_all(a, ledger)
    rows = ledger.rows()
    if not rows:
        raise SystemExit(f"no answers in {ledger.out} yet")
    text = report(rows, answers.read(ledger.apart))
    ledger.out.with_suffix(".md").write_text(text)
    print(text)


if __name__ == "__main__":
    main()
