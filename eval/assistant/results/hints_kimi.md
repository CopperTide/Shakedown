# The assistant with and without the step hints (Kimi K3.1 Pro)

The plan is decisions/PLAN4.md. Each case counts once (its two answers averaged), and each range draws whole tasks (10,000 draws).

100 counted answers; 25 of 25 cases have all four. Not counted (cut off by the provider, asked again): 11. Answers with no diagnosis: 1.

| Cases | n | Off (`full`) | On (`step_checks`) | Difference [95% range] |
|---|---|---|---|---|
| All (the planned test) | 25 | 0.90 | 0.90 | +0.00 [-0.12, +0.10] |

**no real gain shown** (a real gain needs at least +0.10 and a range above 0).

Description only:

| Cases | n | Off | On | Difference |
|---|---|---|---|---|
| fault: gives-up-early | 7 | 1.00 | 0.79 | -0.21 [-0.50, +0.00] |
| fault: lost-write | 16 | 0.94 | 1.00 | +0.06 [+0.00, +0.14] |
| fault: request-left-out-of-handoff | 1 | 0.50 | 1.00 | +0.50 [+0.50, +0.50] |
| fault: variant-out-of-stock | 1 | 0.00 | 0.00 | +0.00 [+0.00, +0.00] |
| team: api-hydrogen | 8 | 0.94 | 0.88 | -0.06 [-0.30, +0.21] |
| team: api-kimi | 17 | 0.88 | 0.91 | +0.03 [-0.08, +0.12] |
| without planted words in the agents' thinking (PLAN3.md) | 18 | 0.89 | 0.89 | +0.00 [-0.12, +0.12] |

| | Off | On |
|---|---|---|
| Cost per answer, as reported ($) | 0.166 | 0.128 |
| Tool calls per answer | 11.440 | 9.520 |
| Answers that used `read_run` | 0.800 | 0.900 |
| Answers that looked for other runs | 0.080 | 0.060 |

Answers with the hints on: 50. With a block of hints: 45. Its (at most 3) steps held a right step: 41. Of these, the answer named another step: 1. Where they held none, the answer was right: 0 of 4.

Check: 0 answers with the hints off had a block of hints (must be 0).
