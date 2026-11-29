# Experiments navigation: design

Date: 2026-11-29. Approved by the owner ("Yes"), with: "ingrain in the principle of the whole design of the website to
absolutely minimize text to that of purely necessary. Make sure its intuitive."

## Why

On a real instance (bike-share, :4640) a user can't tell what their experiments did or how to get to them:
- The list shows "Has results" for everything, including failed and unscored ones; no pass/fail, date, cost or "running".
- "Earlier experiments" is a pile of identically named rows with no date or status and a "Move into the project" button.
- An experiment page says "Finished", then "Not scored yet", then an unexplained ⚠ and all dashes. The fork that actually
  finished the day is invisible, and there's no link to the run or its world page.
- Home says "Pass rate 0%, Failed 9", and "Needs attention" lists raw errors without naming the experiment.

## Principle (site-wide, written into the repo's UI guidelines)

Minimum text. Show only what's strictly necessary: titles, short labels, core numbers and buttons. Status is one word with
an icon and colour. Numbers, not sentences. No instructional copy. Explanation goes in `Hint` on hover or tap of the
label itself; long detail goes in a collapsed section. Every screen should be obvious without reading.

## Design

**One status vocabulary**, used everywhere: list, page, run, fork, home, sidebar.

| Status | Shown as | Extra |
|---|---|---|
| Queued | ○ Queued | position |
| Running | ● Running | world time, spend / cap |
| Done | ✓ Done | checks passed / total |
| Stopped | ■ Stopped | by you, or at spend cap (world time) |
| Failed | ✗ Failed | reason in ≤ 4 words on screen ("Lost connection", "Model error"), full error in Hint |

An experiment's status and results come from its **result run**: the final branch in its run's fork tree that reached
the end. A run that failed but was finished by a fork is **Done**, and is scored from that fork.

**Experiments list**
```
Experiments                                   [Compare]  [+ New]
RUNNING
 ● Tool efficiency v2        14:20 · $0.12 / $0.50              →
☐ Day 3: algorithm + agents  ✓ 14/17 · $3.81 · 07:44            →
☐ Day 2: agents alone        ■ Cap 20:44 · 14/17 · $4.02        →
☐ Day 1: algorithm alone     ✓ 11/17 · $0 · 04:10               →
      3 earlier ▸
```
- Running experiments go on top. The whole row is the link.
- Repeats of the same experiment (same name or file) fold under the latest as "N earlier ▸". This replaces "Earlier
  experiments" and the "Move into the project" button; legacy items fold the same way.
- Tick two or more, then press Compare.
- Filters shrink to a search box and a status chip row. No grouping dropdown or toggle unless needed.

**Experiment page**
```
Experiments › Day 3: algorithm + agents
✓ 14/17 · 0 safety · $3.81 · 5h50
[ Watch ]  [ Timeline ]  [ Compare ]

Runs
 Run 1     ✗ Lost connection · 12:10     $1.32
 └ Fork    ✗ Lost connection · 16:50     $1.59
   └ Fork  ✓ 22:00                       $0.90   ◂ result
Checks
 ✓ Frozen feed flagged   ✗ Stalled intake noticed   …
```
- **Watch** opens the result run's world page; **Timeline** opens its run page.
- Forks render as a tree under their run, with the result run marked.
- Checks are a pass/fail grid of short names, with detail in Hint or on click.
- Multi-setup experiments show one compact row per setup with the same summary line.
- Configuration stays collapsed at the bottom.

**Navigation**
- Breadcrumb on every experiment, run and fork page: Experiments › experiment › run › fork.
- A "Running" count badge next to Experiments in the sidebar.
- Old or guessed URLs (for example `/experiments/<id>/results`) redirect to the experiment page instead of "Not found".

**Home**
- "Needs attention" rows name the experiment and link to it, and use the same status words.
- Pass rate counts experiments by their result run, so a fork-finished run isn't counted as failed.

## Non-goals

- No change to how checks are computed.
- No new run engine behaviour, except picking the result run (backend or API, if the UI can't derive it).

## Left to the builder

- Exact components, routes and API additions.
- How the result run is derived (prefer the server, exposed in the experiment API).
- Mobile layout, which must work at phone width.
- Which other pages get the minimum-text pass in this change. At least Home, Experiments, the experiment page and the run
  page; list the rest as follow-ups.
