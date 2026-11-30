# Decision models, third experiment: does a passed run put the right step in the top 3? (30 Nov 2026)

Experiment 2 gave us this hypothesis. `PLAN3.md` fixed the test before any of its failed runs
existed. It also says what went wrong on the way: a storage limit, a look at planted words, a look at
an unfinished run, and two corrections. All runs are short retail runs with faults that we planted.

## Main result: no real gain shown

**E1 (with a separate passed run of the same task by the same team) against C1 (without), Jev, 3
seeds, recall@3: 0.90 against 0.94. The difference is −0.04 [−0.20, +0.14]** (17 held-out cases,
7 tasks; the range draws whole tasks). The bar was +0.10 and a range above 0.

- **Without the 4 cases where Kimi's recorded thinking repeats the planted sentence** (13 left):
  0.87 against 0.92, −0.05 [−0.31, +0.16]. The same answer.
- **Right step first (recall@1, description only): 0.45 with the passed run, 0.69 without**
  (−0.24 [−0.42, −0.04]). Experiment 2 also had it lower (0.40 against 0.67). So for Jev, showing a
  passed run seems to hurt the top guess on these cases. We haven't tested why.
- **An unfinished run looked better.** The first try stopped after 21 of E1's 51 calls, and I ran the
  report. It said +0.06 [0.00, +0.18], while the finished run says −0.04. The plan didn't change and
  only the finished run counts. This is why we don't stop early or pick a moment that looks good.

## Description only (held-out, 17 cases)

| Method | recall@1 | recall@3 |
|---|---|---|
| C1 / E1 / E2 Jev (3 seeds) | 0.69 / 0.45 / 0.37 | 0.94 / 0.90 / 0.82 |
| C1 / E1 / E2 Perplexity v1.2 (1 seed) | 0.41 / 0.47 / 0.41 | 0.82 / 0.94 / 0.65 |
| C1 / E1 / E2 d1.2-ultra (1 seed) | 0.71 / 0.65 / 0.59 | 0.88 / 0.94 / 0.94 |
| **Rule: last write first (no model)** | 0.65 | **1.00** |
| Rule: last step before the check | 0.00 | 0.53 |
| Random | 0.06 | 0.18 |

- **A simple rule with no model had a right step in its top 3 in all 17 cases.** 12 of them are
  lost writes and 5 are gives-up-early, whose right step is a call that counts as a write. With
  such faults, the rule is very hard to beat. It can't help when the cause isn't near a write.
- By team: Kimi (10 cases) C1 0.80 / 1.00, E1 0.37 / 0.97, rule 0.70 / 1.00. Hydrogen (7 cases) C1
  0.52 / 0.86, E1 0.57 / 0.81, rule 0.57 / 1.00 (recall@1 / recall@3).

## Test B (faults away from a write): no held-out cases

Of 100 tries with such faults, 2 gave a kept case: one with Kimi on task 72 and one with Kimi on
task 102, and both tasks are only reported. Hydrogen had none. So experiments 1 to 3 can't say
whether C1's questions help for faults away from a write. Our teams mostly recover from them. The
question needs other worlds, weaker teams, faults that stay instead of firing once, or real failures.

## What three experiments say together

1. **None of our three planned tests of finding the failed step showed a real gain.** C1 against
   the rule (+0.11 [−0.06, +0.27]), E1 against C1 in recall@1 (−0.26 [−0.57, +0.05]) and in recall@3
   (−0.04 [−0.20, +0.14]). The cases were few and their faults were alike. This doesn't show that
   decision models can't help.
2. **Clear practice results didn't hold up** (experiment 2: 0.71 against 0.10 in practice, 0.40
   against 0.67 on held-out).
3. **What they do well:** they're cheap and fast, and one call can ask many questions (RESULTS.md:
   64 questions in 0.20 s for $0.0005, against 15.4 s and $0.022 for 64 calls in a row, on one run).
4. **For the product:** hints stay off by default. If the test in the assistant (PLAN4.md) shows no
   gain either, the honest choice is to keep them off, or to use the free rule as the hint.

Decision models, the router baselines, the cascade, the probe and the skill test cost **$1.54** in
all (limit $5).
