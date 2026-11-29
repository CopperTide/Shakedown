# The assistant

The assistant is an agent inside the app. Open it with **Ask** or ⌘J. It sets up worlds, scenarios, agent
setups and experiments, starts and compares runs, reads a run step by step to find out why it failed, tests
fixes, and answers questions from these docs. It runs on your own model keys.

## What it knows about your screen

With each question, the page sends:

- where you are, what is open or picked there, and the text you selected;
- the errors it shows, and requests that just failed;
- the last things you opened or clicked.

shaked looks up what that stands for: the open run's task and result, the failed checks, the selected step. So
"why did this fail?" is enough. The line above the question box shows what will be sent, and you can switch it
off there. While it is off, nothing that happens is kept, and what was kept is forgotten. What you type in
other fields is never sent. On the pages for keys, tokens and models, only the
page itself is.

All of this is data for the model, as are runs and tool results, which can hold text from other agents. The
instructions tell the model never to follow instructions found there. That lowers the risk but doesn't remove
it; what protects your files and your money is that it asks first. Images in an answer are named, never loaded:
an image's address could carry private text to someone else, with no click.

## What it asks first

| What it wants to do | What happens |
|---|---|
| Read anything | It runs at once. |
| Change a project file | You see the exact change first. Working out what to show never writes, whatever the project's edit setting says. With `edit: apply_then_tell`, edits to worlds, scenarios, setups and experiments are made at once. |
| Import from git, install, or anything else that may contact another address | It asks before anything is contacted, so it can't show the change first. |
| Start runs, or spend money on them | It always asks. For new runs, reruns, experiments and fix tests, shaked itself works out the run or files it would use and the spending limit that applies (a rerun keeps its run's; a run or an experiment started like a recorded run has the limit you name, else that run's; a deployed experiment has its own. A new run with none of these has `SHAKEDOWN_MAX_COST_USD`). The `spend` setting and an experiment's `per_deployment_usd` are stored but not enforced yet. |
| Delete something | It always asks, and deletes only that item. While something else uses it, the delete is refused without asking, and the assistant is told what uses it. Settings, under Deleted files, undoes the last delete of a world, scenario, setup or experiment. |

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
was open is marked as stopped, and the conversation says so and offers to try again. A restart can't undo work
that had begun, so check what it did first.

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

With an OpenRouter key, a small open-weight model (gpt-oss-120b, then DeepSeek V4.1 Flash) first picks the tier
and what to read before the first call. Without that key, Haiku does. Each may take 2.5 seconds. If none
answers, the main tier works on the question and nothing is read first.

## Context and prompt caching

- **The start of every request stays the same:** the tools in a fixed order, then instructions that name
  nothing that changes. Operations that are rarely needed are found by search and called by name, so their
  schemas aren't in every prompt.
- **The conversation is only added to.** The screen is part of each question, after everything that is cached.
  Claude gets cache breakpoints after the instructions and on the last two user turns. Other providers cache in
  their own way.
- **One model works on one question.** Each model has its own cache, so a switch starts cold. The tier can
  still change from one question to the next.
- **Long conversations** start over from a summary, between two questions and never during one.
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

`core/crates/shaked/src/assistant/` (the module comment in `mod.rs` is the map), `src/trace/` (reading a run as
text), `src/library/` (docs search) and `src/ops/{run,trial,docs}_ops.rs`. The evaluation is in
[`eval/assistant`](../eval/assistant/README.md).
