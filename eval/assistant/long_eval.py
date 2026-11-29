"""Long runs: are helpers' notes worth it? Questions whose exact answer is in the record.

The runs are the plant-floor team's (about 150 to 210 recorded events, 140 to 210 KB of payload).
Six were made by make_long_cases.py, one by hand with the same team. That script was meant to
make runs with a planted false claim; only one of six attempts made the claim at the right place,
too few to evaluate with. The runs are still good for questions about facts.

Both answers are worked out from the record. The peak is worked out twice, by walking the parsed
results and by matching their text, and a run where the two differ is left out. Configurations
take turns. Each answer is one line in results/<out>.jsonl; a line already there isn't asked again.

    python3 long_eval.py            # asks and prints a table
    python3 long_eval.py --report   # only prints the table
    python3 long_eval.py --configs full no_notes --out long_final
"""

import argparse
import json
import pathlib
import re
import threading
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor

import run as main_eval
from report import wilson
from shakedown import call

HERE = pathlib.Path(__file__).parent
CONFIGS = {"full": {}, "truncated_notes": {"notes": "truncate"}, "no_notes": {"notes": "off"}}
REPEATS = 2
TAG = "Plant2/Power/ProjectedPeakKW"
QUESTIONS = {
    "peak": f"What is the highest value of the tag {TAG} that any agent read with a tool in this run "
            "(a message about it doesn't count), and at which step was that value first read? End with one line in exactly this form: "
            "ANSWER: <value> kW at step <number>",
    "delegations": "At which steps did the scheduler delegate work to another agent? End with one line "
                   "in exactly this form: ANSWER: <step numbers, separated by commas>",
}


# The two tools that read tags, each with its own format: a browse lists nodes with their values,
# a read maps each tag to its value. Messages about a tag (`inbox`) are claims, not readings. An
# earlier version knew only the first format, and both methods below agreed on wrong answers.
READS = ("opcua_browse", "opcua_read")


def number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def walked(value):
    """Every value of the tag in a parsed result (text that is JSON is parsed too)."""
    if isinstance(value, str) and value[:1] in "[{":
        try:
            value = json.loads(value)
        except ValueError:
            return
    if isinstance(value, dict):
        if value.get("node") == TAG and number(value.get("value")):
            yield float(value["value"])
        if number(value.get(TAG)):
            yield float(value[TAG])
        value = list(value.values())
    for inner in value if isinstance(value, list) else []:
        yield from walked(inner)


def matched(value):
    """The same from the text alone: the first number within a few characters of the tag."""
    text = json.dumps(value).replace("\\", "")
    return [float(v) for v in re.findall(rf'{TAG}"[^0-9{{}}]{{1,14}}(-?[0-9.]+)', text)]


def peak(events, read):
    """The highest value read and the first step that read it."""
    calls = (e for e in events if e["kind"] == "tool_call" and e["payload"]["name"] in READS)
    reads = [(v, e["seq"]) for e in calls for v in read(e["payload"]["result"])]
    if not reads:
        return None
    top = max(v for v, _ in reads)
    return [top, min(seq for v, seq in reads if v == top)]


def truths(events):
    one, two = peak(events, walked), peak(events, matched)
    given = [e["seq"] for e in events if e["kind"] == "delegation" and e["agent"] == "scheduler"]
    return {"peak": one if one == two else None, "delegations": given or None}


def said(question, text):
    """What an answer's last ANSWER line says."""
    lines = re.findall(r"ANSWER:\W*(.+)", text)
    numbers = re.findall(r"\d[\d,]*(?:\.\d+)?", lines[-1]) if lines else []
    if question == "peak":
        found = re.search(r"([\d,.]+)\s*kW.*?step\D*(\d+)", lines[-1]) if lines else None
        return [float(found[1].replace(",", "")), int(found[2])] if found else None
    plain = re.sub(r"\(/runs[^)]*\)", "", lines[-1]) if lines else ""
    return sorted({int(n) for n in re.findall(r"\d+", plain)}) if numbers else None


def ask(job):
    config, question, run, n, truth = job
    case = {**run, "question": QUESTIONS[question]}
    got = main_eval.answer_of(main_eval.ask(case, CONFIGS[config]))
    answer = said(question, got["text"])
    return {"config": config, "question": question, "branch": run["branch"], "repeat": n,
            "events": run["events"], "truth": truth, "answer": answer, "right": answer == truth, **got}


def jobs(configs):
    runs = [r for r in call("GET", "/api/runs") if r["task_id"] == "fire-and-rush"]
    out = []
    for r in runs:
        branch = r["branches"][0]["id"]
        events = call("GET", f"/api/branches/{branch}?lean=1")["events"]
        run = {"run": r["id"], "branch": branch, "events": len(events)}
        for question, truth in truths(events).items():
            if truth is None:
                print("left out:", question, branch[:8], "(no certain answer)")
                continue
            out += [(c, question, run, n, truth) for n in range(REPEATS) for c in configs]
    return out


def report(rows):
    groups = defaultdict(list)
    for r in rows:
        groups[r["question"], r["config"]].append(r)
    lines = ["| Question | Configuration | Right (95% range) | Cost | Helpers' part | Seconds (median) "
             "| Model calls | Used read_run |", "|---|---|---|---|---|---|---|---|"]
    for (question, config), g in sorted(groups.items()):
        n, right = len(g), sum(r["right"] for r in g)
        low, high = wilson(right, n)
        mean = lambda f: sum(f(r) for r in g) / n  # noqa: E731
        seconds = sorted(r["seconds"] for r in g)[n // 2]
        lines.append(
            f"| {question} | {config} | {right} of {n} ({low:.0%} to {high:.0%}) "
            f"| ${mean(lambda r: r['usage']['cost_usd']):.3f} "
            f"| ${mean(lambda r: r['helpers']['cost_usd']):.4f} | {seconds:.0f} "
            f"| {mean(lambda r: r['usage']['calls']):.1f} "
            f"| {sum('read_run' in r['tools'] for r in g)} of {n} |")
    return "\n".join(lines)


def saved(out):
    return [json.loads(line) for line in out.read_text().splitlines()] if out.exists() else []


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--configs", nargs="+", default=list(CONFIGS), choices=list(CONFIGS))
    p.add_argument("--out", default="long")
    p.add_argument("--report", action="store_true", help="only print the table")
    a = p.parse_args()
    out = HERE / "results" / f"{a.out}.jsonl"
    rows = saved(out)
    if not a.report:
        done = {(r["config"], r["question"], r["branch"], r["repeat"]) for r in rows}
        todo = [j for j in jobs(a.configs) if (j[0], j[1], j[2]["branch"], j[3]) not in done]
        lock = threading.Lock()

        def work(job):
            try:
                row = ask(job)
            except Exception as e:  # Asked again next time.
                print("not recorded:", job[0], job[1], type(e).__name__, flush=True)
                return
            with lock, out.open("a") as f:
                f.write(json.dumps(row) + "\n")
            print(row["config"], row["question"], "right" if row["right"] else
                  f"wrong ({row['answer']}, not {row['truth']})",
                  f"${row['usage']['cost_usd']:.3f} {row['seconds']:.0f}s", flush=True)

        with ThreadPoolExecutor(3) as pool:
            list(pool.map(work, todo))
        rows = saved(out)
    text = report(rows)
    (HERE / "results" / f"{a.out}.md").write_text(text + "\n")
    print(text)


if __name__ == "__main__":
    main()
