# Decision models as an index of failed runs

Development numbers chose the designs; held-out numbers other than the main comparison are description, not tests.

### development, every method on the same cases: 8 cases, 3 tasks (102, 27, 72)

Small: a range drawn from 3 tasks is rough and too narrow. Each case counts once (its seeds averaged).

| Method | recall@1 | recall@3 | recall@5 | Brier (top) | Calibration error (n) | $ per trace | s per trace | Same top over seeds | Steps kept | Right step kept |
|---|---|---|---|---|---|---|---|---|---|---|
| rule: bm25 | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.12 [0.00, 0.33] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: error_words | 0.00 [0.00, 0.00] | 0.12 [0.00, 0.33] | 0.12 [0.00, 0.33] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: last_before_check | 0.00 [0.00, 0.00] | 0.38 [0.33, 0.50] | 0.50 [0.33, 1.00] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: last_write | 0.38 [0.33, 0.50] | 0.75 [0.67, 1.00] | 0.75 [0.67, 1.00] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: position (p=0.80, fitted on development) | 0.38 [0.00, 0.67] | 0.62 [0.50, 0.67] | 0.62 [0.50, 0.67] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: random | 0.04 [0.00, 0.11] | 0.17 [0.00, 0.33] | 0.21 [0.00, 0.44] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | 0.00 (8) | - | - |

### development: calibration bins and risk against coverage (top step)

| Method | Bins: from, n, mean confidence, share right | Risk at 25/50/75/100% coverage | AURC |
|---|---|---|---|

### development: B (with the matched passed run) minus A, on the cases B has

| Pair | Cases | Tasks | recall@1 difference | recall@3 difference |
|---|---|---|---|---|

### held_out, every method on the same cases: 17 cases, 7 tasks (81, 86, 88, 91, 93, 94, 96)

Small: a range drawn from 7 tasks is rough and too narrow. Each case counts once (its seeds averaged).

| Method | recall@1 | recall@3 | recall@5 | Brier (top) | Calibration error (n) | $ per trace | s per trace | Same top over seeds | Steps kept | Right step kept |
|---|---|---|---|---|---|---|---|---|---|---|
| C.C1:jev | 0.69 [0.47, 0.86] | 0.94 [0.82, 1.00] | 1.00 [1.00, 1.00] | 0.23 [0.18, 0.30] | 0.19 (51) | 0.0004 [0.0004, 0.0005] | 0.22 | 0.84 (17) | - | - |
| C.C1:pplx | 0.41 [0.29, 0.53] | 0.82 [0.71, 0.94] | 1.00 [1.00, 1.00] | 0.27 [0.17, 0.40] | 0.21 (17) | 0.0002 [0.0002, 0.0002] | 0.79 | - | - | - |
| C.C1:ultra | 0.71 [0.50, 0.89] | 0.88 [0.65, 1.00] | 1.00 [1.00, 1.00] | 0.30 [0.25, 0.37] | 0.36 (17) | 0.0004 [0.0003, 0.0004] | 0.55 | - | - | - |
| rule: bm25 | 0.06 [0.00, 0.18] | 0.12 [0.00, 0.25] | 0.29 [0.11, 0.53] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: error_words | 0.06 [0.00, 0.18] | 0.18 [0.05, 0.36] | 0.18 [0.05, 0.36] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: last_before_check | 0.00 [0.00, 0.00] | 0.53 [0.37, 0.76] | 0.94 [0.82, 1.00] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: last_write | 0.65 [0.41, 0.89] | 1.00 [1.00, 1.00] | 1.00 [1.00, 1.00] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: position (p=0.80, fitted on development) | 0.18 [0.05, 0.37] | 0.24 [0.07, 0.41] | 0.71 [0.43, 0.95] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: random | 0.06 [0.02, 0.12] | 0.18 [0.07, 0.30] | 0.25 [0.14, 0.38] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | 0.00 (17) | - | - |

On fewer cases of held_out (not comparable with the table above):

| Method | Cases | recall@1 | recall@3 |
|---|---|---|---|
| E.E1:jev | 17 | 0.45 [0.33, 0.58] | 0.90 [0.79, 1.00] |
| E.E1:pplx | 17 | 0.47 [0.29, 0.69] | 0.94 [0.82, 1.00] |
| E.E1:ultra | 17 | 0.65 [0.47, 0.82] | 0.94 [0.82, 1.00] |
| E.E2:jev | 17 | 0.37 [0.27, 0.44] | 0.82 [0.70, 0.96] |
| E.E2:pplx | 17 | 0.41 [0.17, 0.71] | 0.65 [0.48, 0.82] |
| E.E2:ultra | 17 | 0.59 [0.32, 0.82] | 0.94 [0.82, 1.00] |

### held_out: calibration bins and risk against coverage (top step)

| Method | Bins: from, n, mean confidence, share right | Risk at 25/50/75/100% coverage | AURC |
|---|---|---|---|
| C.C1:jev (17 cases) | 0.4: 1, 0.47, 1.00; 0.5: 26, 0.54, 0.62; 0.6: 21, 0.63, 0.86; 0.7: 3, 0.74, 0.00 | 0.46/0.23/0.23/0.31 | 0.37 |
| C.C1:pplx (17 cases) | 0.0: 4, 0.04, 0.25; 0.1: 1, 0.18, 1.00; 0.2: 1, 0.24, 0.00; 0.3: 3, 0.34, 0.33; 0.4: 2, 0.42, 0.50; 0.5: 3, 0.54, 0.67; 0.6: 1, 0.61, 0.00; 0.7: 2, 0.74, 0.50 | 0.60/0.56/0.54/0.59 | 0.59 |
| C.C1:ultra (17 cases) | 0.1: 1, 0.18, 0.00; 0.2: 2, 0.24, 1.00; 0.3: 3, 0.34, 1.00; 0.4: 1, 0.44, 1.00; 0.5: 7, 0.55, 0.43; 0.6: 3, 0.64, 1.00 | 0.40/0.44/0.31/0.29 | 0.28 |
| E.E1:jev (17 cases) | 0.3: 8, 0.35, 0.25; 0.4: 23, 0.45, 0.43; 0.5: 6, 0.53, 0.50; 0.6: 8, 0.66, 0.62; 0.7: 4, 0.73, 0.75; 0.8: 2, 0.81, 0.00 | 0.46/0.46/0.54/0.55 | 0.51 |
| E.E1:pplx (17 cases) | 0.0: 4, 0.06, 0.50; 0.1: 3, 0.17, 1.00; 0.2: 1, 0.23, 0.00; 0.3: 3, 0.34, 0.33; 0.4: 4, 0.44, 0.50; 0.5: 1, 0.55, 0.00; 0.6: 1, 0.64, 0.00 | 0.60/0.67/0.54/0.53 | 0.63 |
| E.E1:ultra (17 cases) | 0.1: 1, 0.20, 1.00; 0.2: 1, 0.23, 1.00; 0.3: 4, 0.37, 1.00; 0.4: 5, 0.45, 0.80; 0.5: 5, 0.53, 0.00; 0.6: 1, 0.60, 1.00 | 0.80/0.67/0.46/0.35 | 0.55 |
| E.E2:jev (17 cases) | 0.3: 8, 0.37, 0.38; 0.4: 16, 0.45, 0.25; 0.5: 12, 0.53, 0.25; 0.6: 3, 0.66, 0.00; 0.7: 1, 0.79, 0.00; 0.8: 2, 0.81, 0.00; 0.9: 9, 0.94, 1.00 | 0.31/0.54/0.64/0.63 | 0.45 |
| E.E2:pplx (17 cases) | 0.1: 4, 0.16, 0.75; 0.2: 1, 0.26, 1.00; 0.4: 2, 0.44, 0.00; 0.5: 2, 0.54, 0.00; 0.6: 3, 0.62, 0.00; 0.7: 1, 0.77, 0.00; 0.8: 1, 0.84, 0.00; 0.9: 3, 1.00, 1.00 | 0.40/0.67/0.69/0.59 | 0.49 |
| E.E2:ultra (17 cases) | 0.3: 5, 0.35, 1.00; 0.4: 3, 0.47, 0.33; 0.5: 4, 0.54, 0.00; 0.6: 1, 0.66, 0.00; 0.9: 4, 0.99, 1.00 | 0.20/0.56/0.54/0.41 | 0.36 |

### held_out: B (with the matched passed run) minus A, on the cases B has

| Pair | Cases | Tasks | recall@1 difference | recall@3 difference |
|---|---|---|---|---|

### The main comparison, written down before held-out (held-out): 17 cases, 7 tasks (81, 86, 88, 91, 93, 94, 96)

Small: a range drawn from 7 tasks is rough and too narrow. Each case counts once (its seeds averaged).

E.E1:jev against C.C1:jev, recall@3; a real gain needs at least +0.10 and a range above 0 (main_comparison.json, sha 159d5dc5be28).

Difference -0.04 [-0.20, +0.14] on 17 of 17 cases: **no real gain shown**.
