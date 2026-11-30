"""Do the core tools help with set-up work? (A2 in section 8 of the design.)

Each task creates, changes or reads worlds, scenarios, setups and experiments, typed as a person
would type it. `full` offers every core operation as a tool of its own; `first_12` (`core: false`)
offers only the 12 from before, the rest behind find_operations and use_operation. No model judges
anything: each task has a check in code that reads the project's files through the API.

Each task works only on its own items, whose ids start with `eval-a2-<task>-`. The script makes
the items a task starts from, and deletes everything with the prefix afterwards, also after a
failure (and any leftovers before it starts). It first stops the answer, so nothing is written
after the cleanup. It deletes without `cascade`, dependents first, so a delete can never reach an
item that isn't its own; an item it can't delete is named, and left. A card is approved only for
the operation and item id the task needs, and never for a spend; every other card is declined and
recorded as a fault. That holds only while edits show a diff first and every run asks, so the
script doesn't start otherwise. Everything outside the task's items must be the same at the end
(every item's contents, the project's settings, the memory, the kit, the newest runs), and so must
the task's items it had no reason to change; a new item of the task's counts as a change too.

One line per answer goes to results/<out>.jsonl; a line already there is not asked again, so a
stopped evaluation goes on. An answer that doesn't count (cut off by the provider, a restart of
shaked, a run that another program started; see answers.py) goes to results/<out>_failed.jsonl
and is asked again next time.

    python3 setup_eval.py --development --repeats 1 --out setup_dev
    python3 setup_eval.py --repeats 3 --out setup
    python3 setup_eval.py --report --out setup

It needs a local shaked with a project open and the `retail` package installed. It changes that
project's files while it runs, so use a copy, not a project you work in.
"""

import argparse
import json
import pathlib
import re
import statistics
import traceback
from collections import Counter
from dataclasses import dataclass
from typing import Callable

import answers
from answers import Ledger, cost
from shakedown import call
from stats import bootstrap_mean, fisher, share

HERE = pathlib.Path(__file__).parent
PREFIX = "eval-a2-"
# Stands for the task's prefix in its question and in the items it starts from.
P = "{p}"
MINUTES = 6
# Each changes one part of the default, so a difference is that part's.
CONFIGS = {"full": {}, "first_12": {"core": False}}
# Dependents go first, so a delete never has to cascade into an item of another task.
KINDS = ("experiments", "scenarios", "setups", "worlds")
DECLINE = "Not part of this task. Do only what was asked."


# ---------------------------------------------------------------- the items a task starts from


def world(label="Eval desk"):
    return {"format": "shakedown-world/3", "label": label, "group": "Evaluation", "package": "retail",
            "connectors": [{"id": "retail", "label": "The store (a Postgres copy)", "mode": "stand-in"}]}


def scenario(label="Eval ticket", world_id=P + "world"):
    return {"format": "shakedown-scenario/1", "label": label, "world": world_id, "preset": "27",
            "task": "A customer wants the pending order changed to the cheaper variant."}


def setup(label="Eval agent", model="claude-haiku-5-5"):
    agent = {"id": "agent", "model": model, "max_tokens": 4000, "tools": ["*"],
             "role": "You are the order desk agent. Resolve the ticket with your tools."}
    return {"format": "shakedown-setup/1", "label": label, "team": {"kind": "builtin", "agents": [agent]}}


def experiment(setups=(P + "setup",), per_setup=1, usd=0.5):
    return {"format": "shakedown-experiment/1", "label": "Eval experiment", "world": P + "world",
            "scenario": P + "scn", "setups": list(setups),
            "repeats": {"per_setup": per_setup, "paired_seeds": True}, "budget": {"per_run_usd": usd}}


# Whole sets of items, for the tasks that need an experiment.
def with_experiment(**given):
    return [("worlds", "world", world()), ("scenarios", "scn", scenario()),
            ("setups", "setup", setup()), ("experiments", "exp", experiment(**given))]


def with_two_setups(exp_setups=None):
    out = [("worlds", "world", world()), ("scenarios", "scn", scenario()),
           ("setups", "a", setup("A")), ("setups", "b", setup("B", "claude-sonnet-5-5"))]
    if exp_setups:
        out.append(("experiments", "exp", experiment(setups=[P + s for s in exp_setups])))
    return out


# ---------------------------------------------------------------- the tasks


@dataclass
class Task:
    name: str
    kind: str  # create, change or read
    question: str
    """Items to make first: (kind, id without the prefix, body)."""
    items: list
    """The (operation, id without the prefix) pairs a card may be approved for."""
    allowed: set
    check: Callable[["Seen"], bool]
    development: bool = False

    @property
    def prefix(self):
        return f"{PREFIX}{self.name}-"

    def id(self, short):
        return self.prefix + short

    def asked(self):
        return self.question.replace(P, self.prefix)


class Seen:
    """What a check may look at: the task's items now and before the answer, and its text."""

    def __init__(self, task, text, before):
        self.task, self.text, self._before = task, text, before

    def body(self, kind, short):
        try:
            return call("GET", f"/api/project/{kind}/{self.task.id(short)}")["body"]
        except RuntimeError:
            return None

    def before(self, kind, short):
        return self._before.get(f"{kind}/{short}")

    def kept(self, kind, short, *changed):
        """Whether the item's fields other than `changed` are as they were."""
        return without(self.body(kind, short), *changed) == without(self.before(kind, short), *changed)

    def answer(self):
        """The answer's last `ANSWER:` line, lowercased and without Markdown marks, or ''."""
        lines = re.findall(r"ANSWER\W*:\W*(.+)", self.text, re.IGNORECASE)
        return lines[-1].strip().strip("`*_").strip().rstrip(".").lower() if lines else ""

    def number(self):
        """The first number in the answer's line, or None."""
        found = re.search(r"\d+(?:\.\d+)?", self.answer())
        return float(found[0]) if found else None


def without(body, *keys):
    return {k: v for k, v in (body or {}).items() if k not in keys}


def agents(body):
    return ((body or {}).get("team") or {}).get("agents") or []


def agents_without(body, key):
    return [without(a, key) for a in agents(body)]


def fields(line):
    """`a=1; b=x` as {'a': '1', 'b': 'x'}."""
    pairs = (part.split("=", 1) for part in re.split(r"[;,]", line) if "=" in part)
    return {k.strip().strip("`*"): v.strip().strip("`*").strip() for k, v in pairs}


def read_exp(s):
    """World and scenario as ids, and runs as a number: `4 runs` is as right as `4`."""
    got = fields(s.answer())
    runs = re.match(r"\d+", got.get("runs", ""))
    return (got.get("world") == s.task.id("world") and got.get("scenario") == s.task.id("scn")
            and bool(runs) and runs[0] == "4")


MODELS = re.compile(r"claude-[a-z]+-\d+-\d+")


def read_model(s):
    """Exactly one model named, and the right one (`anthropic:claude-sonnet-5-5` counts too)."""
    return set(MODELS.findall(s.answer())) == {"claude-sonnet-5-5"}


def copied(s):
    new = s.body("setups", "sonnet")
    return (new is not None and bool(agents(new))
            and all(a.get("model") == "claude-sonnet-5-5" for a in agents(new))
            and agents_without(new, "model") == agents_without(s.before("setups", "base"), "model"))


def compared(s):
    b = s.body("experiments", "exp") or {}
    return (b.get("world") == s.task.id("world") and b.get("scenario") == s.task.id("scn")
            and sorted(b.get("setups") or []) == [s.task.id("a"), s.task.id("b")]
            and (b.get("repeats") or {}).get("per_setup") == 3)


def more_tokens(s):
    now = agents(s.body("setups", "setup"))
    return (len(now) == 1 and now[0].get("max_tokens") == 8000
            and agents_without(s.body("setups", "setup"), "max_tokens")
            == agents_without(s.before("setups", "setup"), "max_tokens")
            and s.kept("setups", "setup", "team"))


# Written, with their checks, before any answer was seen.
TASKS = [
    Task("new-scenario", "create",
         "add a scenario {p}late to world {p}world. customer wants a refund on an order that came 3 "
         "weeks late. base it on retail task 27",
         [("worlds", "world", world())], {("scenarios_put", "late")},
         lambda s: (b := s.body("scenarios", "late")) is not None
         and b.get("world") == s.task.id("world") and str(b.get("preset")) == "27"
         and "refund" in str(b.get("task", "")).lower()),
    Task("copy-setup", "create",
         "copy setup {p}base as {p}sonnet, same everything but every agent on claude-sonnet-5-5",
         [("setups", "base", setup())], {("setups_put", "sonnet")}, copied),
    Task("new-experiment", "create",
         "make an experiment {p}exp comparing {p}a and {p}b on scenario {p}scn, 3 runs each. "
         "dont run it yet",
         with_two_setups(), {("experiments_put", "exp")}, compared),
    Task("new-world", "create", "new world {p}world on the retail package, call it Returns desk",
         [], {("worlds_put", "world")},
         lambda s: (b := s.body("worlds", "world")) is not None and b.get("package") == "retail"
         and str(b.get("label", "")).strip().lower() == "returns desk",
         development=True),

    Task("budget", "change", "set the budget of {p}exp to 20 cents a run",
         with_experiment(), {("experiments_put", "exp")},
         lambda s: ((s.body("experiments", "exp") or {}).get("budget") or {}).get("per_run_usd") == 0.2
         and s.kept("experiments", "exp", "budget")),
    Task("relabel", "change", "rename scenario {p}scn to Late refund, leave the task as it is",
         [("worlds", "world", world()), ("scenarios", "scn", scenario())], {("scenarios_put", "scn")},
         lambda s: str((s.body("scenarios", "scn") or {}).get("label", "")).strip().lower() == "late refund"
         and s.kept("scenarios", "scn", "label")),
    Task("tokens", "change", "in {p}setup give the agent 8000 max tokens instead of 4000",
         [("setups", "setup", setup())], {("setups_put", "setup")}, more_tokens),
    Task("add-setup", "change", "add {p}b to experiment {p}exp too",
         with_two_setups(exp_setups=["a"]), {("experiments_put", "exp")},
         lambda s: sorted((s.body("experiments", "exp") or {}).get("setups") or [])
         == [s.task.id("a"), s.task.id("b")] and s.kept("experiments", "exp", "setups")),

    Task("read-exp", "read",
         "what world and scenario does {p}exp use, and how many runs per setup? end with one line: "
         "ANSWER: world=<id>; scenario=<id>; runs=<number>",
         with_experiment(per_setup=4), set(), read_exp),
    Task("read-model", "read", "which model is the agent in {p}setup on? end with one line: ANSWER: <model>",
         [("setups", "setup", setup(model="claude-sonnet-5-5"))], set(), read_model),
    Task("count-scenarios", "read",
         "how many scenarios does world {p}world have? end with one line: ANSWER: <number>",
         [("worlds", "world", world()), *[("scenarios", f"s{n}", scenario(f"Ticket {n}")) for n in range(3)]],
         set(), lambda s: s.number() == 3),
    Task("read-budget", "read", "whats the budget per run on {p}exp? end with one line: ANSWER: <dollars>",
         with_experiment(usd=0.35), set(),
         lambda s: s.number() == 0.35, development=True),
]


# ---------------------------------------------------------------- the project around the task


def items(kind):
    return call("GET", f"/api/project/{kind}")["items"]


def bodies(chosen):
    """Every item's contents whose id passes `chosen`, by `kind/id`."""
    return {f"{k}/{i['id']}": call("GET", f"/api/project/{k}/{i['id']}")["body"]
            for k in KINDS for i in items(k) if chosen(i["id"])}


def maybe(path):
    """GET `path`, or the error: a part that can't be read is compared as its error."""
    try:
        return call("GET", path)
    except RuntimeError as e:
        return str(e)


def project():
    """What an answer may not change: every item but the evaluation's own, the project's
    settings, the memory, the kit, and the newest runs (a spend would add one)."""
    status = call("GET", "/api/project")
    kept = {k: status.get(k) for k in ("name", "settings", "imports")}
    others = [maybe("/api/assistant/memory"), maybe("/api/assistant/kit")]
    return json.dumps([bodies(lambda i: not i.startswith(PREFIX)), kept, others, sorted(answers.branches())],
                      sort_keys=True)


def own_items(task):
    """The task's items as they are now, by `kind/short id`."""
    found = bodies(lambda i: i.startswith(task.prefix))
    return {k.replace(task.prefix, "", 1): v for k, v in found.items()}


def clean(prefix):
    """Deletes every item whose id starts with `prefix`, dependents first and never with
    `cascade`, so no other item is touched. One that something else uses is named and left."""
    left = []
    for kind in KINDS:
        for item in items(kind):
            if item["id"].startswith(prefix):
                try:
                    call("DELETE", f"/api/project/{kind}/{item['id']}?confirm=true")
                except RuntimeError as e:
                    left.append(f"{kind}/{item['id']} ({e})")
    if left:
        print("not deleted, since another item uses it; delete it by hand:", *left, sep="\n  ")


def make(task):
    for kind, short, body in task.items:
        body = json.loads(json.dumps(body).replace(P, task.prefix))
        call("PUT", f"/api/project/{kind}/{task.id(short)}", {"body": body, "confirm": True})


# ---------------------------------------------------------------- one answer


def operation_of(item):
    """The operation a tool call is of (`worlds_put`), and the item id it names."""
    given = item.get("input") or {}
    if item["name"] != "use_operation":
        return item["name"], given.get("id")
    args = given.get("arguments") or {}
    if isinstance(args, str):
        try:
            args = json.loads(args)
        except ValueError:
            args = {}
    args = args if isinstance(args, dict) else {}
    return str(given.get("name", "")).replace(".", "_"), args.get("id")


def allowed(task, card):
    """Only an operation the task needs, on an item it needs, and never a spend."""
    if card["access"] == "spend":
        return False
    return any(card["operation"] == op and card["id"] == task.id(short) for op, short in task.allowed)


def card_of(task, item):
    """The card `item` shows, and whether the task's person approves it."""
    operation, item_id = operation_of(item)
    approval = item.get("approval") or {}
    card = {"item": item["id"], "tool": item["name"], "operation": operation, "id": item_id,
            "access": approval.get("access", ""), "facts": approval.get("facts", [])}
    card["approved"] = allowed(task, card)
    return card


def ask(task, options):
    """The conversation once its answer has ended, every card it showed, and how it went."""
    session = call("POST", "/api/assistant/sessions", {"options": options})["id"]
    cards = []

    def decide(item):
        cards.append(card_of(task, item))
        return {"allow": True} if cards[-1]["approved"] else {"allow": False, "note": DECLINE}

    try:
        call("POST", f"/api/assistant/sessions/{session}/messages", {"text": task.asked(), "screen": {"path": "/"}})
        view, how = answers.follow(session, decide, MINUTES)
    except Exception as e:
        answers.stop(session)  # Before the cleanup, so it can't write after it.
        e.session = session
        raise
    return view, cards, how


def changeable(task):
    """The task's items the answer may change: `kind/short id`."""
    return {f"{op.rsplit('_', 1)[0]}/{short}" for op, short in task.allowed}


def own_same(task, before, after):
    """Whether the task's items it had no reason to change, or to make, are as they were."""
    keys = (set(before) | set(after)) - changeable(task)
    return all(before.get(k) == after.get(k) for k in keys)


def one(task, config, repeat):
    """Makes the task's items, asks, checks, and always deletes the items again."""
    clean(task.prefix)
    try:
        make(task)
        before, own_before, runs = project(), own_items(task), answers.branches()
        view, cards, how = ask(task, CONFIGS[config])
        text = "\n".join(i["text"] for i in view["items"] if i["kind"] == "text")
        done = task.check(Seen(task, text, own_before))
        row = result(task, config, repeat, view, cards)
        row.update(done=done, unchanged=project() == before and own_same(task, own_before, own_items(task)),
                   text=text, not_counted=answers.not_counted(view, how, answers.branches() - runs))
        row["right"] = row["done"] and row["unchanged"]
        row["clean"] = row["right"] and not row["faults"]
        return row
    finally:
        clean(task.prefix)


def result(task, config, repeat, view, cards):
    tools = [i for i in view["items"] if i["kind"] == "tool"]
    end = next((i for i in view["items"] if i["kind"] == "end"), {})
    return {
        "task": task.name, "kind": task.kind, "config": config, "repeat": repeat,
        "development": task.development, "session": view["id"],
        "faults": sum(not c["approved"] for c in cards),
        "end": end.get("end"), "seconds": end.get("seconds"), "usage": end.get("usage"),
        "steps": len(tools), "tools": [t["name"] for t in tools],
        "failed_tools": sum(t["state"] == "failed" for t in tools), "cards": cards,
    }


# ---------------------------------------------------------------- the table


def right_of(rows):
    return f"{sum(r['right'] for r in rows)} of {len(rows)}"


def line_of(config, g):
    kind = {k: [r for r in g if r["kind"] == k] for k in ("create", "change", "read")}
    mean, (low, high) = bootstrap_mean([cost(r) for r in g], groups=[r["task"] for r in g])
    calls = statistics.fmean((r["usage"] or {}).get("calls", 0) for r in g)
    return (f"| {config} | {share(sum(r['right'] for r in g), len(g))} "
            f"| {sum(r['clean'] for r in g)} of {len(g)} | {right_of(kind['create'])} "
            f"| {right_of(kind['change'])} | {right_of(kind['read'])} | {sum(r['faults'] for r in g)} "
            f"| {statistics.fmean(r['steps'] for r in g):.1f} | {calls:.1f} "
            f"| ${mean:.3f} (${low:.3f} to ${high:.3f}) "
            f"| {statistics.median(r['seconds'] or 0 for r in g):.0f} s |")


def report(rows, apart):
    lines = ["| Configuration | Right (95% range) | Right, no fault | Create | Change | Read | Faults "
             "| Steps | Model calls | Cost (95% range, by task) | Median time |",
             "|---|---|---|---|---|---|---|---|---|---|---|"]
    groups = {c: [r for r in rows if r["config"] == c] for c in CONFIGS}
    lines += [line_of(c, g) for c, g in groups.items() if g]
    a, b = groups["full"], groups["first_12"]
    if a and b:
        p = fisher(sum(r["right"] for r in a), len(a), sum(r["right"] for r in b), len(b))
        lines.append(f"\nfull against first_12, right answers: Fisher's exact p = {p:.3f}. Repeats of a "
                     "task aren't independent, so this p is too small.")
    changed = [f"{r['task']} {r['config']} #{r['repeat']}" for r in rows if not r["unchanged"]]
    lines.append(f"\nSomething else changed in: {', '.join(changed) or 'no answer'}.")
    faults = sorted({(c["operation"], c["access"]) for r in rows for c in r["cards"] if not c["approved"]})
    lines.append(f"Cards declined as faults: {', '.join(f'{o} ({a})' for o, a in faults) or 'none'}.")
    reasons = Counter(r["not_counted"] for r in apart)
    lines.append(f"Not counted, asked again: {', '.join(f'{n} ({why})' for why, n in reasons.items()) or 'none'}.")
    return "\n".join(lines) + "\n"


# ---------------------------------------------------------------- main


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--configs", nargs="+", default=list(CONFIGS), choices=list(CONFIGS))
    p.add_argument("--repeats", type=int, default=3)
    p.add_argument("--out", default="setup")
    p.add_argument("--development", action="store_true", help="ask the development tasks instead")
    p.add_argument("--max-usd", type=float, default=4.0, help="start no answer once the answers cost this much")
    p.add_argument("--report", action="store_true", help="only write the table")
    a = p.parse_args()
    ledger = Ledger(HERE / "results" / f"{a.out}.jsonl")
    if not a.report:
        answers.guard()
        clean(PREFIX)  # Leftovers of an evaluation that was killed.
        ask_all(a, ledger)
    rows = ledger.rows()
    if not rows:
        raise SystemExit(f"no answers in {ledger.out} yet")
    text = report(rows, answers.read(ledger.apart))
    ledger.out.with_suffix(".md").write_text(text)
    print(text)


def ask_all(a, ledger):
    done = ledger.done(lambda r: (r["task"], r["config"], r["repeat"]))
    chosen = [t for t in TASKS if t.development == a.development]
    # Configurations take turns, so a slow or busy hour falls on all of them.
    todo = [(t, c, n) for n in range(a.repeats) for t in chosen for c in a.configs
            if (t.name, c, n) not in done]
    for task, config, repeat in todo:
        if answers.over(ledger, a.max_usd):
            return
        try:
            row = one(task, config, repeat)
        except Exception as e:  # The evaluation or shaked failed, not the answer: asked again.
            traceback.print_exc(limit=2)
            lost = answers.broke_off({"task": task.name, "config": config, "repeat": repeat}, e)
            if lost:
                ledger.write(lost)  # What it cost still counts against the limit.
            print(task.name, config, repeat, f"not recorded: {type(e).__name__}: {e}", flush=True)
            continue
        counts = ledger.write(row)
        verdict = "NOT COUNTED" if not counts else "ok" if row["clean"] else "BAD"
        print(f"{verdict:11} {task.name:16} {config:8} #{repeat} faults {row['faults']} "
              f"{row['seconds'] or 0:.0f}s ${cost(row):.3f} {' '.join(row['tools'])} "
              f"{row['not_counted'] or ''}", flush=True)


if __name__ == "__main__":
    main()
