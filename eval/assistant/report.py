"""Turns the raw rows of an evaluation into a table and two figures. Computes, never edits.

    uv run --with matplotlib python report.py main one_prompt     # both files -> main.md, main-*.png
"""

import json
import math
import pathlib
import statistics
import sys
from collections import defaultdict

HERE = pathlib.Path(__file__).parent / "results"
ORDER = ["full", "no_router", "router_each_step", "always_big", "no_cache", "no_notes",
         "truncated_notes", "one_prompt"]
NAMES = {
    "full": "Default", "no_router": "No router", "router_each_step": "Router at every step",
    "always_big": "Always Opus", "no_cache": "No prompt cache", "no_notes": "No notes",
    "truncated_notes": "Start and end only", "one_prompt": "Opus, one prompt",
}


def wilson(right, n, z=1.96):
    """The 95% range of a share."""
    if not n:
        return 0.0, 1.0
    share, z2 = right / n, z * z
    middle = (share + z2 / (2 * n)) / (1 + z2 / n)
    half = z * math.sqrt(share * (1 - share) / n + z2 / (4 * n * n)) / (1 + z2 / n)
    return max(0.0, middle - half), min(1.0, middle + half)


def prompt_tokens(u):
    return u["input_tokens"] + u["cache_read_tokens"] + u["cache_write_tokens"]


def summed(rows, key):
    return sum(r["usage"][key] for r in rows)


def figures(rows):
    """One configuration's figures."""
    n, right = len(rows), sum(r["step_right"] for r in rows)
    by_case = defaultdict(list)
    for r in rows:
        by_case[r["branch"]].append(r["step_right"])
    prompt = sum(prompt_tokens(r["usage"]) for r in rows)
    cost = summed(rows, "cost_usd")
    seconds = sorted(r["seconds"] for r in rows)
    return {
        "n": n, "right": right, "share": right / n, "range": wilson(right, n),
        "cases": len(by_case), "always": sum(all(v) for v in by_case.values()),
        "source": sum(r["source_right"] for r in rows) / n,
        "unanswered": sum(not r["answered"] for r in rows),
        "cost": cost / n, "uncached": summed(rows, "uncached_cost_usd") / n,
        "cost_per_right": cost / right if right else None,
        "median_s": statistics.median(seconds), "worst_s": seconds[-1],
        "calls": summed(rows, "calls") / n, "tokens": prompt / n,
        "cached": summed(rows, "cache_read_tokens") / prompt if prompt else 0.0,
    }


def table(all_figures):
    lines = [
        "| | Right step (95% range) | Right every time | Right source | Cost | Cost per right answer "
        "| Same calls, no cache | Cached | Median / slowest | Model calls | Prompt tokens |",
        "|---|---|---|---|---|---|---|---|---|---|---|",
    ]
    for config, f in all_figures.items():
        low, high = f["range"]
        per = f"${f['cost_per_right']:.3f}" if f["cost_per_right"] is not None else "none right"
        lines.append(
            f"| {NAMES[config]} | {f['right']} of {f['n']} ({low:.0%} to {high:.0%}) "
            f"| {f['always']} of {f['cases']} cases | {f['source']:.0%} | ${f['cost']:.3f} | {per} "
            f"| ${f['uncached']:.3f} | {f['cached']:.0%} | {f['median_s']:.0f} s / {f['worst_s']:.0f} s "
            f"| {f['calls']:.1f} | {f['tokens']:,.0f} |")
    return "\n".join(lines)


def by_fault(rows):
    """How often the default found each kind of fault."""
    groups = defaultdict(list)
    for r in (r for r in rows if r["config"] == "full"):
        groups[r["fault"]].append(r["step_right"])
    lines = ["| Planted fault | Right step (default) |", "|---|---|"]
    return "\n".join(lines + [f"| {f} | {sum(v)} of {len(v)} |" for f, v in sorted(groups.items())])


def draw(all_figures, name):
    import matplotlib

    matplotlib.use("Agg")
    import matplotlib.pyplot as plt

    plt.rcParams.update({"font.size": 13, "axes.spines.top": False, "axes.spines.right": False})
    # Marks differ by shape as well as shade, so the figure reads in grayscale.
    marks = "osD^vP*X"
    fig, ax = plt.subplots(figsize=(9, 5.5))
    for i, (config, f) in enumerate(all_figures.items()):
        low, high = f["range"]
        ax.errorbar(f["cost"], f["share"], yerr=[[max(0, f["share"] - low)], [max(0, high - f["share"])]],
                    fmt=marks[i % len(marks)], ms=11, capsize=4, color=str(0.1 + 0.08 * i),
                    label=NAMES[config])
    ax.set(xlabel="Mean list-price cost per question (US dollars)", ylim=(0, 1.03),
           ylabel="Answers that name the planted step")
    ax.set_xlim(left=0)
    ax.yaxis.set_major_formatter(matplotlib.ticker.PercentFormatter(1))
    ax.legend(frameon=False, fontsize=11, loc="center left", bbox_to_anchor=(1, 0.5))
    ax.set_title("Finding the step that made a run fail (bars: 95% range)", loc="left")
    fig.savefig(HERE / f"{name}-accuracy-cost.png", dpi=160, bbox_inches="tight")

    chosen = {c: f for c, f in all_figures.items() if c != "one_prompt"}
    fig, ax = plt.subplots(figsize=(9, 5))
    ys = range(len(chosen))
    ax.barh([y - 0.2 for y in ys], [f["uncached"] for f in chosen.values()], 0.38,
            color="0.8", edgecolor="0.2", hatch="//", label="Same calls at list price, no cache")
    ax.barh([y + 0.2 for y in ys], [f["cost"] for f in chosen.values()], 0.38, color="0.25",
            label="With the cache as used")
    for y, f in zip(ys, chosen.values()):
        ax.text(f["uncached"], y - 0.2, f"  {f['cached']:.0%} of prompt cached", va="center", fontsize=11)
    ax.set_yticks(list(ys), [NAMES[c] for c in chosen])
    ax.invert_yaxis()
    ax.margins(x=0.25)
    ax.set_xlabel("Mean cost per question (US dollars)")
    ax.legend(frameon=False, loc="lower right", fontsize=11)
    ax.set_title("What the prompt cache saves", loc="left")
    fig.savefig(HERE / f"{name}-cache.png", dpi=160, bbox_inches="tight")


def section(title, rows):
    groups = {c: [r for r in rows if r["config"] == c] for c in ORDER}
    all_figures = {c: figures(g) for c, g in groups.items() if g}
    return all_figures, f"## {title}\n\n{table(all_figures)}\n\n{by_fault(rows)}\n"


def main():
    name, *more = sys.argv[1:] or ["main"]
    files = [HERE / f"{n}.jsonl" for n in (name, *more)]
    rows = [json.loads(line) for f in files for line in f.read_text().splitlines()]
    total = sum(r["usage"]["cost_usd"] for r in rows)
    all_figures, text = section("All cases, labelled before the run", rows)
    parts = [f"# {name}: {len(rows)} answers, ${total:.2f} at list price\n", text]
    draw(all_figures, name)
    controls = HERE.parent / "controls.json"
    if controls.exists():
        passed = {b for b, c in json.loads(controls.read_text()).items() if c["controlled"]}
        strict = [r for r in rows if r["branch"] in passed]
        if strict:
            all_figures, text = section("Only cases whose fault passed the control (confirm.py)", strict)
            parts.append(text)
            draw(all_figures, f"{name}-controlled")
    (HERE / f"{name}.md").write_text("\n".join(parts))
    print("\n".join(parts))


if __name__ == "__main__":
    main()
