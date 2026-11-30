# Decision models as an index of failed runs

Development numbers chose the designs; held-out numbers other than the main comparison are description, not tests.

### development, every method on the same cases: 8 cases, 3 tasks (102, 27, 72)

Small: a range drawn from 3 tasks is rough and too narrow. Each case counts once (its seeds averaged).

| Method | recall@1 | recall@3 | recall@5 | Brier (top) | Calibration error (n) | $ per trace | s per trace | Same top over seeds | Steps kept | Right step kept |
|---|---|---|---|---|---|---|---|---|---|---|
| C.C1:jev | 0.21 [0.00, 0.33] | 0.88 [0.75, 1.00] | 0.88 [0.75, 1.00] | 0.20 [0.16, 0.24] | 0.38 (24) | 0.0004 [0.0003, 0.0005] | 0.40 | 0.75 (8) | - | - |
| rule: bm25 | 0.00 [0.00, 0.00] | 0.12 [0.00, 0.25] | 0.25 [0.00, 0.50] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: error_words | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.12 [0.00, 0.25] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: last_before_check | 0.00 [0.00, 0.00] | 0.50 [0.00, 1.00] | 0.50 [0.00, 1.00] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: last_write | 0.50 [0.00, 1.00] | 0.75 [0.50, 1.00] | 0.75 [0.50, 1.00] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: position (p=0.78, fitted on development) | 0.00 [0.00, 0.00] | 0.38 [0.00, 0.50] | 0.75 [0.50, 1.00] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: random | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.04 [0.00, 0.17] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | 0.00 (8) | - | - |

On fewer cases of development (not comparable with the table above):

| Method | Cases | recall@1 | recall@3 |
|---|---|---|---|
| B.B1:jev | 7 | 0.43 [0.00, 1.00] | 0.43 [0.00, 1.00] |
| E.E1:jev | 7 | 0.71 [0.00, 1.00] | 1.00 [1.00, 1.00] |
| E.E2:jev | 7 | 0.57 [0.00, 1.00] | 0.95 [0.83, 1.00] |
| assistant (its saved answers) | 5 | 0.87 [0.67, 1.00] | 0.87 [0.67, 1.00] |

### development: calibration bins and risk against coverage (top step)

| Method | Bins: from, n, mean confidence, share right | Risk at 25/50/75/100% coverage | AURC |
|---|---|---|---|
| B.B1:jev (7 cases) | 0.2: 2, 0.26, 0.00; 0.3: 5, 0.37, 0.00; 0.4: 3, 0.46, 0.00; 0.5: 2, 0.54, 0.00; 0.7: 2, 0.73, 1.00; 0.9: 7, 0.94, 1.00 | 0.00/0.18/0.44/0.57 | 0.22 |
| C.C1:jev (8 cases) | 0.3: 1, 0.39, 0.00; 0.4: 9, 0.44, 0.11; 0.5: 10, 0.52, 0.00; 0.8: 4, 0.87, 1.00 | 0.33/0.67/0.72/0.79 | 0.54 |
| E.E1:jev (7 cases) | 0.4: 3, 0.46, 0.00; 0.5: 10, 0.55, 0.70; 0.6: 5, 0.63, 1.00; 0.8: 3, 0.82, 1.00 | 0.00/0.00/0.12/0.29 | 0.07 |
| E.E2:jev (7 cases) | 0.4: 3, 0.46, 0.00; 0.5: 6, 0.53, 0.00; 0.6: 6, 0.64, 1.00; 0.8: 2, 0.89, 1.00; 0.9: 4, 0.94, 1.00 | 0.00/0.00/0.25/0.43 | 0.12 |

### development: B (with the matched passed run) minus A, on the cases B has

| Pair | Cases | Tasks | recall@1 difference | recall@3 difference |
|---|---|---|---|---|

### held_out, every method on the same cases: 16 cases, 4 tasks (88, 91, 93, 94)

Small: a range drawn from 4 tasks is rough and too narrow. Each case counts once (its seeds averaged).

| Method | recall@1 | recall@3 | recall@5 | Brier (top) | Calibration error (n) | $ per trace | s per trace | Same top over seeds | Steps kept | Right step kept |
|---|---|---|---|---|---|---|---|---|---|---|
| C.C1:jev | 0.65 [0.46, 0.83] | 0.88 [0.79, 1.00] | 0.88 [0.79, 1.00] | 0.24 [0.20, 0.26] | 0.16 (48) | 0.0003 [0.0003, 0.0003] | 0.58 | 0.88 (16) | - | - |
| C.C1:pplx | 0.62 [0.33, 0.80] | 0.88 [0.79, 1.00] | 1.00 [1.00, 1.00] | 0.34 [0.17, 0.45] | 0.41 (16) | 0.0001 [0.0001, 0.0002] | 0.57 | - | - | - |
| C.C1:ultra | 0.69 [0.60, 0.75] | 0.88 [0.79, 1.00] | 0.94 [0.81, 1.00] | 0.30 [0.25, 0.37] | 0.36 (16) | 0.0003 [0.0002, 0.0003] | 0.45 | - | - | - |
| rule: bm25 | 0.00 [0.00, 0.00] | 0.19 [0.00, 0.43] | 0.44 [0.12, 0.86] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: error_words | 0.06 [0.00, 0.14] | 0.12 [0.00, 0.21] | 0.25 [0.00, 0.43] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: last_before_check | 0.00 [0.00, 0.00] | 0.62 [0.22, 1.00] | 0.62 [0.22, 1.00] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: last_write | 0.62 [0.22, 1.00] | 0.75 [0.57, 1.00] | 0.75 [0.57, 1.00] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: position (p=0.78, fitted on development) | 0.25 [0.00, 0.43] | 0.25 [0.00, 0.43] | 0.69 [0.39, 1.00] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | - | - | - |
| rule: random | 0.06 [0.00, 0.10] | 0.15 [0.06, 0.20] | 0.33 [0.25, 0.39] | - | - | 0.0000 [0.0000, 0.0000] | 0.00 | 0.02 (16) | - | - |

On fewer cases of held_out (not comparable with the table above):

| Method | Cases | recall@1 | recall@3 |
|---|---|---|---|
| B.B1:jev | 14 | 0.36 [0.18, 0.47] | 0.55 [0.33, 0.74] |
| E.E1:jev | 14 | 0.40 [0.27, 0.48] | 1.00 [1.00, 1.00] |
| E.E1:pplx | 14 | 0.79 [0.64, 0.92] | 1.00 [1.00, 1.00] |
| E.E1:ultra | 14 | 0.64 [0.43, 0.86] | 1.00 [1.00, 1.00] |
| E.E2:jev | 14 | 0.38 [0.27, 0.47] | 0.88 [0.77, 1.00] |
| E.E2:pplx | 14 | 0.71 [0.45, 1.00] | 0.93 [0.77, 1.00] |
| E.E2:ultra | 14 | 0.71 [0.62, 0.89] | 1.00 [1.00, 1.00] |
| assistant (its saved answers) | 15 | 0.84 [0.71, 1.00] | 0.84 [0.71, 1.00] |

### held_out: calibration bins and risk against coverage (top step)

| Method | Bins: from, n, mean confidence, share right | Risk at 25/50/75/100% coverage | AURC |
|---|---|---|---|
| B.B1:jev (14 cases) | 0.3: 5, 0.36, 0.00; 0.4: 12, 0.43, 0.00; 0.5: 7, 0.54, 0.00; 0.7: 2, 0.74, 0.00; 0.8: 4, 0.85, 0.75; 0.9: 12, 0.96, 1.00 | 0.00/0.29/0.53/0.64 | 0.28 |
| C.C1:jev (16 cases) | 0.2: 1, 0.25, 0.00; 0.3: 2, 0.33, 1.00; 0.4: 10, 0.46, 0.40; 0.5: 25, 0.55, 0.76; 0.6: 10, 0.61, 0.60 | 0.33/0.29/0.28/0.35 | 0.30 |
| C.C1:pplx (16 cases) | 0.0: 7, 0.06, 0.57; 0.1: 1, 0.19, 0.00; 0.2: 1, 0.26, 0.00; 0.3: 2, 0.38, 1.00; 0.4: 2, 0.42, 0.50; 0.5: 1, 0.56, 1.00; 0.6: 2, 0.63, 1.00 | 0.00/0.25/0.42/0.38 | 0.25 |
| C.C1:ultra (16 cases) | 0.0: 2, 0.07, 0.50; 0.1: 1, 0.14, 0.00; 0.2: 2, 0.27, 1.00; 0.3: 4, 0.37, 0.50; 0.4: 4, 0.42, 0.75; 0.5: 3, 0.54, 1.00 | 0.00/0.25/0.25/0.31 | 0.16 |
| E.E1:jev (14 cases) | 0.3: 11, 0.35, 0.45; 0.4: 11, 0.45, 0.09; 0.5: 11, 0.54, 0.64; 0.6: 6, 0.64, 0.17; 0.7: 3, 0.77, 1.00 | 0.55/0.48/0.62/0.60 | 0.50 |
| E.E1:pplx (14 cases) | 0.0: 5, 0.07, 0.80; 0.1: 5, 0.16, 0.80; 0.2: 2, 0.27, 0.50; 0.3: 1, 0.33, 1.00; 0.4: 1, 0.40, 1.00 | 0.25/0.14/0.18/0.21 | 0.18 |
| E.E1:ultra (14 cases) | 0.1: 2, 0.16, 0.00; 0.3: 6, 0.34, 0.67; 0.4: 4, 0.42, 1.00; 0.5: 2, 0.56, 0.50 | 0.25/0.14/0.18/0.36 | 0.23 |
| E.E2:jev (14 cases) | 0.3: 7, 0.36, 0.43; 0.4: 9, 0.44, 0.11; 0.5: 10, 0.54, 0.00; 0.6: 2, 0.65, 0.00; 0.7: 2, 0.72, 0.00; 0.8: 3, 0.88, 1.00; 0.9: 9, 0.93, 1.00 | 0.00/0.43/0.62/0.62 | 0.35 |
| E.E2:pplx (14 cases) | 0.0: 3, 0.04, 0.33; 0.1: 3, 0.12, 0.33; 0.2: 1, 0.20, 1.00; 0.3: 1, 0.32, 1.00; 0.6: 1, 0.62, 1.00; 0.9: 5, 0.98, 1.00 | 0.00/0.00/0.18/0.29 | 0.10 |
| E.E2:ultra (14 cases) | 0.1: 2, 0.19, 1.00; 0.2: 2, 0.24, 0.50; 0.3: 4, 0.35, 0.75; 0.5: 1, 0.54, 0.00; 0.6: 1, 0.65, 0.00; 0.9: 4, 0.97, 1.00 | 0.00/0.43/0.36/0.29 | 0.23 |

### held_out: B (with the matched passed run) minus A, on the cases B has

| Pair | Cases | Tasks | recall@1 difference | recall@3 difference |
|---|---|---|---|---|

### The main comparison, written down before held-out (held-out): 14 cases, 4 tasks (88, 91, 93, 94)

Small: a range drawn from 4 tasks is rough and too narrow. Each case counts once (its seeds averaged).

E.E1:jev against C.C1:jev, recall@1; a real gain needs at least +0.20 and a range above 0 (main_comparison.json, sha 19d3e0f882bc).

Difference -0.26 [-0.57, +0.05] on 14 of 16 cases: **no real gain shown**.
