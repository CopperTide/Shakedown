# Evaluating the assistant

Does the [assistant](../../docs/assistant.md) find the step that made a run fail? What is each of its parts
worth? Every question goes through the running app, as a person would type it: "why did this fail?", with
nothing but the open run as its context.

## Run it

You need a local shaked with the `retail` world, an Anthropic key, and an OpenRouter key for the router.
Making the `claude-code-haiku` cases also needs a signed-in Claude Code, and the long cases need the
`plant-floor` world. The scripts use Python's standard library, unless the command says otherwise.

```bash
cd eval/assistant
python3 make_cases.py                                        # plants faults, keeps confirmed cases
CASES_TEAM=claude-code-haiku python3 make_cases.py stale-order-status variant-out-of-stock \
  order-read-timeout wrong-item-in-handoff
python3 confirm.py                                           # reruns each with and without its fault
python3 run.py --configs full no_router router_each_step always_big no_cache --out main
ANTHROPIC_API_KEY=... uv run --no-project --with anthropic python run.py --configs one_prompt --out one_prompt
uv run --no-project --with matplotlib python report.py main one_prompt
python3 docs_eval.py                                         # docs search, no model
```

`make_cases.py` adds its rows to `cases.json` and `attempts.json`, so start without those files for a new
set. The cases name runs in the database they were made in: on another machine, make new ones first. Mark any
case you look at while you change the assistant with `"development": true` in `cases.json`, and the main run
leaves it out. `run.py` never asks for a line it already has, so a stopped evaluation can go on. It spends
real money: look at `results/` for what each part cost.

## Files

| File | What it holds |
|---|---|
| `attempts.json` | Every run tried with a planted fault, and why it was kept or not. |
| `cases.json` | The kept ones: the planted step, the steps that count as right, and whether it is a development case. |
| `controls.json` | Each case's reruns with and without its fault. |
| `results/*.jsonl` | One raw line per answer: diagnosis, tokens, cost, time, tools. Every number and figure comes from these. |
| `results/*.md`, `*.png` | What `report.py` makes of them. |
| `docs_questions.json`, `results/docs.json` | The docs search questions with their expected files, and the results. |
| `make_long_cases.py`, `plant_team.json` | Long multi-agent runs in which one agent makes a false claim. |

## Cases

A fault is planted in a retail run: in the world (a stale answer, a timeout, an item wrongly shown as out of
stock, a write that is confirmed but never made), or in an agent's prompt. The run is kept if the fault took
effect, the run failed, and at least one of two reruns from that step without the fault passed. The planted
step is known from the record or from what was planted, never from a model.

**The assistant works blind.** It can't read the scenario, the setup calls, the event that names a fault, the
rows a package keeps for itself, or forks of runs (a fork says what it changed). A check of everything the
model was sent in two pilot chats, with one world fault and one agent fault, found none of those words. A
fault in a prompt can be seen, as it could be by a person.

**Right** means a step in the case's `right_steps`. For a fault of the world, that is only the call that met
it. For an agent's mistake, an API agent has two steps for one action: the model call that decides on it and
the call that carries it out. Either counts.

## What changed along the way

This matters for how far the numbers can be trusted.

1. **Two pilot cases were used for development** (`lost-write` on task 27 and `gives-up-early` on task 72).
   They led to the scoring rule above and to a new tool, `runs.state`: the assistant could read what a write
   reported, but not whether the row had changed. Both cases are left out of the main run. The main run still
   has other cases with the same two kinds of fault, so for those kinds it isn't a test on unseen faults.
2. **Some labels were wrong.** During the main run, three cases were missed by nearly every configuration. In
   two of them, the assistant's answer was right: the agents had recovered from the fault and failed for
   their own reasons, and a rerun without the fault had passed by luck. The rule for keeping cases had no
   control.
3. **So every case got a control,** made the same way for all of them: four reruns with the fault and four
   without it. A case is `controlled` if at least three with it fail and at least three without it pass. This
   rule was written after those misses were seen. It uses only the reruns, never an answer. **Results are
   reported both ways: for all cases with their labels as they were before the run, and for the controlled
   cases only.** Read the second with that in mind.

## Configurations

Each changes one thing about the default (`full`).

| Name | What is different |
|---|---|
| `no_router` | No routing model. Sonnet answers, and nothing is read before the first call. |
| `router_each_step` | The router picks the tier again before every later model call. |
| `always_big` | Opus 5.5 for every model call, without a router. |
| `no_cache` | No cache breakpoints. The provider may still cache on its own. |
| `no_notes`, `truncated_notes` | No `read_run` tool; or only the start and end of a long run. These matter only for runs over about 24 KB. |
| `one_prompt` | Baseline without an agent: Opus 5.5 gets the overview and all steps in one prompt, with what a blind conversation can't read filtered out. It can't look at what a system really held. It must always name a step; the assistant may say that it can't tell. |

## Limits

- It has few cases, from one world (customer service on one database), with short runs of about 20 to 40
  recorded events. Several cases share a task. Repeated answers on one case aren't independent, so the 95%
  ranges (Wilson) are narrower than they should be.
- Most cases are lost writes. Faults that a strong team recovers from can't become cases.
- Questions ran three at a time on one laptop, while other programs ran, and the one-prompt baseline ran
  during part of the main run. Times show roughly what to expect; they aren't a benchmark.
- Costs are list prices (`docs/prices.toml`), or what OpenRouter reports for the router. "Same calls, no
  cache" prices the same tokens without the cache, so it is calculated. `no_cache` was measured, but its
  answers differ, so it isn't an exact pair.
- The instructions and tools are the same in every conversation. Within about five minutes, one conversation
  can use what another wrote to the cache.
- Nobody else has checked the labels, and no person was timed on the same task. The docs search questions
  were written by the same author as the search, so those numbers are probably higher than for real users'
  questions.
