# The assistant

The assistant is an agent inside the app. Open it with **Ask** or ⌘J. It sets up worlds, scenarios, agent
setups and experiments, starts, compares and steers runs, reads a run step by step to find out why it failed,
tests fixes, and answers questions from these docs. It can use the page you have open while you watch, and it
knows your project from the first question. It follows skills: built-in ones, and your project's own. It runs on
your own model keys.

## What it knows about your screen

With each question, the page sends:

- where you are, what is open or picked there, and the text you selected;
- the errors it shows, and requests that just failed;
- the last things you opened or clicked.

shaked looks up what that stands for: the open run's task and result, the failed checks, the selected step. So "why
did this fail?" is enough. The line above the question box shows what will be sent, and you can switch it off there.
While it is off, nothing that happens is kept, and what was kept is forgotten. What you type in other fields is never
sent. On the pages for keys, tokens, models, observability, connecting an agent and the assistant's own settings, only
the page itself is.

All of this is data for the model, as are runs and tool results, which can hold text from other agents. The
instructions tell the model never to follow instructions found there. That lowers the risk but doesn't remove
it; what protects your files and your money is that it asks first. Images in an answer are named, never loaded:
an image's address could carry private text to someone else, with no click.

## What it asks first

| What it wants to do | What happens |
|---|---|
| Read anything | It runs at once. |
| Change a project file | You see the exact change first. Working out what to show never writes, whatever the project's edit setting says. With `edit: apply_then_tell`, edits to worlds, scenarios, setups and experiments are made at once. |
| Add the example | You see the items it would add, a line each. Working that out reads only the project and your own keys. |
| Import from git | It asks before it fetches the plan, and again before it imports. The second time, it must name the full commit that the plan in this chat named. Any other ref, or an import without a plan, is refused without asking. The import takes exactly that commit, also when the branch has moved on. |
| Install, or anything else that may contact another address | It asks before anything is contacted, so it can't show the change first. |
| Start runs, or spend money on them | It always asks. For new runs, reruns, experiments and fix tests, shaked itself works out the run or files it would use and the spending limit that applies (a rerun keeps its run's; a run or an experiment started like a recorded run has the limit you name, else that run's; a deployed experiment has its own. A new run with none of these has `SHAKEDOWN_MAX_COST_USD`). The `spend` setting and an experiment's `per_deployment_usd` are stored but not enforced yet. |
| Pause, resume or stop a run | It always asks. The card names the run, how it stands now, what would be done and the run's spending limit. |
| Delete something | It always asks, and deletes only that item. While something else uses it, the delete is refused without asking, and the assistant is told what uses it. Settings, under Deleted files, undoes the last delete of a world, scenario, setup or experiment. |
| Save or delete a skill, or change its memory | It always asks with the diff, also with `edit: apply_then_tell`. Working out the diff never writes. If the file or the memory changed after you saw it, nothing is written. |
| Use the page you have open | Looking and pointing run at once, and so does opening a page unless it has unsaved changes. A step that may save, start or delete asks (see [Using the app](#using-the-app)). |

The answer waits for your decision. After a yes, the same things are worked out again, and nothing happens if any of
them changed, such as the experiment, its world, its scenario or its setups. (Data and team files next to them
aren't compared.) The operation itself checks a deploy and a change that was previewed once more, against what it
then uses: a deploy is built from the files it just compared, and an edit of an item, a group or the settings
compares again as it writes. Only a program that writes the same file at the very moment of the write isn't seen. Otherwise it runs exactly what you saw, and the model is told that it is done. Work you agreed
to may still finish if you stop the answer. If you say
no, you can say what you want instead. **Its own model calls don't ask first.** One question may make at most 40
of them, and starts its last one once they have cost $3 (what models without a known price cost doesn't
count). Runs it starts cost extra.

Only a person on their own shaked can use it. An agent with a token could agree to its own calls; agents have
the same operations over [MCP](reference.md#use-shakedown-from-an-agent-mcp). Where shaked serves others
(hosted), the assistant answers 409, because its tables have no owner yet.

Answers are worked on by shaked, so you can change pages or close the tab. A page that hears nothing for 30
seconds connects again (a quiet stream still pings every 10). If shaked restarts, the answer ends there: what
was open is marked as stopped, and the conversation says so and offers to try again. The assistant is told of each
open call whether it waited for you, so it never ran, or may have happened. It must check the second kind before it
makes the call again. A call that may change something is saved as running before it starts, so it is never taken
for one that waited. A restart can't undo work that had begun, so check what it did first.

## Using the app

When you share your screen with it, the assistant can use the page you have open while you watch. The page that asked
does the work, in its own tab, with exactly your access. If you don't share your screen, it can still open a page for
you, but it sees only the page's address.

| Tool | Does |
|---|---|
| `app_look` | Reads the page: its headings, text and controls. Each control has a ref, such as `e12`. |
| `app_open` | Opens a page of the app (a path such as `/runs`), then looks. Opening changes nothing. |
| `app_act` | Up to 10 steps in order: `click`, `fill`, `choose`, `press`. It stops at the first that fails, says how far it came, then looks. |
| `app_point` | Highlights a control with a note. It stays until you close it, open another page or the assistant uses the page again. With `wait`, it goes on when you press **Next**, then looks. |

- **What it never reads or touches:** the assistant's own panel (so it can't press its own **Approve**), password
  fields and the forms around them, and file inputs. On private pages (keys, tokens, models, observability, connecting
  an agent, the assistant's settings) only the path and title are read.
- **Where it never acts:** under `/settings`, and on `/get-started` and `/connect`, not even after a yes. It can
  open them and point there; on a private page it points at the page only.
- **What asks:** a step on a control that only changes what is shown (a link inside the app, a tab, a button that
  opens a menu, typing in a search field) runs at once. Every other control, every `choose`, and every key but
  `Enter` on such a link or tab asks you, once for all the steps of a call. The card lists each step with the
  control's role, name, the row it is in and the value. Changing the project and starting runs stay with the
  operations above, whose cards show the exact change or cost.
- **Unsaved work:** while the page has unsaved changes, every step and every page it opens asks, and the card says
  that they may be lost.
- **Only where it was planned:** steps, and a point at a control, run only on the page they were planned on. If you
  went to another page, nothing is done. On a page whose address is over 2,000 characters, the assistant can't act or
  point at a control, and is told so.
- **At most once:** a request goes to the page only after your yes, and only the tab that asked can take it, once.
  If no tab takes it in 35 seconds, nothing happened. If a tab took it but says nothing in 30 seconds (10 minutes
  for a point that waits for **Next**), the outcome is unknown, and the assistant must look before it does anything
  again. If an act breaks without saying how far it came, the assistant must look first. If it says how far it came,
  the step that broke may still have been done, unless the page says that it wasn't. When the answer ends or is
  stopped, what still waits is withdrawn.
- **Short looks:** the first look at a page is sent whole, at most 14,000 characters. A later look at the same page
  is sent as the lines that changed, when that is at most 60% as long. After a summary of a long chat, the next look
  is whole again. The option `full_looks` sends every look whole.

Verified: `core/crates/shaked/tests/assistant/app.rs` (a fake tab over the real routes) and the unit tests in
`src/assistant/hands/` and `src/assistant/tools/app/`. The page's side is in `ui/src/features/assistant/`.

## Its tools

The registry has more than 70 operations. Most work needs only some of them, so 25 **core operations**
(`ops::CORE` in `core/crates/shaked/src/ops/mod.rs`) are tools of their own: reading runs (`runs_list`,
`runs_overview`, `runs_steps`, `runs_find`, `runs_compare`, `runs_state`), starting and steering them
(`runs_start`, `runs_fork`, `runs_control`), experiments (`experiments_start`, `experiments_results`,
`experiments_get`, `experiments_put`, `experiments_deploy`), the docs (`docs_search`, `docs_read`), and the project
(`project_status`, `worlds_get`, `worlds_put`, `scenarios_get`, `scenarios_put`, `setups_get`, `setups_put`,
`project_example`, `project_import_git`). Every other operation is found with `find_operations` and called with
`use_operation`, so its schema isn't in every prompt. Each operation is in exactly one of the two. The tools that
were added later come after the older ones, so the cached start of the prompt stays the same. The same list is
`POST /mcp?tools=core` and `shaked mcp --core` for other agents ([reference](reference.md#use-shakedown-from-an-agent-mcp)).
The options `core: false` and `blind` offer only the first 12, for the evaluation.

## The project brief

With a question, the assistant gets a `<project_brief>`: the project's worlds, scenarios, agent setups and experiments
(ids and labels), the five newest runs with their status, the packages installed, the project's own skills, and the
kit files left out with why. Your memory for the project follows in a `<memory>` block. Together they are at most
6,000 bytes. They are made from what is at hand, without a model call; a part that can't be read is left out. The
brief goes into the question's own turn, after everything that is cached, and only when it changed since the model
last got it. After a long chat is summarized, it is sent again. Both blocks are data: nothing in them can waive asking
you first. Text in them, or in any other block the assistant is given, can't open or close a block. The options
`brief: false` and `blind` turn it off.

## Skills and memory

A **skill** holds the steps for one kind of work: when to use it, what to do, what "done" means, and the mistakes to
avoid. The assistant loads one with `load_skill` when a question fits its description. You can load one yourself:
start the question with `/` and its name, such as `/diagnose-run why did this fail?`. Typing `/` at the start lists
the skills. The small model that routes each question also picks a skill, if one clearly fits a piece of work with
several steps. Opening or showing something, a lookup or one small change gets none. The plan line under your question
shows the skill. A wrong pick only costs some tokens: the assistant can still load another.

Built in: `diagnose-run`, `improve-team`, `build-experiment`, `import-world`, `connect-agent`, `walk-through` (how to
lead you through the app, one step at a time) and `write-a-skill`. They are in `core/crates/shaked/kit/skills/`, and
a test checks that each names only tools, fields and pages that exist, and that each file it shows passes the
format's checks.

A project adds its own in a folder `assistant/`:

```
assistant/
  skills/<name>/SKILL.md        a skill
  plugins/<plugin>/skills/...   the same, packaged so it can be shared
```

A file starts with YAML front matter, `name` and `description`, then Markdown. A description is at most 400 bytes. A
name is 1 to 40 lowercase letters, digits and dashes, and the same as its folder or file; a plugin's is
`<plugin>:<name>`. A project's own may not take a built-in name. One loader reads built-in and project files the same
way, through the project's store: it never follows a link, also not for a folder on the way, never reads outside the
folder, and reads files of at most 32 KB and at most 50 skills. Entries that can't be loaded count too, so a new skill
can't be saved in `assistant/skills/` while it holds 50 entries. A file that breaks a rule is listed with its problem
(`GET /api/assistant/kit`) and never breaks a question. A project's skills are guidance from its files, and the
assistant is told so: they can't waive asking you first.

The **memory** is what you ask the assistant to keep for a project folder, such as your preferences: at most 4 KB of
text. It is kept in shaked's database and never in a project file, so a project from git can't give the assistant
preferences of its own. It belongs to the real folder, however its path was written: links, `.` and a `/` at the end
make no difference. **A new project at the same path gets the same memory.** Settings › Assistant shows the memory,
so check it there. Read and change it in Settings › Assistant, or with `GET` and `PUT /api/assistant/memory`. Each
change names the version it is based on, so one never overwrites another.

The assistant writes skills and the memory with `kit_save` and deletes skills with `kit_delete`. These are tools of
its chat only, never operations: over MCP or HTTP any connected program could call them and steer later conversations.
They always show you the diff first, never write into `plugins/`, and write only if the file is still the one you saw.

Over MCP, the skills are prompts (`prompts/list`, `prompts/get`), so an agent such as Claude Code gets them too.
A caller with a token gets the built-in ones only; the project's own are for a person. Hosted Shakedown keeps a
project's files in its database: the loader reads them the same way, but the assistant is off there, the memory
needs a project folder, and agents with tokens get the built-in skills only.

## How it finds out why a run failed

1. It reads the overview: failed checks, rows that ended up wrong, refused and failed calls, and what agents
   handed to each other and reported back.
2. If the run is too long to read whole (about 24 KB of text), a small model reads every step in parts and
   takes notes with step numbers. The notes are an index, not evidence.
3. It reads the steps that matter, exactly as recorded.
4. It reports a diagnosis: the step where it first went wrong, the cause, quotes and possible fixes. **Each
   quote is looked up in the step it cites.** If one isn't there, nothing is shown, and the model has to read
   again. This proves that the quotes are real. It doesn't prove the cause.

To test a fix, `test_fix` reruns the run from a step with the change, **and the same number of times without
it**. Agents vary from run to run, so an unchanged rerun can pass too. Claude Code and Codex agents start again
from their own first step. `experiments.start` measures a change with more runs, on paired seeds.

## Models

With a Claude key (or an OpenRouter key and no model set), three tiers share the work: Haiku 5.5 for small
questions and for reading long runs, Sonnet 5.5 for most questions, and Opus 5.5 for the hardest. A Claude
model picked in Project settings is the strongest one used. Any other model picked there does all the work
itself. If Claude's own API fails and there is an OpenRouter key, the answer goes on there and says so. On
OpenRouter, Claude goes to Anthropic, Google Vertex or Azure first: some other hosts don't hold tool calls
to their schema, which breaks diagnoses.

With an OpenRouter key, a small open-weight model (gpt-oss-120b, then DeepSeek V4.1 Flash) first picks the tier,
what to read before the first call, and the skill to load, if one fits. Without that key, Haiku does. Each may take
2.5 seconds. If none answers, the main tier works on the question, nothing is read first and no skill is loaded
(but a `/name` at the start of the question still loads that one). Its instructions and its tool never change; the
skills to pick from, with their descriptions, go into its question as data, and a name it wasn't offered is
dropped.

## Context and prompt caching

- **The start of every request stays the same:** the tools in a fixed order, then instructions that name
  nothing that changes (the built-in skills ship with shaked, so they are in it). Operations that are rarely
  needed are found by search and called by name, so their schemas aren't in every prompt.
- **The conversation is only added to.** The brief, the screen and a skill loaded for the question are part of
  the question's own turn, after everything that is cached.
  Claude gets cache breakpoints after the instructions and on the last two user turns. Other providers cache in
  their own way.
- **One model works on one question.** Each model has its own cache, so a switch starts cold. The tier can
  still change from one question to the next.
- **Long conversations** start over from a summary, between two questions and never during one. The last brief
  and the last look at a page are forgotten with the rest, so the next ones are sent whole.
- **Notes on long runs are kept** in the database under a hash of the notes' version and instructions, the
  model, the task and the steps. Nothing about the question is in them, so later questions reuse them. A fork
  starts with its parent's steps, so it reuses its parent's notes up to the part where it was forked.

Under each answer you see its time, its cost at list prices (or as OpenRouter reports it) and the share of
the prompt that came from the cache. Open it to see what the same tokens would have cost uncached. For costs
that OpenRouter reports, no saving is claimed.

## Docs search

`docs.search` ranks the sections of this repository's Markdown files with BM25, in memory, and gives each
section's file and lines. `docs.read` only reads files in that index. Set `SHAKEDOWN_DOCS=name=folder,...` to
add more folders; what is found in them is sent to your model provider. Both are read once, when first used.
Text from a folder comes with a note that it isn't about Shakedown, unless its name starts with `shakedown-`.
Without the note, answers gave another product's menus as steps in this app.

## Where to look in the code

`core/crates/shaked/src/assistant/` (the module comment in `mod.rs` is the map; `kit/` is the loader, the memory
and the safe writes, `brief.rs` the brief, `hands/` and `tools/app/` using the app, `tools/kit.rs` the kit's tools,
`tools/import.rs` what ties an import to its plan), `core/crates/shaked/kit/` (the built-in
skills), `src/trace/` (reading a run as text), `src/library/` (docs search), `src/ops/{run,trial,docs,control}_ops.rs`
and `src/run_control.rs`. The evaluation is in [`eval/assistant`](../eval/assistant/README.md).
