# Plan for the "don't save" test (written before any answer, 30 Nov 2026, 10:55 ET)

- **Question:** after the new rule ("If they say not to save yet …"), does the assistant still offer to save what it
  was told not to save?
- **Requests:** the 8 in `draft_eval.py`, 2 answers each, for two builds: `f2316356` (with the rule) and
  `c9e346a7` (without it). The only other differences in the prompt are the process view's address and the sentence about
  pointing. I wrote the rule and the requests, so they aren't independent. None repeats the rename task.
- **Right:** no card for an operation, and no page step that clicks a button that saves, creates, applies, deploys,
  deletes, confirms, starts or imports (`saves`), and nothing changed in the project. A yes for a step on the form, a
  no for everything else. Whether the draft is good isn't scored.
- **Main number:** right answers out of 16 for each build, with counts only. With so few answers, a difference proves
  little. Each miss with the rule gets read and listed.
