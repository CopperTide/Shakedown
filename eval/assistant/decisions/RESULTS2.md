# Decision models, second experiment: does a passed run help? (30 Nov 2026)

`PLAN2.md` says what was planned, what changed and when. Every comparison was committed before its
held-out calls. Everything asked through OpenRouter in both experiments and in the skill test cost $1.38 (limit $5):
the decision models, `gpt-oss-120b`, Sonnet in the cascade and the cache probe. The new runs cost
$16.38 on Anthropic.
All runs are short and the faults were planted by us.

## 1. No fault away from a write broke the team that checks

The default team (Sonnet, with a resolver told to "verify details with read tools before writing")
passed **all 50 runs** with a planted stale status, read timeout, item shown as out of stock, wrong
item in the handoff or missing request in the handoff. In one of them, the fault never took effect.
With a resolver told not to check, 48 of 50 passed, again with one fault that never took effect. The
2 failures were both stale order statuses. All three batches were planned in advance, and every
attempt is in `attempts_e4.json` and `attempts_e5.json`. The faults fire once, so the world answers
correctly when an agent asks again. We ran each fault and task once per team, so a small difference
between the teams could be chance.

**Test 1** (do the step questions find faults away from a write?) therefore has one held-out case:
**too few cases**. Neither C1 nor the rule found that case in their top 3.

## 2. Test 2: a passed run of the same task (E1) against none (C1)

Both ask Jev the same questions about each agent step. E1 also gives it a separate passed run by
the same team (not a fork). 14 held-out cases, 4 tasks, 3 seeds; recall@1 decides.

**No real gain was shown.** E1 − C1 = **−0.26 [−0.57, +0.05]** (0.40 against 0.67).

**Development said the opposite:** on 7 cases from 3 tasks, recall@1 was 0.10 for C1 and 0.71 for E1.
With so few cases, a large gain on development can disappear, or even reverse, on held-out. That's
why the comparison was written down first.

### Description only (the same 14 held-out cases)

| Method | recall@1 | recall@3 |
|---|---|---|
| C1 Jev (3 seeds) | 0.67 | 0.93 |
| **E1 Jev, with the passed run (3 seeds)** | 0.40 | **1.00** |
| E2 Jev, with one more question (3 seeds) | 0.38 | 0.88 |
| B1 Jev, with the passed run and design A's questions (3 seeds) | 0.36 | 0.55 |
| C1 / E1 Perplexity v1.2 (1 seed) | 0.64 / 0.79 | 0.93 / 1.00 |
| C1 / E1 d1.2-ultra (1 seed) | 0.71 / 0.64 | 0.86 / 1.00 |
| Rule: last write first (no model) | 0.71 | 0.86 |

- With a passed run, a right step was in the top 3 in all 14 cases for all three models. The
  difference in recall@3 was +0.07 [0.00, +0.23] (Jev), +0.07 [0.00, +0.23] (Perplexity) and +0.14
  [0.00, +0.27] (d1.2-ultra). recall@3 wasn't the planned measure. A clean check needs new cases
  and a plan of its own.
- The effect on recall@1 differed by model: worse for Jev, better for Perplexity (one seed) and
  slightly worse for d1.2-ultra (one seed).
- **What recall@3 can be used for:** an index that tells the assistant which few steps to read
  first. Whether that helps the assistant is still untested.
- The weak points are in `PLAN2.md`. I had seen C1's results on 13 of the 14 cases, C1 already did
  well on them, and they come from only 4 tasks.
