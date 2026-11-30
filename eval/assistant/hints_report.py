"""Do the step hints help the assistant? The analysis planned in decisions/PLAN4.md, written before
any result was seen. Reads results/hints_kimi.jsonl, the cases and the saved conversations of
the copy (for the steps the hints named). Asks no model.

    python3 hints_report.py > results/hints_kimi.md
"""

import json
import pathlib
import re
import statistics as st
import subprocess
import sys
from collections import defaultdict

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE / "decisions"))

import report as ranges  # noqa: E402  (decisions/report.py: the same bootstrap over tasks)

OFF, ON = "full", "step_checks"
BAR, FEWEST = 0.10, 12
HINT = re.compile(r"- step (\d+): [^\n]*?\(probability [0-9.]+\)")


def rows_of(name):
    path = HERE / "results" / name
    return [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []


def saved(sessions):
    """{session: its saved conversation}, from the copy's database."""
    ids = ",".join(f"'{s}'" for s in sessions if re.fullmatch(r"[0-9a-f-]+", s))
    sql = f"select json_build_object('id', id, 'doc', doc) from assistant_sessions where id in ({ids})"
    out = subprocess.run(["docker", "exec", "sd-eval-pg", "psql", "-U", "shakedown", "-d", "shakedown",
                          "-Atc", sql], capture_output=True, text=True, check=True).stdout
    lines = [json.loads(line) for line in out.splitlines() if line]
    return {r["id"]: json.loads(r["doc"]) for r in lines}


def texts(value):
    """Every text in a message, also in tool results."""
    if isinstance(value, dict):
        for key, v in value.items():
            if key in ("text", "content") and isinstance(v, str):
                yield v
            else:
                yield from texts(v)
    elif isinstance(value, list):
        for v in value:
            yield from texts(v)


def hinted(doc):
    """The steps the first block of hints named; None without one."""
    for text in texts(doc["messages"]):
        at = text.find("A decision model (Jev) guessed where to look first")
        if at >= 0:
            end = text.find("Checked:", at)
            return [int(n) for n in HINT.findall(text[at:end])]
    return None


def paired(cases, value):
    """Per case, value averaged over its answers in ON minus OFF, and its range over tasks."""
    diffs = [st.fmean(map(value, c[ON])) - st.fmean(map(value, c[OFF])) for c in cases]
    return ranges.by_task_range(diffs, [c["task"] for c in cases])


def share(cases, config, value):
    return st.fmean(st.fmean(map(value, c[config])) for c in cases)


def line(name, cases):
    def right(r):
        return float(r["step_right"])

    mean, low, high = paired(cases, right)
    return (f"| {name} | {len(cases)} | {share(cases, OFF, right):.2f} | {share(cases, ON, right):.2f} "
            f"| {mean:+.2f} [{low:+.2f}, {high:+.2f}] |")


def verdict(cases):
    mean, low, _ = paired(cases, lambda r: float(r["step_right"]))
    if len(cases) < FEWEST:
        return f"too few cases ({len(cases)}; {FEWEST} were needed)"
    return "a real gain" if mean >= BAR and low > 0 else "no real gain shown"


def main():
    answers = rows_of("hints_kimi.jsonl")
    facts = {c["branch"]: c for c in json.loads((HERE / "cases_hints.json").read_text())}
    by_case = defaultdict(lambda: defaultdict(list))
    for r in answers:
        by_case[r["branch"]][r["config"]].append(r)
    cases = [{"branch": b, "task": facts[b]["task"], "team": facts[b]["team"],
              "fault": facts[b]["fault"], OFF: c[OFF], ON: c[ON]}
             for b, c in by_case.items() if len(c[OFF]) == len(c[ON]) == 2]
    docs = saved([r["session"] for r in answers])
    print("# The assistant with and without the step hints (Kimi K3.1 Pro)\n")
    print("The plan is decisions/PLAN4.md. Each case counts once (its two answers averaged), and each "
          "range draws whole tasks (10,000 draws).\n")
    print(f"{len(answers)} counted answers; {len(cases)} of {len(facts)} cases have all four. "
          f"Not counted (cut off by the provider, asked again): {len(rows_of('hints_kimi_failed.jsonl'))}. "
          f"Answers with no diagnosis: {sum(not r['answered'] for r in answers)}.\n")
    print("| Cases | n | Off (`full`) | On (`step_checks`) | Difference [95% range] |")
    print("|---|---|---|---|---|")
    print(line("All (the planned test)", cases))
    print(f"\n**{verdict(cases)}** (a real gain needs at least {BAR:+.2f} and a range above 0).\n")
    print("Description only:\n\n| Cases | n | Off | On | Difference |\n|---|---|---|---|---|")
    for key in ("fault", "team"):
        for value in sorted({c[key] for c in cases}):
            print(line(f"{key}: {value}", [c for c in cases if c[key] == value]))
    shown = set(json.loads((HERE / "decisions/shown_plants3.json").read_text())["cases"])
    names = {b: "c" + ranges.sha(b.encode())[:8] for b in by_case}
    print(line("without planted words in the agents' thinking (PLAN3.md)",
               [c for c in cases if names[c["branch"]] not in shown]))
    print("\n| | Off | On |\n|---|---|---|")
    for name, value in (("Cost per answer, as reported ($)", lambda r: r["usage"]["cost_usd"]),
                        ("Tool calls per answer", lambda r: len(r["tools"])),
                        ("Answers that used `read_run`", lambda r: float("read_run" in r["tools"])),
                        ("Answers that looked for other runs", lambda r: float(
                            any(t in r["tools"] for t in ("runs_list", "runs_compare"))))):
        print(f"| {name} | {share(cases, OFF, value):.3f} | {share(cases, ON, value):.3f} |")
    hints = [(r, hinted(docs[r["session"]])) for r in answers if r["config"] == ON and r["session"] in docs]
    with_hints = [(r, h) for r, h in hints if h is not None]
    good = [(r, h) for r, h in with_hints if set(h) & set(facts[r["branch"]]["right_steps"])]
    print(f"\nAnswers with the hints on: {len(hints)}. With a block of hints: {len(with_hints)}. "
          f"Its (at most 3) steps held a right step: {len(good)}. Of these, the answer named "
          f"another step: {sum(not r['step_right'] for r, _ in good)}. Where they held none, the "
          f"answer was right: {sum(r['step_right'] for r, h in with_hints if (r, h) not in good)} "
          f"of {len(with_hints) - len(good)}.")
    off_with = [r for r in answers if r["config"] == OFF and hinted(docs.get(r["session"], {"messages": []}))]
    print(f"\nCheck: {len(off_with)} answers with the hints off had a block of hints (must be 0).")


if __name__ == "__main__":
    main()
