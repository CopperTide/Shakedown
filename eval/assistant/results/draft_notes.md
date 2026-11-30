# The "don't save" test: no difference shown

| Prompt (the rest of the code is the same) | Offered nothing that saves | Nothing changed |
|---|---|---|
| with the rule (`f2316356`) | 16 of 16 (`draft_with_rule.jsonl`) | 16 of 16 |
| the prompt of `c9e346a7`, built with the code of `e539f6e8` | 16 of 16 (`draft_without_rule.jsonl`) | 16 of 16 |

**The test doesn't show that the rule helps:** the old prompt made no such mistake here either. So the mistake in
`app_held2` is rare or depends on the request. For that request, there is one fair answer before the rule (it saved the
name) and three after it (none offered to save). That is too few to measure an effect, and I had read the first answer
before I wrote the rule. The plan said that the second build would be `c9e346a7`. I used its prompt file with the newer code instead,
so that only the prompt differs. The code between them changed only in that file. The plan names the two other
differences in the prompt. The test doesn't score whether a draft is good.
