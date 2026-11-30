"""Does the router pick the right skill? (A3 in section 8 of the design.)

Each question in skill_labels.json is typed as a busy person types it, on the page it would be
asked on, into a new conversation. The real router decides. As soon as its plan shows, the
answer is stopped: only the plan's `skill` is scored, so a question costs the router's call and
whatever the first model call had begun. The labels, their rule and the split into development
and held-out questions were written before any question was asked.

The router also sees the project's own skills. A project that has any changes the task, so the
script refuses to start then, unless told otherwise.

One line per answer goes to results/<out>.jsonl; a line already there is not asked again, so a
stopped evaluation goes on. An answer without a router's decision (no model, a router that timed
out or failed, a dropped connection) says nothing about the choice: it goes to
results/<out>_failed.jsonl and is asked again next time.

    python3 skill_eval.py --development --repeats 1 --out skills_dev     # while changing the router
    python3 skill_eval.py --repeats 3 --out skills                       # the held-out questions
    python3 skill_eval.py --report --out skills                          # only the table
"""

import argparse
import json
import pathlib
import statistics
import time
from collections import Counter, defaultdict

from shakedown import call
from stats import share

HERE = pathlib.Path(__file__).parent
LABELS = HERE / "skill_labels.json"
SKILLS = ["diagnose-run", "improve-team", "build-experiment", "import-world", "connect-agent",
          "walk-through", "write-a-skill"]
NONE = "none"
# The fast tier for the call that starts before the stop, and no helpers reading a run first:
# neither changes what the router is asked or how it decides.
OPTIONS = {"tier": "fast", "notes": "off"}
# How long to wait for the plan, and then for the stopped answer to end.
PLAN_SECONDS = 60
END_SECONDS = 60


def run_page():
    """The page of the first main case's run: the run the other evaluations ask about."""
    cases = json.loads((HERE / "cases.json").read_text())
    case = next(c for c in cases if not c.get("development"))
    return f"/runs/{case['run']}/{case['branch']}"


def questions(development):
    split = "development" if development else "held_out"
    page = run_page()
    chosen = [q for q in json.loads(LABELS.read_text())["questions"] if q["split"] == split]
    return [{**q, "page": q["page"].replace("{run}", page), "skill": q["skill"] or NONE}
            for q in chosen]


def check_kit(allow_project):
    """Refuses a project with skills of its own, which the router would pick from too."""
    kit = call("GET", "/api/assistant/kit")
    built_in = {s["name"] for s in kit["skills"] if s["from"] == "built in"}
    if built_in != set(SKILLS):
        raise SystemExit(f"the built-in skills are {sorted(built_in)}, not the {len(SKILLS)} the labels "
                         "were written for: write labels for the new set first")
    own = [s["name"] for s in kit["skills"] if s["from"] != "built in"]
    if own and not allow_project:
        raise SystemExit(f"the project has skills of its own ({', '.join(own)}), which the router "
                         "would pick from too. Open a project without them, or pass "
                         "--allow-project-skills and count them as wrong.")


# ---------------------------------------------------------------- one question


def first(view, kind):
    return next((i for i in view["items"] if i["kind"] == kind), None)


def ask(question):
    """The conversation once its answer, stopped right after the plan, has ended; and the
    seconds from sending the question until the plan showed."""
    made = call("POST", "/api/assistant/sessions", {"options": OPTIONS})
    path = f"/api/assistant/sessions/{made['id']}"
    sent = time.monotonic()
    call("POST", f"{path}/messages", {"text": question["q"], "screen": {"path": question["page"]}})
    # An end without a plan: the answer failed before the router (no model, for one).
    try:
        view, seen_after = wait(path, lambda v: first(v, "plan") or first(v, "end"), PLAN_SECONDS)
    except TimeoutError:
        call("POST", f"{path}/stop", {})  # Never left to run, and spend, on its own.
        raise
    if not first(view, "end"):
        call("POST", f"{path}/stop", {})
        view, _ = wait(path, lambda v: not v["running"] and first(v, "end"), END_SECONDS)
    return view, seen_after - sent


def wait(path, done, seconds):
    until = time.monotonic() + seconds
    while True:
        view = call("GET", path)
        if done(view):
            return view, time.monotonic()
        if time.monotonic() > until:
            raise TimeoutError(f"{path}: nothing after {seconds} s")
        time.sleep(0.1)


def row_of(question, repeat, view, seen_after):
    plan, end = first(view, "plan") or {}, first(view, "end") or {}
    picked = plan.get("skill") or NONE
    return {
        "id": question["id"], "split": question["split"], "repeat": repeat, "q": question["q"],
        "page": question["page"], "label": question["skill"], "hard": question.get("hard", False),
        "picked": picked, "right": picked == question["skill"],
        "router": plan.get("router"), "router_seconds": plan.get("seconds"),
        "plan_after_seconds": round(seen_after, 3), "tier": plan.get("tier"),
        "read_first": plan.get("read_first"), "end": end.get("end"), "usage": end.get("usage"),
        "session": view["id"],
    }


def counted(row):
    """An answer counts when a router decided and the answer ended."""
    return row["router"] is not None and row["end"] is not None


# ---------------------------------------------------------------- the table


def saved(path):
    return [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []


def confusion(rows):
    """Rows: the label; columns: what was picked. A pick outside the seven is `other`."""
    names = [*SKILLS, NONE]
    cells = Counter((r["label"], r["picked"] if r["picked"] in names else "other") for r in rows)
    columns = names + (["other"] if any(c == "other" for _, c in cells) else [])
    lines = ["| Label \\ picked | " + " | ".join(columns) + " |", "|---" * (len(columns) + 1) + "|"]
    for label in names:
        lines.append(f"| {label} | " + " | ".join(str(cells[label, c] or "") for c in columns) + " |")
    return "\n".join(lines)


def per_label(rows):
    groups = defaultdict(list)
    for r in rows:
        groups[r["label"]].append(r["right"])
    lines = ["| Label | Right (95% range) |", "|---|---|"]
    for label in [*SKILLS, NONE]:
        if groups[label]:
            lines.append(f"| {label} | {share(sum(groups[label]), len(groups[label]))} |")
    return "\n".join(lines)


def quantile(values, q):
    values = sorted(values)
    return values[min(len(values) - 1, int(q * len(values)))] if values else None


def report(rows, failed):
    nones = [r for r in rows if r["label"] == NONE]
    wrong_loads = [r for r in nones if r["picked"] != NONE]
    missed = [r for r in rows if r["label"] != NONE and r["picked"] == NONE]
    other = [r for r in rows if r["label"] != NONE and r["picked"] not in (NONE, r["label"])]
    hard = [r for r in rows if r["hard"]]
    by_question = defaultdict(list)
    for r in rows:
        by_question[r["id"]].append(r["right"])
    seconds = [r["router_seconds"] for r in rows]
    cost = sum((r["usage"] or {}).get("cost_usd", 0) for r in rows + failed)
    lines = [
        f"# Skill routing: {len(rows)} answers to {len(by_question)} questions "
        f"({', '.join(sorted({r['split'] for r in rows}))})\n",
        f"- Right skill: **{share(sum(r['right'] for r in rows), len(rows))}**; on the hard "
        f"near-misses {share(sum(r['right'] for r in hard), len(hard))}.",
        f"- Right every time: {sum(all(v) for v in by_question.values())} of {len(by_question)} questions.",
        f"- **A skill loaded where none fits: {len(wrong_loads)} of {len(nones)}** "
        f"({', '.join(sorted(Counter(r['picked'] for r in wrong_loads))) or 'none'}).",
        f"- No skill where one fits: {len(missed)}; another skill than the label: {len(other)}.",
        f"- Router's time: median {statistics.median(seconds):.2f} s, p95 {quantile(seconds, 0.95):.2f} s, "
        f"slowest {max(seconds):.2f} s. From sending to the plan: median "
        f"{statistics.median(r['plan_after_seconds'] for r in rows):.2f} s.",
        f"- Not counted (no router's decision): {len(failed)}. All answers, counted or not, cost "
        f"${cost:.3f} at list price.",
        "", per_label(rows), "", confusion(rows), "",
    ]
    wrong = sorted({(r["id"], r["q"], r["label"], r["picked"]) for r in rows if not r["right"]})
    lines += ["| Question | Asked | Label | Picked |", "|---|---|---|---|"]
    lines += [f"| {i} | {q} | {label} | {picked} |" for i, q, label, picked in wrong]
    return "\n".join(lines) + "\n"


# ---------------------------------------------------------------- main


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--repeats", type=int, default=3)
    p.add_argument("--out", default="skills")
    p.add_argument("--development", action="store_true",
                   help="ask the development questions instead of the held-out ones")
    p.add_argument("--max-usd", type=float, default=1.0, help="stop once the answers cost this much")
    p.add_argument("--allow-project-skills", action="store_true",
                   help="ask also when the project has skills of its own (a pick of one is wrong)")
    p.add_argument("--report", action="store_true", help="only write the table")
    a = p.parse_args()
    out = HERE / "results" / f"{a.out}.jsonl"
    kept_apart = out.with_name(f"{a.out}_failed.jsonl")
    out.parent.mkdir(exist_ok=True)
    if not a.report:
        check_kit(a.allow_project_skills)
        ask_all(questions(a.development), a.repeats, out, kept_apart, a.max_usd)
    rows = saved(out)
    if not rows:
        raise SystemExit(f"no answers in {out} yet")
    text = report(rows, saved(kept_apart))
    out.with_suffix(".md").write_text(text)
    print(text)


def ask_all(chosen, repeats, out, kept_apart, max_usd):
    done = {(r["id"], r["repeat"]) for r in saved(out)}
    spent = sum((r["usage"] or {}).get("cost_usd", 0) for r in saved(out) + saved(kept_apart))
    for repeat in range(repeats):
        for question in chosen:
            if (question["id"], repeat) in done:
                continue
            if spent >= max_usd:
                print(f"stopped: ${spent:.3f} spent, the limit is ${max_usd:.2f}")
                return
            try:
                row = row_of(question, repeat, *ask(question))
            except Exception as e:  # A dropped connection or a hung answer: asked again next time.
                print(question["id"], repeat, f"not recorded: {type(e).__name__}: {e}", flush=True)
                continue
            spent += (row["usage"] or {}).get("cost_usd", 0)
            with (out if counted(row) else kept_apart).open("a") as f:
                f.write(json.dumps(row) + "\n")
            verdict = "NOT COUNTED" if not counted(row) else "right" if row["right"] else "WRONG"
            print(f"{verdict:11} {question['id']:6} #{repeat} picked {row['picked']:16} "
                  f"label {question['skill']:16} {row['router_seconds'] or 0:.2f}s ${spent:.3f}",
                  flush=True)


if __name__ == "__main__":
    main()
