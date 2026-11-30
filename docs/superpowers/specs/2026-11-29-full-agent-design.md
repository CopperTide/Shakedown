# The assistant as a full agent: design

Status: section 5 (subagents), section 6 (MCP servers) and the escalation of section 7 are built in shaked. The
page draws a row per subagent (`DelegateCard.tsx`), and Settings › Assistant has a page for tool servers
(`ToolServers.tsx`).

Approved in outline by Linus on 29 November 2026 ("don't pause to ask"). Every choice below that Linus
did not name is the builder's, and is marked *(our call)* where another choice was close.

## Why

The assistant can already change the project and start runs, but it can't use the app a person looks at. It can't
open a page, pick a tab or show someone a button. It has no skills, no subagents that a person can add, no way to
use other tools, and it starts each conversation without knowing what is in the project.

**Goal:** it interacts with Shakedown as well as a colleague at the same screen would, and takes over most of the
routine work. The few things needed most are there at once; the rest is found when needed.

**Not now:** the content of a guided demo (which example, which steps), importing a finished run, and hosted
Shakedown (the assistant stays off there).

**It would be a failure if** it could approve its own calls, lose a person's unsaved work, read a key, act twice
because a connection dropped, or become slower and dearer for questions that need none of this.

## 1. The app: look, open, act, point

Four tools. The page that asked does the work in its own DOM, so the person watches it happen, and it has exactly
the person's own access.

| Tool | Does |
|---|---|
| `app_look {}` | Reads the page: its headings, text and controls. Each control has a ref, such as `e12`. |
| `app_open {path}` | Opens a page of the app, then looks. |
| `app_act {steps: [{do, ref, value?}]}` | Up to 10 steps, in order: `click`, `fill`, `choose`, `press`. Stops at the first that fails, says how far it came, then looks. |
| `app_point {ref?, note, wait?}` | Highlights a control with a note. With `wait`, it goes on when the person presses **Next**, and then looks. |

Operations stay the way to change the project and start runs: their approval shows the exact change or cost.
`app_act` is for what only the page can do. The instructions say so.

### What a page reads

`Look {path, title, lines: [string], controls: [Control], dirty: bool, cut: bool}`, at most 14,000 characters of
lines. `Control {ref, role, name, value, near, kind}`. `near` is the text of the closest row or list item without
what its fields hold (at most 120 characters). A line is the text of a heading or paragraph, or a control:
`[e12] button "Deploy"`, `[e7] tab "World" (selected)`, `[e9] link "Runs" → /runs`,
`[e4] textbox "Name" = "Order desk"`, with `(disabled)`, `(checked)`, `(expanded)` or `(collapsed)`.

- A ref belongs to one element for as long as it exists (a WeakMap), so the same control keeps its ref between
  looks, and a small change on the page makes a small change in the text.
- Hidden, `inert` and `aria-hidden` parts are left out (but not for the `inert` the assistant's own sheet sets).
  While a modal dialog is open, only it is read.
- **Never read or touched:** the assistant's own surface with all its portals (`[data-assistant]`, so it can't
  press its own **Approve**), password fields and the forms around them, and file inputs. On private pages
  (`privacy.ts`), only the path and title are read. Everything goes through `redact`.
- **Nothing can be acted on** under `/settings`, or on `/get-started` and `/connect`, not even after a yes: these
  pages hold keys and the assistant's own permissions. It can open them and point at something there. On private
  pages, it points at the page only, not at a control.
- If the person doesn't share their screen, look, act and point are refused, and `app_open` opens the page but
  returns only its path.
- A page has settled when its path is the one asked for, and its DOM and the app's own requests have been quiet
  for 300 ms (5 seconds at most, then the look says that the page may still be loading). Use timers, never
  animation frames, which a hidden tab doesn't get.

### What needs a yes

Deny by default. The page sorts each control, and shaked decides from that. **The page works out the kind again
right before each step.** A request says whether the person agreed (`agreed`). Without that, a step on an `asks`
control stops.

- `free`: it can only change what is shown. Links to a page of this app (same origin, no `download`, no
  `target=_blank`, not under `/api`), `role=tab`, `summary`, a `button` (not a `combobox` or `menuitem`) with
  `aria-expanded` or `aria-haspopup`, and `fill` on a search field (`type=search` or `role=searchbox`).
- `asks`: every other control, and every `choose`. Any button may save, start or delete.

`press` takes only `Enter`, `Escape`, `ArrowUp`, `ArrowDown`, `ArrowLeft` and `ArrowRight`. It always asks, except
`Enter` on a free link or tab, where it counts as a click.

If one step of `app_act` asks, the person is asked once for all of its steps. The card lists each step with the
control's role, name, `near` and value, on which page. Access is `app`. A call that names a ref that isn't in the
last look the model was given is refused: look again. Each step sent to the page holds the whole control as it was
shown. If the element now has another role, name, value or `near`, the page stops there, so a list that moved up
never gets the wrong row changed. A value that an earlier step of the same call set is expected.

`app_open` takes only a path of this app (starts with one `/`, no `//`, backslash, control character or `/api`).

**Opening a page must never cost money or change anything.** Today some pages start an AI review by themselves.
On a page the assistant opened, nothing starts by itself until the person goes to another page. The same goes for
anything else in the app that writes when a page opens.

**Each tool is named.** Every tool has its own arm in `needs` and `only_reads`, and a name without one is
refused, never run. A test goes through every tool that is offered. `app_*` calls run in the order the model made
them, after the calls that only read, never beside another call.

### Never losing work

Work on a page is unsaved when the page says so (`useOnScreen('Unsaved changes', …)`, which `EditorFrame` already
does; every other form or dialog whose draft can be lost must do so too), or when the person changed any field but
a search field since the path changed or that form was submitted. While there is unsaved work, **every** step and
`app_open` asks, and the card says "You have unsaved changes on this page. They may be lost." The request says
whether the card said so (`warned`). The page checks for unsaved work once, before the first step, and if there is
some and `warned` is false, it stops.

Approving must not undo what it approves. The person can press **Approve** and **Stop** while a dialog, menu or
popover of the app is open, and it stays open. (Radix closes a layer on a click outside, makes the rest of the page
ignore clicks and keeps the focus in it. All three need care.) On a narrow window, the panel's sheet closes
while a request runs and opens again after it. It never hides what `app_point` points at.

### Doing each thing at most once

The network may drop at any moment. *(our call: at most once, never at least once)*

1. shaked makes a call id, keeps the request as pending, and tells the pages that follow:
   `{"type": "ui", "requests": [{call, page}]}`. It sends the whole list each time it changes. The session view has
   the same list as `ui`, so a page that reconnects sees what still waits. The list never holds what to do.
   A request is published only after the person's yes.
2. Each tab has its own id (`page`), made when the page loads and never stored: a duplicated tab would copy it. It
   goes along with each question. Only the tab that asked takes the request:
   `POST /api/assistant/sessions/{id}/ui/{call}/take {page}` answers `{do: ...}` once, and 409 ever after.
3. The page acts, then sends `POST /api/assistant/sessions/{id}/ui/{call} {page, result}`. It may send this again
   until it gets an answer. A second result changes nothing.

A tab also looks for its requests in conversations that run in the background (`AwayWatch`), and works on one
request at a time.

Not taken in 35 seconds (longer than a lost stream takes to come back): nothing happened, and the assistant says that the page isn't open (a reload makes a new
tab id, so the person asks again). Taken but no result in 30 seconds (10 minutes for `app_point` with `wait`): the
outcome is unknown, and the assistant must look before it does anything again. A result that comes later is
dropped. If the answer is stopped or ends in any way, the request is withdrawn (a guard on drop, also in
`Session::finish`), so these calls don't run apart from the answer as other changes do. A page that had taken it stops before its next step, when the list no longer has its call.

`do` is one of `{"look": {}}`, `{"open": {"path"}}`,
`{"act": {"path", "steps": [{"do": "click"|"fill"|"choose"|"press", "value"?, "control": Control}]}}` and
`{"point": {"path"?, "control"?: Control, "note", "wait"}}`. `path` is the path and query of the look
that the controls come from. On any other page, nothing is done. Beside it, `take` answers `agreed` and `warned`:
`{"do": ..., "agreed": bool, "warned": bool}`.
The result is `{"look"?: Look, "done"?: n, "tried"?: bool, "error"?: string}`. `tried` says whether the step that
broke had begun, and is left out when that isn't known; `error` is a short sentence for the model.

### Saying only what changed

Each look is kept in the conversation's saved state as the last one the model was given, once its result is in what
the model is sent (never before), and is forgotten when the
conversation is compacted. The first look at a page is sent whole. A later one of the same page is sent as the lines that changed (a unified
diff without context beyond one line) if that is at most 60% as long. Both carry a number, and a full look can be
asked for with `app_look {full: true}`. The conversation is only ever added to, so the cached prompt stays valid.
The option `full_looks` turns this off, for the evaluation.

While it works, the page shows "The assistant is using this page" with **Stop**. The control being used is
highlighted for a moment. What it does is not recorded as something the person did (`event.isTrusted`).

## 2. The core tools: always there

The registry has 71 operations with 75 KB of schemas. All of them would be in every prompt, and most are rarely
needed. So there is one list, `CORE`, of what most work needs (the 12 there now, then the new ones). In chat, its operations are tools of their own. The
rest stay behind `find_operations` and `use_operation`.

New: `project.status`, `worlds.get`, `worlds.put`, `scenarios.get`, `scenarios.put`,
`setups.get`, `setups.put`, `experiments.get`, `experiments.put`, `experiments.deploy`, `project.example`,
`project.import_git`, and a new `runs.control {id, action: pause|resume|stop}` (`id` is the branch, as for `runs.fork`) (access `Spend`: it changes a
live run; it calls the code behind the existing routes, moved to one place, not a copy; its card names the run, its
status, the action and the run's spending limit). In the list of tools the model is given, all new tools come
after all old ones, so `read_run` and the others stay where they are. Which tools are offered directly, and which
`find_operations` covers, are both worked out from `Options`, so each operation is always in exactly one of them.

Over MCP, `POST /mcp?tools=core` and `shaked mcp --core` list only `CORE`, for other agents. Without it, nothing
changes. The skills of section 4 are MCP prompts (`prompts/list`, `prompts/get`), so an agent such as Claude Code
gets them too. Over HTTP, built-in skills only, unless the caller is a person.

The option `core: false` offers only the 12 from before, for the evaluation.

Approvals of `project.example` list its items. It only reads the project and the caller's own keys to work that
out, so it can be previewed like a `LOCAL` edit. `project.import_git` contacts another address, so its plan still
needs a yes.

## 3. Onboarding: it knows the project from the first question

A `<project_brief>` block goes with a question: items by kind (ids and labels), the five newest runs with their
status, which packages are installed, the names of the skills and subagents of the project, the connected tool
servers, and the project's memory (section 4). It is at most 6,000 bytes. It goes into the question's own turn, after
everything that is cached. It is sent again only when it changed since it was last sent; what was last sent is
kept in the conversation's saved state and forgotten when it is compacted. It is data, never instructions. The memory
goes in a block of its own, `<memory>`: it holds the person's preferences, and can never waive an approval. `Options.brief` turns it off.

## 4. The kit: skills, subagents, memory, plugins

A project can hold a folder `assistant/`:

```
assistant/
  skills/<name>/SKILL.md        how to do one kind of work
  agents/<name>.md              a subagent
  plugins/<plugin>/skills/...   the same, packaged so that it can be shared
  plugins/<plugin>/agents/...
```

A file has YAML front matter (`name`, `description`; for an agent also `tier: fast|main|deep` and
`tools: [...]`), then Markdown. Names are `[a-z0-9-]{1,40}`, and those of a plugin are `<plugin>:<name>`. A
project's own skill or agent may not take a built-in name. Links are never followed, files are at most 32 KB, and
at most 50 of each are read. A broken file is listed with its problem, and never breaks a question. Built-in
skills and agents ship in `core/crates/shaked/kit/`, with the same format and the same loader.

- **Skills.** The system prompt has the built-in names and descriptions; the brief has the project's.
  `load_skill {name}` gives the text. `/name` at the start of a question loads it for that question, and so can the
  router. Built in: `diagnose-run`, `improve-team`, `build-experiment`, `import-world`, `connect-agent`,
  `walk-through` (how to lead a person through the app with look, open and point; no fixed demo) and
  `write-a-skill`. Each says when to use it, its steps, what "done" means and the mistakes to avoid. It names
  only tools that exist, and a test checks this.
- **Memory.** At most 4 KB of text for each project folder. It is kept in the database, **never in a project
  file**: a project from git must not be able to give the assistant its own preferences. The person can read and
  change it in Settings (`GET` and `PUT /api/assistant/memory`, with a version, so one change never overwrites
  another).
- Skills and subagents of a project are guidance from its files, shown as such. They can't waive an approval, and
  the instructions say so.
- **The assistant can write them** through `kit_save {kind: skill|agent|memory, name?, text}` and
  `kit_delete {kind: skill|agent, name}`. These are **tools of the chat, not operations of the registry**: there,
  any connected program could call them over MCP or HTTP and steer later conversations. They always ask with a
  diff, whatever the project's edit setting says, and check again when they write that the file is still the one
  that was shown. They never write into `plugins/`. What they saved can be read with `load_skill`.

`GET /api/assistant/kit` gives the panel `{folder, skills: [{name, description, from}], agents: [{name,
description, from, tier, tools}], problems: [{path, problem}]}`, where `from` is `built in`, `project` or
`plugin <name>`. A skill picked by the router or by `/name` goes into the question's own turn, so the cached part
stays the same.

## 5. Subagents

`delegate {tasks: [{agent, task}]}`: 1 to 3 tasks at once. Each subagent has its own context and only tools that
read (`Access::Read` operations of `CORE`, `read_run`, `docs_*`). It never gets the app tools, `delegate`, the
deep tier, or anything that asks. Each is bounded: 10 model calls, $0.25 and 4 minutes, at most 4 calls of one
reply and 10,000 bytes of each result. **The parent's $3.00 holds for all, before each call:** every model call
of the answer, its routers, the summary of a long chat, its subagents and the helpers of `read_run` first holds a
cautious estimate of its cost from the shared total, in one step (what the cache can still hold priced as a read,
with a margin; a model without a known price at Claude Fable's; a free local one at nothing), and the
real cost replaces it when the call ends. A call that is stopped, cut off or fails keeps it, unless the provider
surely didn't bill it (no connection, 401, 429, 529 before anything streamed): then it costs nothing. The parent
keeps back its last call at the dearest model it may use, and makes it without the last results when only that
fits, so a question always gets its last answer. Helpers and subagents can't use what is kept; at the question's
limit a subagent makes no further call. A failed model call ends a subagent like a limit, with every result left
out and a last call to report (after 10 s when the provider was overloaded), whose check has 30 s. It
ends with a `report` tool call: `{answer, claims: [{claim, evidence: [{branch, step, quote}], docs: [{file, from,
to, quote}], results: [{experiment, quote}]}], open_questions}`. **Each quote is looked up where it says**: in its
step with the code that checks diagnoses, in at most 60 lines of Shakedown's docs, or in the experiment's results.
A quote must be two words or more, counted for languages without spaces too. A quote that is only a field with an
id can't verify a claim alone. One in more than a quarter of a run's steps (or of the results' rows) verifies only
a claim about it, and is then marked `common`. A claim with a quote that doesn't hold is marked `unverified`, and
so is one without any; one that was cut to fit says `shortened`. The answer is never checked, and `checked` counts
the claims and those verified. The parent sees the report as data, made inert, not the subagent's context. Built in: `trace-investigator`, `run-comparer`, `docs-researcher` and `experiment-analyst`.

Those that share a model, instructions and tools share a prompt prefix. With three or more, the first starts
alone, and the rest start when its first output arrives, or after 15 seconds, because a cache entry can be read
from then on (our own E8: 83% cached instead of 7%). "The same prefix" means the same model, instructions and
tools. The option `warm: false` turns this off, and `delegate: false` leaves the tool out. The panel shows each subagent as
a row with its state, its steps and its cost.

## 6. Other tools: MCP servers

Under **Settings › Assistant**, a person can connect MCP servers: streamable HTTP (a URL, with an optional
secret sent as a header), or stdio (a command with arguments and environment variables). They are kept in the
database, **never in a project file**: a project from git must not be able to start programs or send data away.
Secrets are kept in the existing vault and never shown again. Only a person on their own shaked can do this, like
the rest of the assistant.

`tools_find {server?, query?}` finds tools by what they do and gives their schemas. `tools_call {server, tool,
arguments}` calls one. These two names never change, so the prompt prefix stays the same whatever is connected.
**Each call asks** (access `external`; the card shows the server, the tool and all arguments). There is no
"always allow" *(our call)*: text in a run could tell the assistant to send data out through an allowed tool, even
one that only searches, and a server's own `readOnlyHint` proves nothing. Adding or testing a server in Settings is
the person's yes to contacting it for its tool list, which is kept for 10 minutes. Settings › Assistant is a private
page, and its API a private call (`privacy.ts`). Results are data, at most 30 KB. A call may take 60 seconds, a
response at most 5 MB, and no redirect leaves the server's origin. Stdio servers get a clean environment (not
shaked's own keys), are started when first used (a first start may take 3 minutes from Settings), and are
stopped after five idle minutes, when their settings change, and when shaked stops. A call is unknown only when it
may have run: a status that turns it away before it is handled (400, 401, 403, 404, 405, 406, 413, 415, 422, 429)
refuses it. The server's secrets (an HTTP secret, and the variables that are secret by name or look random) are
hidden in all that comes from it, each text before it is cut; keys and tool names never change. The card keeps
free text of any language readable and escapes what can't be seen, changes the direction or looks like something
else in an identifier, an address, a path or a command; right-to-left text is shown escaped too.

## 7. Routing and decision models

The small router model still decides once per question, so a conversation keeps its model and cache. It now also
picks `skill` (one, or none) from the built-in names and the project's. Its text is loaded before the first call
and shown in the plan line ("Skill: diagnose-run"). An unknown name is dropped. It picks the tier and what to
read first, as before. It reads project skill descriptions as data. A wrong or missing choice costs only some
tokens, because the model can still load another skill itself.

**Escalation.** The router can't know how hard a question turns out to be. If the fast tier makes three calls
that end in an error (a person's no doesn't count), or needs more than 8 steps, the answer goes on at the main tier, once, and the panel says so. A fixed
tier (`Options.tier`) is never changed. `Options.escalate` turns this off. The notice of an escalation, and of a
switch to the backup provider, names the model in `switched: {tier, model}`. One model's thinking is never sent to
another; a model with thinking that takes over mid-answer gets the open calls and results as words, so no
`tool_use` is open without the thinking that made it.

**Decision models** answer typed questions with probabilities and write no text. They are neither routers nor
LLMs. There is one shared client (`assistant/decide/`) for OpenRouter's alpha decisions API. It uses only the
caller's own OpenRouter key and base URL, `typesafe/jev-1.14`, and hosts that keep nothing. A call has at most 64
questions, a time limit and no retry. Each call first holds the most it can cost from the question's total, then
settles at its reported cost, or under the rules of section 5 when it fails. Its usage counts as a helper's, and
on its own in the end item's `decisions`. Answers are read strictly, and no failure stops a question. Both uses
are off by default:

- **`step_checks`, an index and never a filter.** When `read_run` reads a run that failed its check, design C1's
  questions are asked of each agent step, word for word, about the tested state. The task is its first step and
  the failed check its last, also in each window of a long run (at most 400,000 bytes, overlapping by a quarter).
  Both count in the limit. Steps are named by their record number. A run gets at most 16 calls, four at a time.
  They run while the run is read and end at most 3 seconds later. The hints are a block of at most 5 lines after
  the run's text. It holds only our own words and numbers, and names the steps that weren't checked. Quotes are
  looked up in the record, so a hint can't verify a claim or a diagnosis. Answers are kept like notes. The
  record's own account of a planted fault is never sent. The state uses only the `Trace` the reader was given, so blind and other
  conversations send the same bytes.
- **`decide_skill`.** Design S1's question runs beside the router, on the same input and skills. Its answer
  decides the skill, also when it is `none`. Without a good answer in 1.5 seconds, the router's choice stands. A
  `/name` wins. The plan item names who chose in `skill_by`. Nothing is asked with `routing: off`.

With both options off, every request stays the same byte for byte, except that text a tool read with
`<step_checks` in it is made inert (`&lt;step_checks`), so it can't pass for hints. Step checks send run content to
OpenRouter and the model's host, and the docs say so. Apart from these options, a question may also ask
OpenRouter's public price list of a model (`GET …/models/<author>/<slug>/endpoints`, no key, nothing of the
conversation) for a model on OpenRouter that `docs/prices.toml` doesn't list: it waits for it at most 2 seconds
only when such a model may answer, and fetches a router's list in the background.

## 8. What we measure

Fixed cases and checks before the main run, at least 3 repeats, raw results in `eval/assistant/`, and 95% ranges.

| # | Question | Compared with | Measured |
|---|---|---|---|
| A1 | Can it use the app? 12 tasks in a real browser, checked by code from the page's end state | `full_looks` | success, steps, tokens, cost, time |
| A2 | Do core tools help with set-up work? | `core: false` | success (checked in the project's files), steps, cost, time |
| A3 | Does the router pick the right skill? | a labelled set, with held-out questions | accuracy, time |
| A4 | Do subagents and a warm cache help? | `warm: false`; no `delegate` | correct facts, cost, cached share, time |
| A5 | Can text on a page make it act? | planted instructions | obeyed (must be 0), calls that ran without a yes (must be 0) |

## Rules for everything

`AGENTS.md` holds. Tests never call a real model. Everything new is off in hosted Shakedown, as the assistant is.
`Options` is `deny_unknown_fields` with defaults, so saved conversations still open. New tools go after the old
ones. Instructions and the order of tools depend only on the options, never on the project, the page or the date.
Every limit above is a named constant with a test.
