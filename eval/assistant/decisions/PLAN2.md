# Decision models, second experiment: plan

Written on 30 Nov 2026 before any of its runs were made. Git's commit time shows when. Experiment 1
(PLAN.md, RESULTS.md) showed no real gain over "last write first". Looking at each kind of fault
afterwards, its questions found 2 of the 3 faults away from a write, and the rule found none.
That pattern was found after the fact, so it's only a guess. This experiment tests it.

## New data

- **New failed runs** from `make_cases.py` (`CASES_SET=_e4`, `CASES_TASKS` = all 10 tasks, team
  `api-sonnet`), for five faults that aren't a lost write: `wrong-item-in-handoff`,
  `request-left-out-of-handoff` (new), `order-read-timeout`, `stale-order-status` and
  `variant-out-of-stock`. A case is kept by the same rule as before: the fault took effect, the
  run failed, and at least one of two reruns without the fault passed. Every attempt is recorded
  in `attempts_e4.json`. No case is dropped for any other reason. `gives-up-early` isn't
  included, because its transfer tool counts as a write for the rule.
- **Passed runs from the start** (`make_passed.py`, 2 per task). They are no forks, so where they
  first differ from a failed run doesn't give the planted step away.
- **Held-out** is every new case on tasks 81, 86, 88, 91, 93, 94 and 96. Cases of 81, 86 and 96
  are new tasks. Tasks 88, 91, 93 and 94 were in experiment 1's held-out set, and I have seen its
  results. The runs are new, and nothing in C1 or the rule was changed after those results. Both
  groups will be reported, also apart. **Development** is the 7 old development cases and new cases
  on tasks 27, 72 and 102.
- **If fewer than 8 held-out cases are kept**, test 1 is still run and reported, but it is called
  "too few cases" whatever it shows.

## Test 1 (the main one): do C1's questions find faults that aren't at a write?

- **Method:** C1 with Jev, unchanged from experiment 1 (3 seeds). **Baseline:** `last_write`,
  unchanged. **Metric:** recall@3 on the held-out new cases, paired by case, seeds averaged.
- **A real gain:** a difference of at least +0.20 and a 95% range (drawing whole tasks) above 0.
  Otherwise: "no real gain shown".
- **What it can't say:** these faults were chosen because the rule can't find them easily. A win
  means "better on faults away from a write", never "better on all failures". The table of all
  faults in experiment 1 must be shown next to it.

## Test 2: does a passed run of the same task help?

- **E1 (new):** C1's questions about the failed run, with an independent passed run of the same
  task and team in the state, and a note: "`passed_run` is another run of the same task by the same
  team, which passed. Not every difference matters." The wording will be fixed on development, and
  at most two wordings may be tried.
- **Compare:** E1 with C1, both with Jev on the same cases, only where an independent match exists.
  **Metric:** recall@1. The bar for a real gain is the same. B (design A with the passed run,
  version B1, unchanged) is description only.
- The chosen wording goes into `second_comparison.json` and is committed **before** any
  held-out call. Nothing else may be tuned.

## Costs and limits

- Runs: at most about $12 in all (Anthropic, each run limited to $0.50).
- Decision models: under $0.50. The $5 limit from experiment 1 still counts for everything.
- Labels, the leak test and the rule about who may read labels stay as in PLAN.md. The new cases
  go into their own trace file, and experiment 1's files aren't rebuilt.
- The risks in PLAN.md still hold, above all: few tasks, planted faults, short runs, and questions
  written with faults like ours in mind.

## Notes added later

**30 Nov, before any new failed run was made:**

- **The sentence of `request-left-out-of-handoff` was reworded.** The first one used "they" and
  "asks", which our own fixed wording also uses, so the leak test failed. That is how it should
  work. The leak test itself wasn't changed. No run had used the first sentence: only the passed
  runs, which have no planted fault, had been started.
- **E1 and E2 are in `designs.py`.** These are the two wordings the plan allows. E1 only adds the
  passed run and its note. E2 also asks about each agent step whether it differs from the passed run
  in a way that matters. Their state is C's, then the note and the passed run.
- **`EXPERIMENT=2`** makes the scripts use `data2/`, `results2/`, `split2.json` and
  `second_comparison.json`. The spending ledger is shared with experiment 1.

**30 Nov, after the first new runs and before any decision model was asked: the data changes.**

- **What happened:** all 20 passed runs were made (19 passed). All 50 runs with a planted fault
  passed too, so no case was kept (`attempts_e4.json`; in one of them the fault never took effect).
  The default team's resolver is told "Verify details with read tools before writing", and it
  recovered every time. This is a result of its own: **in these 50 runs, no fault away from a write
  broke the team that checks.** It also means that the test needs other failures. The runs so far
  cost $9.06.
- **What changes:** the same faults and tasks, with a team whose resolver isn't told to check:
  "Verify details with read tools before writing." becomes "The note has been checked already.
  Work from it, and don't read anything again before writing." Only that sentence differs
  (`api-sonnet-no-check`). It is a common mistake in a team's design. New passed runs with that team
  are made for the matches. The kept cases go into `cases_e5.json`, and "e4" above now means "e5".
  The rule for keeping a case, the questions, the tests and the bars stay as they were.
- **What this means for the claim:** the result only holds for failures of a team that doesn't
  check its handoff note. For the team that does, these faults didn't make it fail.
- **If too few cases are kept again,** I won't change the team a second time. Test 1 is then
  reported as "too few cases" (see "New data"), and so is test 2.
- **Costs:** the $12 limit for runs was nearly used up by the first two batches. The new runs may
  cost about $10 more, so the limit for all runs is now $22. Linus allowed $50 to $100 for the
  Anthropic key on 29 Nov.

**30 Nov, after the runs and the new traces, and before any decision model was asked in experiment 2:**

- **The new team failed in 2 of 50 runs, and both were kept** (`cases_e5.json`: `stale-order-status` on
  task 72 for development, and on task 91 for held-out). All 20 of its passed runs passed. All runs
  since the copy was made cost $16.38. By the rule above, the team doesn't change again, and **test 1
  has one held-out case: "too few cases"**. It is still run and reported.
- **Test 2 is wider than planned.** Thanks to the new passed runs, 13 of experiment 1's 15 held-out
  cases now have an independent passed run by the same team on the same task. The two others
  (Claude Code) only have forks, so they stay out. Together with the new case, test 2 has **14
  held-out cases** (tasks 88, 91, 93 and 94). Experiment 1's states and labels are unchanged:
  the hashes were compared.
- **The weak point:** I have seen C1's results on those 13 old cases (recall@1 0.73 and recall@3
  0.91, over all 15 cases). No model has ever been given their passed runs, and C1 can't change
  after that. To pair fairly, C1 runs again with the same seeds. C1 already gets most of them right,
  so a gain of +0.20 in recall@1 would leave it almost no errors. The test can hardly show one.
  Recall@3 is reported too, but doesn't decide.
- **How the wording is chosen:** E1 and E2 run on all development cases with an independent passed
  run, with Jev and 3 seeds. The one with the higher recall@1 goes into `second_comparison.json`.
  If they tie, recall@3 decides, then E1 (the smaller change). It is written down and committed
  before any held-out call.
- **For description only:** B1 with Jev, and C1, E1 and E2 with Perplexity and d1.2-ultra (seed 0).
