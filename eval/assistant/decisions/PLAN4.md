# Do the step hints help the assistant? Plan

Written on 30 Nov 2026, before the assistant was asked about any of these cases. Git's commit time
shows when. `PLAN.md`, `PLAN2.md` and `PLAN3.md` are about the decision model alone. This plan is
about the assistant: does it find the failed step more often when `read_run` adds the hints
(`step_checks`, design C1 with Jev)?

- **Question:** the usual one, "why did this fail?", with the open run on screen, in a blind
  conversation (`run.py`). Every approval is declined.
- **Cases:** the kept cases of experiment 3 (`cases_e6.json` and `cases_e7.json`), on all tasks. No
  case may be dropped after an answer has been seen. The assistant has never been asked about them.
  I know the tickets, and have seen other runs of these tasks.
- **Two configurations, paired:** `full` (hints off, as shipped) and `step_checks` (hints on).
  Nothing else differs. Each case is asked twice in each configuration, in a mixed order, on the
  same build. If the assistant doesn't call `read_run`, it gets no hints. That share is reported,
  because the hints can't help there.
- **Model:** Kimi K3.1 Pro through OpenRouter as the assistant's own model, as Linus asked for
  tonight's tests. So the result is about the assistant on Kimi. The product's default is Claude,
  which isn't tested here. The whole price and the time come from what was billed. The limit of 20
  requests a minute for each of the new account's models makes times useless, so they aren't compared.
- **Main measure:** the share of answers that name a right step. Each case's two answers are
  averaged, and the difference is paired by case. Its 95% range draws whole tasks.
- **A real gain:** a difference of at least +0.10 and a range above 0. If fewer than 12 cases are
  kept, it is reported as "too few cases", whatever it shows.
- **Also reported, as description only:** cost per question, how often the hints contained a right
  step among the three, and how often the assistant named another step although they did.
- **If there is no gain,** `step_checks` stays off, and the report says so. If there is one, it
  still stays off by default until someone else has seen the result: it sends run content to
  another host.
- **Cost:** at most $15 on OpenRouter for the answers. Each answer is still limited to $3.

## Notes added later

**30 Nov, before any planned case was asked:** the build is `23be471d` (with OpenRouter's prices for the spending
limit), and Kimi K3.1 Pro is set as the assistant's model in the copy's project. As a trial, one old development
case (lost-write, task 27; `results/smoke_hints.jsonl`, not used) was asked once in each configuration. Both named
the right step, for $0.29 (`full`) and $0.38 (`step_checks`), in 118 and 157 s. The hints came from one Jev
call (24 steps, 0.15 s, $0.0004). From this trial, three changes, made before any case of this plan was asked:

- **Cost:** 100 answers would cost about $34, not $15. The limit is now **$45** (`run.py --max-usd 45`). Linus
  allows $150 to $200 on OpenRouter tonight, and $25.16 had been used. If the limit stops the run early,
  the test is over only the cases that have all four answers, and the report says how many were left out.
- **Two questions at a time.** Waiting because of the account's limit (20 Kimi requests a minute) makes
  times useless, so they still aren't compared. An answer the provider cuts off isn't counted and
  is asked again, as `run.py` always does.
- **What the assistant can see:** the copy also holds other runs of the same tasks, some of them
  passed. In both trial answers, the assistant looked at another run of the same task on its own.
  A blind conversation hides forks, so it can't see our confirming reruns. Both configurations can do
  this, and how often they did is reported.

**30 Nov, after the first pass (89 of 100 answers count):** 11 answers were cut off by the provider (Kimi's
limit of 20 calls a minute, with two questions at once). As planned, they are asked again, this time one
at a time. I had not looked at any results, except for the last two lines of the script's output. They show
one right and one wrong answer. Nothing else is changed.
