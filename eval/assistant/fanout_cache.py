"""Does warming the prompt cache before parallel calls pay off?

Helpers that read parts of a long run share a long prefix and run at the same time. A cached
prefix can only be read once it has been written, so calls that start together may all miss it.
Here six calls share about 17,000 tokens and differ only at the end. They start all at once, or
one goes first and the other five start once its answer is complete. Every group gets a new
prefix, so nothing is cached before it. Haiku 5.5 through OpenRouter, on Anthropic's own host.

Writes results/fanout_cache.json. Costs a few cents.

    OPENROUTER_API_KEY=... python3 fanout_cache.py
"""

import json
import os
import pathlib
import statistics as st
import time
import urllib.request
import uuid
from concurrent.futures import ThreadPoolExecutor

HERE = pathlib.Path(__file__).parent
MODEL = "anthropic/claude-haiku-5.5"
CALLS, GROUPS = 6, 5
DOCS = ["docs/concepts.md", "docs/agents.md"]


def prefix():
    text = "\n\n".join((HERE.parents[1] / d).read_text() for d in DOCS)
    return f"Group {uuid.uuid4()}. The text to read:\n\n{text[:48_000]}"


def stream(messages):
    """One streamed call: its tokens, cost, and the wait for its first word and its end."""
    body = {
        "model": MODEL, "max_tokens": 60, "stream": True, "usage": {"include": True},
        "provider": {"order": ["anthropic"], "allow_fallbacks": False}, "messages": messages,
    }
    headers = {"Authorization": f"Bearer {os.environ['OPENROUTER_API_KEY']}",
               "Content-Type": "application/json"}
    request = urllib.request.Request("https://openrouter.ai/api/v1/chat/completions",
                                     json.dumps(body).encode(), headers)
    started, first, usage, text = time.monotonic(), None, {}, ""
    with urllib.request.urlopen(request, timeout=120) as reply:
        for line in reply:
            if not line.startswith(b"data: {"):
                continue
            event = json.loads(line[6:])
            choices = event.get("choices") or [{}]
            said = choices[0].get("delta", {}).get("content") or ""
            if first is None and said:
                first = time.monotonic() - started
            text += said
            usage = event.get("usage") or usage
    details = usage.get("prompt_tokens_details") or {}
    return {"first": first, "seconds": time.monotonic() - started, "cost": usage.get("cost"),
            "prompt": usage.get("prompt_tokens"), "cached": details.get("cached_tokens", 0),
            "text": text}


def one(shared, part):
    """One of the parallel calls: the shared prefix, then a question of its own."""
    marked = {"type": "text", "text": shared, "cache_control": {"type": "ephemeral"}}
    ask = f"Part {part}: in one short sentence, what is this text about?"
    got = stream([{"role": "system", "content": [marked]}, {"role": "user", "content": ask}])
    return {k: v for k, v in got.items() if k != "text"}


def together(shared):
    with ThreadPoolExecutor(CALLS) as pool:
        return list(pool.map(lambda n: one(shared, n), range(CALLS)))


def warmed(shared):
    first = one(shared, 0)
    with ThreadPoolExecutor(CALLS - 1) as pool:
        return [first, *pool.map(lambda n: one(shared, n), range(1, CALLS))]


def main():
    out = {"model": MODEL, "calls": CALLS, "groups": []}
    for n in range(GROUPS):
        for name, way in (("together", together), ("warmed", warmed)):
            started = time.monotonic()
            calls = way(prefix())
            out["groups"].append({"way": name, "n": n, "wall": time.monotonic() - started,
                                  "calls": calls})
    (HERE / "results" / "fanout_cache.json").write_text(json.dumps(out, indent=1) + "\n")
    for name in ("together", "warmed"):
        groups = [g for g in out["groups"] if g["way"] == name]
        calls = [c for g in groups for c in g["calls"]]
        share = sum(c["cached"] for c in calls) / sum(c["prompt"] for c in calls)
        firsts = sorted(c["first"] for c in calls if c["first"])
        print(f"{name}: {share:.0%} of the prompt cached, ${st.mean(sum(c['cost'] for c in g['calls']) for g in groups):.4f} "
              f"a group, whole group {st.median(g['wall'] for g in groups):.1f} s (median), first word "
              f"p50 {firsts[len(firsts) // 2]:.2f} s, p95 {firsts[int(0.95 * len(firsts))]:.2f} s")


if __name__ == "__main__":
    main()
