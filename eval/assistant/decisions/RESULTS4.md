# Do the step hints help the assistant? Results (30 Nov 2026)

`PLAN4.md` fixed this test before any of its cases was asked. `hints_report.py`, the analysis, was committed
before any result was seen (`8e5d08e2`), apart from the last two lines of the script's output.
`../results/hints_kimi.md` has the whole table. Build: `23be471d`. The assistant ran on Kimi K3.1 Pro through
OpenRouter, not on the product's default, Claude. Cases: 25 failed runs of experiment 3 (short retail
runs with planted faults, 10 tasks), each asked twice with the hints off and twice with them on.

## Main result: no real gain shown

**The assistant named a right step in 0.90 of the answers without the hints and 0.90 with them: +0.00
[−0.12, +0.10].** The bar was +0.10 and a range above 0. All 25 cases have all four answers. 11 answers were cut off
by the provider (Kimi's limit of 20 calls a minute); they didn't count and were asked again. One answer had no
diagnosis. Without the cases whose traces repeat planted words: 0.89 and 0.89 (18 cases).

**So the hints stay off by default,** as the plan said for this result. They also send run content to
another host, and one case below suggests that they can mislead.

## Description only (not planned as tests; don't report these as effects)

- **Lost writes (16 cases): 0.94 off, 1.00 on. Gives-up-early (7 cases): 1.00 off, 0.79 on.** The two
  kinds point in opposite directions, and no range excludes 0.
- **In one case, the hints seem to have misled the assistant** (`gives-up-early`, task 81, Hydrogen). Both
  answers without the hints named step 29, which is right. Both answers with them named step 20, one
  of the three hinted steps, which is wrong. The three hinted steps were 15, 17 and 20. That's one case.
  A cause can't be proven from it, but it is how a wrong hint would do harm.
- **The hints were usually good:** in 41 of the 45 answers that had them, a right step was among the (at
  most three) hinted steps. In 40 of those 41, the assistant also named a right step. In the other 4
  answers, the hints held no right step and the assistant was wrong. Those were two cases, each
  asked twice: the one above, and `variant-out-of-stock` on task 72, which was also wrong without hints.
  5 answers with the hints on had no hints: those didn't use `read_run`.
- **Less work with the hints:** 9.5 tool calls per answer against 11.4 (−1.9 [−3.6, −0.7]), and $0.128
  against $0.166 (−$0.038 [−$0.106, +$0.004]). Both were to be reported, but only as description, and we
  looked at several things. Someone should test them again, with their own plan, before claiming that
  the hints save work. The times can't be compared, because of the limit on requests.

## What we'd do next

- Test on faults away from a write, longer runs, other worlds and real failures. All our cases are
  short, and nearly all of their faults are near a write, where the free rule "last write first" already finds
  a right step among its top 3 (RESULTS3.md).
- Test the hints on Claude, the product's default.
- Show the hints only when they are sure, or make them less able to anchor, and test that with new
  cases. With these cases, we'd be fitting to what we have seen.
- **A small bug to fix:** when the run is read before the first answer, the closing tag of the hints is
  escaped (`&lt;/step_checks>`). The words still reach the model. It's the same in every answer, so the test
  isn't affected.

The 100 answers and the 11 that were cut off cost **$15.55** on OpenRouter, by their own reports. The trial
before them cost $0.68 more.
