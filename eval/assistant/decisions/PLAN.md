# Decision models as the index of failed runs: plan

Written on 30 Nov 2026, before any trace was built and before any model was asked. Nothing here
was changed after a result. If something must change, add a dated note at the end and say why.

## The question

A decision model reads a whole trace once and answers typed questions with probabilities. It
writes no text. Can it point to the step that made a run fail, fast and cheap enough to be the
index that the main model reads first?

## Hypotheses

1. **H1 (the main one).** One decision model with one design ranks a right step in its top 3 more
   often than the best rule without a model, on held-out cases.
2. **H2.** With a matched passed run of the same task and team (design B), the right step is found
   more often than without it (design A). This is description only: few cases have an
   independent match.
3. **H3.** Questions about each agent step (design C: supported? contradicts? conflicting answers?
   wrong handover?) find agent faults (gives-up-early, wrong item in a handoff) better than A.
   Description only.
4. **H4.** The cascade (design D) keeps the main model's recall@1 while the main model reads at
   most a quarter of the trace and costs less. Description only.
5. **H5.** The top step's probability is calibrated. With 7 to 15 cases, this is a rough look.
6. **H6.** A long state that is asked again is read from a cache (`cached_tokens` above 0). Asking
   64 questions in one call gives the same answers as 64 calls (the same side of 0.5 for at least
   90%), in less time and for less money.

## The data

- 22 retail cases (13 in `cases.json`, 9 in `cases_fresh.json`) from 7 tasks. Kinds of fault:
  lost write (12), gives-up-early (6), stale order status (2, Claude Code), read timeout (1),
  wrong item in a handoff (1, Claude Code). Runs have 18 to 38 recorded events.
- One long plant-floor case (a false claim, 156 events, in a run that passed) and six more long
  runs. They aren't scored. They serve the cache probe and show which model can read them.
- `split.json`: development is tasks 27, 72 and 102 (7 cases), held-out is tasks 88, 91, 93 and
  94 (15 cases). It was fixed before any result. It says why, and which cases the assistant was
  tuned on.

## The main comparison (chosen on development, written down before held-out)

After the development runs, and before any held-out call, write `main_comparison.json`:

```json
{"method": "A.A1:jev", "baseline": "rule: bm25", "metric": "recall@3", "real_gain": 0.20,
 "decided_on": "development", "written": "<date>", "why": "<one sentence>"}
```

- **Method:** the design, version and model with the highest development recall@3. Ties go to the
  lower cost per trace, then to the higher recall@1. Only A, C and D count here: B has too few
  matches to be the main comparison.
- **Baseline:** the rule without a model with the highest development recall@3 (the position rule
  included). If they tie, take the first in this order: last_write, bm25, last_before_check,
  error_words, position.
- **Metric:** recall@3 on held-out cases. Seeds are averaged per case; the difference is paired
  by case.
- **A real gain:** the difference is at least +0.20 and the lower end of its 95% range (drawing
  whole tasks) is above 0. With 4 held-out tasks, that means the method must be better on nearly
  every task. Anything less is reported as "no real gain shown", not as "no difference".
- `decide.py` refuses held-out cases until this file exists. Every held-out row keeps its hash.
  `report.py` tests only this comparison. Every other held-out number is description.

## Stages, commands and costs

Run from `eval/assistant/decisions`. Python's standard library only. Paid stages need
`OPENROUTER_API_KEY`. Every paid call writes to `results/ledger.jsonl`. No stage can take the
experiment past **$5.00** (`common.TOTAL_LIMIT_USD`), whatever its own `--max-usd`.

| # | Stage | Command | Calls | Highest cost |
|---|---|---|---|---|
| 0 | Tests | `python3 -m unittest test_decisions -v` | 0 | $0 |
| 1 | Traces, leak test | `python3 traces.py && python3 traces.py --verify` (app at :4510) | GETs | $0 |
| 2 | Rules | `python3 baselines.py` | 0 | $0 |
| 3 | Count first | each command below with `--dry-run` | 0 | $0 |
| 4 | Dev: A and C | `python3 decide.py --set development --designs A C --models jev clef pplx gemini ultra luna --seeds 0 1 2 --max-usd 0.80` | 378 | $0.80 |
| 5 | Dev: B | `python3 decide.py --set development --designs B --models jev clef pplx gemini ultra luna --seeds 0 1 2 --max-usd 0.45` | at most 126 | $0.45 |
| 6 | Dev: router | `python3 baselines.py --generative --set development --max-usd 0.15` | 21 | $0.15 |
| 7 | Dev: D | `python3 decide.py --set development --designs D --screen-model <best of 4> --tau 0.8 --k 5 --max-usd 0.40` | at most 21 | $0.40 |
| 8 | Report, then freeze | `python3 report.py`; write `main_comparison.json` | 0 | $0 |
| 9 | Held-out: main | `python3 decide.py --set held_out --designs <its design> --models <its model> --seeds 0 1 2 --max-usd 0.20` | 45 | $0.20 |
| 10 | Held-out: description | the same for A1 on the other models, seed 0 only, and B; then `baselines.py --generative --set held_out --max-usd 0.30` | about 120 | $0.60 |
| 11 | Held-out: D | as in 7, with `--set held_out --max-usd 0.90` | at most 45 | $0.90 |
| 12 | Cache probe | `python3 cache_probe.py --models jev pplx gemini --max-usd 0.60` (add luna, clef, ultra only if money is left) | 3 × (5 + 68) | $0.60 |
| | **All** | | about 900 | **$4.50 (cap $5.00)** |

The costs assume about 12,000 tokens a retail trace (2,000 characters at most a step, 18 to 38
steps) and the prices in `decide.py`. Run the dry run after stage 1 to get the counts from the real
traces. d1.2-ultra's price wasn't found: it is estimated at $0.30 per million, and its reported cost
counts. Stage 11 is the most uncertain: it costs the most when the screen is seldom sure.

## What fits which model

| Model | Longest input | Retail traces (about 5,000 to 20,000 tokens) | Long plant-floor traces (about 50,000 to 100,000 tokens, estimated) |
|---|---|---|---|
| Jev 1.14 | 262K | yes | yes |
| Clef | 65,537 | yes | probably not; `decide.py` skips what doesn't fit and says so |
| Perplexity v1.2 | 262K | yes | yes |
| Gemini Decision 1 | 262K | yes | yes |
| d1.2-ultra | 65K | yes | probably not |
| GPT-6 Luna Decisions | 1.05M | yes | yes |

The token counts are estimates (4 bytes a token) with a 15% margin. Each choice takes at most 255
options. No retail trace is that long, so the windows (200 steps, 50 overlap, then a final among the
5 best of each window) are tested only on a made-up 600-step trace.

## Risks to validity

- **Few tasks.** Held-out has 4 tasks and 15 cases; development has 3 and 7. A range that draws
  tasks has 256 or 27 distinct draws. Cases of one task are alike, so cases aren't independent.
- **Few kinds of fault.** Lost writes are 12 of 22, gives-up-early 6. A result on held-out is
  mostly about these two. The timeout and the wrong item are one case each.
- **Faults made by us.** The planted faults are clean and early. Real failures are messier and may
  have several causes. A planted fault in a prompt makes an agent act in a way that a real agent
  rarely does.
- **The models may know the tasks.** The retail tasks appear to come from a public benchmark
  (tau-bench's retail domain: the same tools and task numbers). A model may have seen them, and
  their expected end states.
- **Questions that fit our faults.** A2's hints ("report a change it never made", "stop before the
  work is done") describe our faults. C's questions follow the assistant's notes prompt, which was
  written with these faults in mind. A2 is used only if it wins on development, and then the risk
  is stated with the result.
- **Matched runs.** Most matches will be confirming reruns, which are forks made at the labelled
  step. Their first difference from the failed run sits at that step, so they give the answer away.
  Design B uses only independent passed runs, and there may be none for many cases.
- **Small-sample calibration.** Calibration error from 21 to 45 predictions, with most bins empty,
  says little. The bin counts are shown for that reason.
- **Labels.** The right steps come from the record and the planted step, not from a person. Three
  main cases were mislabelled before the controls; check `controlled` in `labels.json`.
- **The comparison with the assistant** uses its saved answers from two builds (main: before the
  final review; fresh: the final build). The decision models see a trace the assistant never saw
  (cut steps, no prompts). It isn't a matched comparison.
- **Seeds change only the order of options and questions.** Agreement over seeds measures how much
  position matters, not how much the model varies.
- **The alpha API may change**, and a model may be updated under the same name. The first dated
  model is pinned; a change stops the stage.

## Notes added later

**30 Nov, 3:45 a.m. ET, after stage 4 (development, A and C) and before any held-out model call:**

1. **Some held-out results were seen too early.** `report.py` printed the held-out table although
   `main_comparison.json` didn't exist. I saw the held-out recall@1/3/5 of three rules without a
   model: bm25 0.00/0.20/0.40, error_words 0.07/0.13/0.27, last_before_check 0.00/0.67/0.67. I
   also saw a wrong row for the assistant (see 2). I didn't see `last_write` or `position`. No
   model had been asked about a held-out case. The method and the baseline are still chosen by the
   rule above, from development only. `report.py` now hides held-out results until the file
   exists, and a test checks this.
2. **The assistant's row was wrong (0.00).** The code read a field, `run_right`, that the saved
   answers don't have, so it counted every answer as wrong. It now uses the step named for the
   same run. On the 15 development answers, it agrees with the saved verdicts 15 times out of 15.
3. **Clef has C answers for 6 of the 7 cases.** It takes at most 64 questions a call, and one case
   needed 65 (HTTP 422 for all three seeds). It wasn't asked again with smaller calls: its C
   result on the other cases was the weakest. Its row isn't comparable with the others.

**30 Nov, 3:50 a.m. ET, before any held-out model call:** stages 6 and 7 are done.

- `gpt-oss-120b` (G1), development: recall@1/3/5 0.29/0.38/0.71.
- The cascade (D1: Jev A2 as the screen, tau 0.8, k 5), development: 0.48/0.86/1.00, $0.0111 and
  8.9 s a trace. Its first try stopped after one call because the stage's limit also counted the
  $0.33 of stage 4. I then gave it `--max-usd 0.73`, its planned $0.40 more. The screen's design
  was A2, the best design-A result by recall@3 for the price (stage 7 named only the model).
- Stage 5 (B) didn't run: no case has an independent passed run. H2 stays open.
- `main_comparison.json` was written by the rule: `C.C1:jev` (development recall@3 1.00) against
  `last_write` (0.86). The best recall@1 on development was `C.C1:pplx` (0.71). By the plan that
  comparison is description only.

**30 Nov, 3:55 a.m. ET, stages 9 to 12 ran once.** What differed from the table above:

- Stage 10 also asked C1 of pplx, ultra, gemini and luna, and A2 of all six (seed 0). The plan
  named only A1. Clef wasn't asked C1 (see note 3). B didn't run.
- Stage 11 ran with seed 0 only, not 3 seeds, to save money.
- After the results I also split them by kind of fault. That split wasn't planned. See RESULTS.md.

**A correction about times (30 Nov, about 4:00 a.m. ET).** I typed the times in these notes and in
`main_comparison.json` and `skill_comparison.json` (3:45, 3:50, 3:55, 4:05) without checking the
clock, so some are wrong. The times of the local commits are the ones to trust: `387c5001` before
any held-out step call and `498cc77f` before any held-out skill question. The files themselves
stay as they were, because the rows keep the hash of the file they were run under.
