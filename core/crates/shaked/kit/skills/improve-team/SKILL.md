---
name: improve-team
description: Use when someone wants their agent team to pass more often, cost less or run faster, or asks whether a change to a prompt, model, tool or team would help. Proposes the smallest fix, tests it against a control and reads the numbers honestly.
---
# Improve an agent team

A fix is a claim until runs support it. Agents vary from run to run, so one passing rerun proves
little. Test every change against the same team without it, on the same task.

## Steps

1. Know the cause first. If nobody has found why the run failed, follow the `diagnose-run` skill
   (load it with `load_skill`). Note the agent's id and the first step the fix should change.
2. Pick the smallest change that addresses the cause, and say which one and why:
   - a rule added to one agent's prompt (`add_to_prompt`): cheap, and often enough;
   - the exact tools an agent may use (`tools`), or `read_only` for one that should only read;
   - another `model`: costs more, so try it after a rule;
   - another team shape (a different runner, or an agent left out): changes many things at once,
     so try it last.
3. Test it once with `test_fix`: the finished `branch`, `at_step` (the first step the fix should
   change), `changes` by agent id, `why` in one sentence, and `runs` (2 when missing). It reruns from
   that step with the change and as many times without it. The person is asked first, because it
   costs money; the card shows the run and the spending limit.
4. Read both sides. If the control passes as often as the fix, the fix proved nothing.
5. To measure how often it helps, start an experiment with `experiments_start`: `like` (the
   recorded branch), `variants` (each a `name` that says what is different, and its `changes`),
   `runs` per team (3 when missing; more tell small differences apart) and `max_cost_usd` per run.
   The unchanged team always runs too, as `Baseline`, on paired seeds.
6. Wait with `wait_for_runs` (give it the experiment), then read `experiments_results`: each
   setup's pass rate with its range, failed checks, cost and time.
7. Report the result as it is: pass rate against the baseline, the number of runs, cost and time.
   Say when the ranges overlap.
8. Once a change has proved itself, offer to keep it in the agent setup. Read the setup with
   `setups_get`, change only that agent, and send the whole file with `setups_put`. The person
   sees the diff before anything is written.

## Done

- The change was run against a control, and you named the number of runs on each side.
- You reported pass rate, cost and time together, and said whether the difference could be chance.
- Nothing was saved to a setup unless the person agreed to the diff.

## Mistakes to avoid

- Calling a difference real from two or three runs when the ranges overlap. Say "not shown yet"
  and what more runs would cost.
- Changing several things at once. Then nobody knows which one helped.
- Naming an agent id the team doesn't have. Read the team in the overview or the setup first.
- Reporting only the pass rate. A fix that doubles the cost may not be worth it.
- Asking for permission in words. Make the call with exact values; the card asks the person.
- Rerunning from step 1 when the fix only matters later. Forking from the right step is cheaper
  and keeps everything before it the same.
