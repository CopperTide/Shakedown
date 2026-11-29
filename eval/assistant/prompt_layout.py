"""E2: where changing screen data goes in the prompt, and the wait for the first word.

A conversation of six questions over about 17,000 tokens of fixed text, as the assistant has. The
person's screen changes with each question. It is put

- `end`: in the newest question, after everything that is cached (as the assistant does it),
- `start`: at the start of the system prompt, before everything else, or
- `uncached`: in the newest question, but with no cache breakpoints.

Haiku 5.5 through OpenRouter, on Anthropic's own host. Five conversations of each, taking turns, each with
a prefix of its own. The first question of each is left out of the times and the cached share: it can
read nothing. Writes results/prompt_layout.json. Costs about $0.10.

    OPENROUTER_API_KEY=... python3 prompt_layout.py
"""

import json
import pathlib
import statistics as st

from fanout_cache import MODEL, prefix, stream

HERE = pathlib.Path(__file__).parent
TURNS, TALKS = 6, 5
WAYS = ("end", "start", "uncached")


def screen(turn):
    return f"<screen>Run {turn * 7919 % 10000}, step {turn * 3}, 2 failed checks</screen>"


def marked(text, cache):
    block = {"type": "text", "text": text}
    return [{**block, "cache_control": {"type": "ephemeral"}}] if cache else [block]


def talk(way):
    """One conversation: what each of its calls used."""
    fixed, history, calls = prefix(), [], []
    for turn in range(TURNS):
        ask = f"Question {turn + 1}: name one thing this text covers, in five words."
        system = f"{screen(turn)}\n\n{fixed}" if way == "start" else fixed
        said = ask if way == "start" else f"{screen(turn)}\n\n{ask}"
        cache = way != "uncached"
        now = {"role": "user", "content": marked(said, cache)}
        messages = [{"role": "system", "content": marked(system, cache)}, *history, now]
        got = stream(messages)
        history += [{"role": "user", "content": marked(said, False)},
                    {"role": "assistant", "content": got.pop("text") or "ok"}]
        calls.append(got)
    return calls


def at(values, share):
    values = sorted(values)
    return values[min(len(values) - 1, int(share * len(values)))]


def main():
    talks = [{"way": way, "n": n, "calls": talk(way)} for n in range(TALKS) for way in WAYS]
    out = {"model": MODEL, "turns": TURNS, "talks": talks}
    (HERE / "results" / "prompt_layout.json").write_text(json.dumps(out, indent=1) + "\n")
    print("| Screen data | Prompt cached | Cost of a conversation | First word p50 / p95 |\n|---|---|---|---|")
    for way in WAYS:
        mine = [t["calls"] for t in talks if t["way"] == way]
        later = [c for calls in mine for c in calls[1:]]
        share = sum(c["cached"] for c in later) / sum(c["prompt"] for c in later)
        firsts = [c["first"] for c in later if c["first"]]
        cost = st.mean(sum(c["cost"] for c in calls) for calls in mine)
        print(f"| {way} | {share:.0%} | ${cost:.4f} | {at(firsts, .5):.2f} / {at(firsts, .95):.2f} s |")


if __name__ == "__main__":
    main()
