# Plan for the second held-out app tasks (written before any answer, 30 Nov 2026, 10:37 ET)

- **Tasks:** the 12 of `HELD_OUT_2`. They were written by another model session that was told not to read the agent's
  prompts, tools or skills, its docs, earlier results, or the changelog. It proved each check in a browser
  (`app_tasks2_check.py`). I read the tasks and changed none.
- **Build:** the release build of `c9e346a7`, in the copy of the app (port 4512). Claude's tiers through OpenRouter,
  the default options (`full`).
- **Run:** every task 3 times, once. The first answer that counts is the result, whatever it is. The cost limit is $4.
- **Main number:** right answers out of 36, with a 95% Wilson range (too narrow, because repeats aren't independent).
  **No task is left out.**
- **Known before the run:** the agent never acts under Settings, by design (`hands/rules.rs`), so it can't do
  `rename-draft`. That task stays in the main number. A second number without it only explains the first.
- **Before the answers:** I didn't change the agent because of these tasks, and I won't before the run ends.
  Any fix after it needs a new test: these tasks are then used up.
