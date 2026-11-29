# main: 198 answers, $14.07 at list price

## All cases, labelled before the run

| | Right step (95% range) | Right every time | Right source | Cost | Cost per right answer | Same calls, no cache | Cached | Median / slowest | Model calls | Prompt tokens |
|---|---|---|---|---|---|---|---|---|---|---|
| Default | 26 of 33 (62% to 89%) | 8 of 11 cases | 82% | $0.046 | $0.058 | $0.133 | 83% | 15 s / 29 s | 4.3 | 59,219 |
| No router | 24 of 33 (56% to 85%) | 7 of 11 cases | 79% | $0.044 | $0.061 | $0.152 | 87% | 16 s / 31 s | 4.8 | 68,469 |
| Router at every step | 25 of 33 (59% to 87%) | 8 of 11 cases | 82% | $0.042 | $0.056 | $0.138 | 86% | 17 s / 30 s | 6.8 | 62,861 |
| Always Opus | 27 of 33 (66% to 91%) | 9 of 11 cases | 82% | $0.114 | $0.139 | $0.369 | 86% | 25 s / 51 s | 5.1 | 82,063 |
| No prompt cache | 24 of 33 (56% to 85%) | 7 of 11 cases | 79% | $0.135 | $0.186 | $0.135 | 1% | 15 s / 30 s | 4.4 | 59,869 |
| Opus, one prompt | 18 of 33 (38% to 70%) | 5 of 11 cases | 70% | $0.045 | $0.082 | $0.045 | 0% | 5 s / 15 s | 1.0 | 8,801 |

| Planted fault | Right step (default) |
|---|---|
| gives-up-early | 6 of 6 |
| lost-write | 14 of 15 |
| order-read-timeout | 0 of 3 |
| stale-order-status | 3 of 6 |
| wrong-item-in-handoff | 3 of 3 |
