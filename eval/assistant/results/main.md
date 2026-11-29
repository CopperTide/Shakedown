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

## Only cases whose fault passed the control (confirm.py)

| | Right step (95% range) | Right every time | Right source | Cost | Cost per right answer | Same calls, no cache | Cached | Median / slowest | Model calls | Prompt tokens |
|---|---|---|---|---|---|---|---|---|---|---|
| Default | 20 of 21 (77% to 99%) | 6 of 7 cases | 100% | $0.049 | $0.051 | $0.149 | 84% | 16 s / 29 s | 4.7 | 66,902 |
| No router | 19 of 21 (71% to 97%) | 6 of 7 cases | 100% | $0.047 | $0.052 | $0.168 | 87% | 18 s / 31 s | 5.0 | 76,072 |
| Router at every step | 19 of 21 (71% to 97%) | 6 of 7 cases | 100% | $0.044 | $0.048 | $0.155 | 88% | 18 s / 30 s | 7.5 | 71,389 |
| Always Opus | 21 of 21 (85% to 100%) | 7 of 7 cases | 100% | $0.120 | $0.120 | $0.406 | 86% | 26 s / 51 s | 5.5 | 91,223 |
| No prompt cache | 19 of 21 (71% to 97%) | 6 of 7 cases | 100% | $0.148 | $0.163 | $0.148 | 1% | 16 s / 30 s | 4.6 | 66,188 |
| Opus, one prompt | 12 of 21 (37% to 76%) | 3 of 7 cases | 81% | $0.048 | $0.085 | $0.048 | 0% | 8 s / 15 s | 1.0 | 9,084 |

| Planted fault | Right step (default) |
|---|---|
| gives-up-early | 6 of 6 |
| lost-write | 14 of 15 |
