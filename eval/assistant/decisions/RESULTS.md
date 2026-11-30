# Decision models as an index of failed runs: results (30 Nov 2026)

The step experiment cost $1.17 of the $5 limit. PLAN.md says what was decided before the results, and what
went wrong. `python3 report.py` prints all the tables. Held-out is 15 cases from only 4 tasks, and
8 of the 15 are lost writes. All faults were planted by us, and all runs are short (about 5,000 to
20,000 tokens).

## The one test that was written down first

**No real gain was shown.** Jev with questions about every agent step (C1) had a right step in
its top 3 in 0.91 of the cases. The rule "the last write first" had one in 0.80. The difference is
+0.11 [-0.06, +0.27]. We had asked for +0.20 and a range above 0. With so few cases, this doesn't
show that the two are equal either.

## Description only (held-out, no tests; 95% ranges draw 4 tasks and are too narrow)

| Method | recall@1 | recall@3 | $ per trace | s per trace |
|---|---|---|---|---|
| C1, Jev (3 seeds) | 0.73 [0.57, 0.89] | 0.91 [0.85, 1.00] | 0.0003 | 0.22 |
| C1, Perplexity v1.2 (1 seed) | 0.67 [0.33, 0.91] | 0.93 [0.86, 1.00] | 0.0001 | 0.63 |
| C1, d1.2-ultra (1 seed) | 0.73 [0.60, 0.91] | 0.87 [0.71, 1.00] | 0.0003 | 0.39 |
| C1, GPT-6 Luna Decisions (1 seed) | 0.13 | 0.27 | 0.0011 | 0.44 |
| A2, Perplexity v1.2 (1 seed) | 0.73 [0.47, 1.00] | 0.80 [0.67, 1.00] | 0.0001 | 0.62 |
| `gpt-oss-120b`, generative (3 seeds) | 0.24 [0.00, 0.47] | 0.38 [0.17, 0.57] | 0.0021 | 0.97 |
| Cascade: Jev A2, then Sonnet 5.5 on 5 steps (1 seed) | 0.33 [0.17, 0.44] | 0.53 [0.22, 0.67] | 0.0115 | 7.70 |
| Rule: last write first (no model) | 0.67 [0.27, 1.00] | 0.80 [0.67, 1.00] | 0 | 0 |
| Our assistant's saved answers (3 repeats) | 0.84 [0.71, 1.00] | names one step | 0.0463 | 17.4 |

- The assistant's row isn't a matched comparison. It read the run through its tools, and its
  answers come from two builds (`main` and `fresh`).
- `gpt-oss-120b` got one prompt with design A's question, not C's questions about each step. Part
  of the gap may come from the question and not from the kind of model.
- **The cascade (H4) failed.** Reading only the screen's top 5 steps threw away what the main
  model needed. An index should say where to look first. It shouldn't hide the other steps.

## By kind of fault (not planned; some kinds have 1 case)

| Fault (cases) | C1 Jev @1/@3 | Rule: last write @1/@3 | Assistant @1 |
|---|---|---|---|
| Lost write (8) | 0.88 / 1.00 | 0.75 / 1.00 | 0.96 |
| Gives up early (4) | 0.50 / 0.92 | 1.00 / 1.00 | 1.00 |
| Wrong item in a handoff (1) | 1.00 / 1.00 | 0.00 / 0.00 | 1.00 |
| Read timeout (1) | 1.00 / 1.00 | 0.00 / 0.00 | 0.00 |
| Stale order status (1) | 0.00 / 0.00 | 0.00 / 0.00 | 0.00 |

The rule does well because most of our faults sit at a write. It finds none of the other three.
The questions find two of them. Three cases prove nothing, but they say what to test next: more
faults that aren't at a write.

## Many questions in one call (H6)

One retail trace. Calls were made one after another. "One call" is a single measurement.

| Model | 64 questions in one call | 64 calls, in a row | Same side of 0.5 |
|---|---|---|---|
| Jev 1.14 | 0.20 s, $0.0005 | 15.4 s, $0.0219 | 64 of 64 |
| Gemini Decision 1 | 0.42 s, $0.0014 | 21.2 s, $0.0541 | 64 of 64 |
| Perplexity v1.2 | 0.93 s, $0.0002 | 42.9 s, $0.0104 | 63 of 64 |

For all three, 64 questions took about as long as one. The trace is sent and paid for once. Calls
made side by side would take less time than in a row, but would cost the same.

**Caching:** one long trace (about 34,000 tokens) was asked 5 times with other questions. No
model reported cached tokens, and neither time nor price fell. H6's cache part isn't supported.
That could mean that they don't cache, or that they don't report it.

## A second use: choosing the skill (`skill_decide.py`, its own file and limits)

**No real gain was shown.** On the 41 held-out questions, Jev with one choice question was right
37 times (0.77 to 0.96) and the router (`gpt-oss-120b`) 32 times (0.63 to 0.88). They differed on
9 questions: only Jev was right on 7, only the router on 2. The exact sign test gives p = 0.18.

Description only:

- Jev needed 0.16 s (median) and $0.00004 a question. The router needed 0.48 s. Its cost wasn't
  in this table because its saved rows don't give it on its own.
- The router's call also picks the tier and what to read first. Jev only picked the skill.
- The 25 answers with a probability of 0.95 or more were all right, and so were 12 of the other 16.
  I looked at this after the result, so any threshold needs new questions.
- The router also had the screen's text, and Jev had only the page's path.
- One model wrote the questions and the labels, and nobody else checked them.

## What was decided from this

1. Build the step questions (C1) into the assistant as an **index**: hints about where to look
   first, with probabilities. The assistant still reads the record, and its evidence is still
   checked. Nothing is hidden (the cascade showed why).
2. Whether the index helps the assistant isn't known. It needs its own test: the assistant with
   and without it, on new cases that include more faults away from a write.
3. The passed and failed comparison (B, H2) is still untested. It needs passed runs from the start.
