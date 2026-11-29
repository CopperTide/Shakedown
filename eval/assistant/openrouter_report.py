"""Prints E4 and E5: results/openrouter.jsonl by configuration (no model calls)."""

import json
import pathlib
import statistics as st

from report import wilson

ROWS = pathlib.Path(__file__).parent / "results" / "openrouter.jsonl"


def main():
    rows = [json.loads(line) for line in ROWS.read_text().splitlines()]
    print("| Configuration | Right run | Right step (95% range) | No diagnosis | Cost | Median time "
          "| Cached | Router's time |\n|---|---|---|---|---|---|---|---|")
    for config in ("full", "haiku_router", "no_screen", "named_run"):
        g = [r for r in rows if r["config"] == config]
        use, n = [r["usage"] for r in g], len(g)
        right = sum(r["step_right"] for r in g)
        low, high = wilson(right, n)
        prompt = sum(u["cache_read_tokens"] + u["cache_write_tokens"] + u["input_tokens"] for u in use)
        cached = sum(u["cache_read_tokens"] for u in use) / prompt
        router = st.median(r["router_seconds"] or 0 for r in g)
        print(f"| {config} | {sum(r['run_right'] for r in g)} of {n} | {right} of {n} ({low:.0%} to "
              f"{high:.0%}) | {sum(not r['answered'] for r in g)} | ${st.mean(u['cost_usd'] for u in use):.3f} "
              f"| {st.median(r['seconds'] for r in g):.0f} s | {cached:.0%} | {router:.2f} s |")


if __name__ == "__main__":
    main()
