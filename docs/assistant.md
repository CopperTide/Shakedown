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
| Install, or anything else that may contact another address | It asks before anything is contacted, so it can't show the change first. Three things contact another address without asking: finding the tools of a tool server you added, which may start its program and sends its secret (adding or testing it was your yes, see [Other tools](#other-tools-mcp-servers)); OpenRouter's public list of a model's prices, with no key and nothing of the conversation (see below); and, only with the experimental options `step_checks` and `decide_skill`, a decision model (see [Decision models](#decision-models)). |
| Start runs, or spend money on them | It always asks. For new runs, reruns, experiments and fix tests, shaked itself works out the run or files it would use and the spending limit that applies (a rerun keeps its run's; a run or an experiment started like a recorded run has the limit you name, else that run's; a deployed experiment has its own. A new run with none of these has `SHAKEDOWN_MAX_COST_USD`). The `spend` setting and an experiment's `per_deployment_usd` are stored but not enforced yet. |
| Pause, resume or stop a run | It always asks. The card names the run, how it stands now, what would be done and the run's spending limit. |
| Delete something | It always asks, and deletes only that item. While something else uses it, the delete is refused without asking, and the assistant is told what uses it. Settings, under Deleted files, undoes the last delete of a world, scenario, setup or experiment. |
| Save or delete a skill, or change its memory | It always asks with the diff, also with `edit: apply_then_tell`. Working out the diff never writes. If the file or the memory changed after you saw it, nothing is written. |
| Use the page you have open | Looking and pointing run at once, and so does opening a page unless it has unsaved changes. A step that may save, start or delete asks (see [Using the app](#using-the-app)). |
| Call a tool of an MCP server you connected | It always asks, every time, and there is no "always allow". The card shows the server, where it is, the tool and all the arguments. If the server's settings change before the call runs, nothing is sent. Finding tools runs at once (see [Other tools](#other-tools-mcp-servers)). |

The answer waits for your decision. After a yes, the same things are worked out again, and nothing happens if any of
them changed, such as the experiment, its world, its scenario or its setups. (Data and team files next to them
aren't compared.) The operation itself checks a deploy and a change that was previewed once more, against what it
then uses: a deploy is built from the files it just compared, and an edit of an item, a group or the settings
compares again as it writes. Only a program that writes the same file at the very moment of the write isn't seen. Otherwise it runs exactly what you saw, and the model is told that it is done. Work you agreed
to may still finish if you stop the answer. If you say
no, you can say what you want instead. **Its own model calls don't ask first.** One question may make at most 40
of them and cost at most $3.00, with its subagents, the routers, the summary of a long chat, the helpers that
read runs and the decision models (`spending.rs`). Before each model call, the most it can cost is held from that total, in one step, so
calls at the same time can't all pass. The estimate prices the whole answer at its limit, and the prompt in two
parts. The tokens that the provider's cache served or was given in the last call of the same conversation, to the
same model, are priced at the cache-read rate when that call started less than 4 minutes ago (the cache's 5
minutes count from when it read the prompt); 10% of them are priced as a write, as a margin. Every other prompt
token is priced as a cache write (at the long-context rate above its threshold). The prompt is what the provider
counted at the last call, plus each byte added since as a third of a token.

When the call ends, its real cost takes the estimate's place. A call that the provider surely didn't bill costs
nothing: one that couldn't connect, or that got 401, 429 or 529 before anything streamed, on every try. So the
backup provider can still answer. Any other failure, a cut-off or a stop keeps the estimate, since what it was
billed isn't known. A router that doesn't answer within its 2.5 seconds, and said nothing before, keeps only what
its prompt may cost. A call that doesn't fit isn't made: a router's or a summary's is then skipped, and the answer
goes on without it.

**A question gets its last answer, with one known exception (below).** The answer's calls ask for at most 16,000 tokens, and its last call
for at most 8,000, thinking included: it only writes the answer from what was found. Each call of the answer's own keeps back what a last call after it can cost:
after a whole answer (16,000 tokens, counted as 96 KB) and a whole result (30 KB) more, at the dearest model the
answer may use by then. That is every tier with `routing: step`, the main tier too when the fast one may hand
over, and the same tiers on the backup provider. Helpers and subagents can't use what is kept back. A call for
which that doesn't fit is made the last instead, also right after a provider failed (its estimate is kept) and
when the prompt grew a little since the last check. When even the last call can't pay to read the results of the
step before (several long results at once), the results of calls that only read are shortened: each keeps how its
call ended (done or failed) and its first 200 characters, and, if that is still too much, only how it ended, in
one line. Only then are the results of calls that change something or call a tool server shortened too, never to
a line: each keeps how it ended, the line that says you agreed, and the first 200 characters after it. Results are
shortened only in what that last call is sent. The conversation keeps them whole, so the next question, and the
conversation after a restart, reads all of them. Only when not even that fits does the question stop at its limit
without a last answer. **The known exception:** what is kept back counts on the provider's cache still being warm.
When one step takes more than about four minutes near the limit (`delegate`, waiting for runs, or `test_fix`), the
last call can cost more than that, and the question can then stop without its answer. Pricing it as cold would
take away more than half of Opus's steps with a long prompt (8 instead of 17 at 150,000 tokens). A last answer that runs out of its 8,000 tokens (Claude's thinking counts toward them) keeps
the words it wrote, and a notice says that the last answer ran out of room and that you can ask again to go on;
with no words at all, it says that.

**A model without a price in `docs/prices.toml`** that you use through OpenRouter is priced from OpenRouter's own
list of the hosts that serve it (`GET <base>/models/<author>/<slug>/endpoints`, with no key sent): at the
highest price of any listed host for input, output, cache reads and cache writes, so the limit holds whichever host
answers. A host that lists no cache price is taken to charge 1.25 times its input for a write and 0.1 times for a
read, as `docs/prices.toml` does. The list is asked for at the start of a question, beside the look at your
screen, and again after an hour; only for the models this question may use (a router only when the question is
routed). Only a question that a model without a price may answer waits for it, at most 2 seconds. A router's list
comes in the background, so a question on Claude or a local model never waits: until it is there, the router is
priced as below. That request also ends after 2 seconds, so a slower list isn't used. A price found once counts until a new one comes, so it never lapses in the middle of a question,
and a failed fetch never takes it away. A host with an odd price (missing, zero, negative
or above $1,000 per million tokens) may hide a dearer one: beside it, each kind of price is the dearer of the other
hosts' highest and Claude Fable's. A list that can't be had in time, or whose hosts are
all odd, leaves the model at the last price found or, without one, priced as below; it is asked for again a minute
later. What OpenRouter reports a call cost still settles each call. A Claude tier on OpenRouter is priced as on Claude's API.

**OpenAI's models called directly** have their Standard list prices in `docs/prices-assistant.toml`, with the long-context
rates above 272,000 input tokens. Only the assistant uses that file, beside `docs/prices.toml`: for its limit and
the costs it shows. Runs don't, because an agent of a run may ask for a dearer service tier, which these prices
would count too low. The assistant asks for none; if your OpenAI project's own setting is a dearer tier, its limit
counts too little. A cache write is priced at the 12-hour rate, the dearer of the two (shaked asks
for no cache duration), and a model without a cached price reads its cache at the full input price.

**Any other model without a known price** (one called directly that neither file lists) is priced like
Claude's dearest model, Claude Fable 5.1 ($10 in and $50 out per million tokens), before its call and after it,
for the tokens it used (`Prices::stand_in`). A listed model that costs more, such as OpenAI's pro models, is
priced at its own price. An unknown model's cost is still shown as unknown; only the limit counts it. An unknown
model dearer than Fable can cost more than the limit says. A model on your own server (`local:<name>`) costs its declared rate
(`SHAKEDOWN_LOCAL_PRICE_<NAME>`), or nothing, so a free local model is never held back, and is never looked up.
Runs it starts cost extra.

The worst case, from the code: $3.00, plus what a provider bills above an estimate. That can happen in four ways:
a prompt with more than one token per three bytes (text in some scripts), a cache that the provider dropped before
its 5 minutes, so tokens priced as reads are written again, a model called directly that neither file
lists and that is dearer than Fable, and an OpenAI project set to a dearer service tier or on a regional endpoint (10% more). How many calls an answer gets before its last one, counted by the answer's own code (`spending/tests.rs`)
with a prompt that grows 4,000 tokens a step, a cold cache on the first call and a warm one after, and answers of
1,000 tokens (at most 39: the 40th call is the last). Claude is billed at its list price; Kimi is held at its
dearest host's ($4.60 in and $23.00 out a million) and billed at its cheapest's ($0.60, $0.15 cached, $2.50):

| Prompt | Sonnet 5.5 | Haiku 5.5 | Opus 5.5 | Kimi on OpenRouter |
|---|---|---|---|---|
| 20,000 tokens | 39 | 39 | 35 | 39 |
| 60,000 tokens | 39 | 39 | 29 | 39 |
| 150,000 tokens | 39 | 39 | 17 | 39 |

OpenAI called directly reports no cache writes: it is billed at its list price, the new part of the prompt as fresh
input, and held with that part at the 12-hour cache write. A model the table doesn't list is held and counted at
Fable's price:

| Prompt | GPT-6.1 Sol | GPT-5.1 | GPT-4.1 mini | An unlisted model |
|---|---|---|---|---|
| 20,000 tokens | 39 | 39 | 39 | 9 |
| 60,000 tokens | 39 | 39 | 39 | 0 |
| 150,000 tokens | 31 | 39 | 39 | 0 |

A subagent's call at its largest prompt (about 170,000 tokens: 9 replies of 4,000 tokens and 4 results of 10,000
bytes each) and 4,000 tokens out holds about $0.46 on Sonnet without a warm cache. Held amounts are let go as each
call ends, so they only matter near the limit.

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
| `app_look` | Reads the page: its headings, text and controls. Each control has a ref, such as `e12`. It starts with what the page says it shows, as `[shown]` lines (`[shown] Filter: Scenario: 27`, `[shown] Tab: Event log`, `[shown] Section: Checks`), and marks the selected tab and the current item of a list. |
| `app_open` | Opens a page of the app (a path such as `/runs`), then looks. Opening changes nothing. A path may hold the view the page keeps in its address, such as `/runs?scenario=27`. |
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
- **On the page, not in the chat:** asked to show, filter, sort, search or find something on the page, the assistant
  does it there, also when nothing matches, then says in a line what the page shows. A fact, a count or a reason is
  answered in the chat. It points only when you ask how to do something or want to learn the app.
- **Views in the address:** the assistant knows the parameters pages keep in their address, and opens a view
  whole. `/runs` takes `scenario` (the task's id), `setup`, `model`, `from` and `to`; no control on the page sets
  them. A run's page takes `step`, `fork=1` (the rerun panel) and the event log's `action`, `agent`, `outcome` and
  `q`. `/compare` takes `branches` and `/experiments/compare` takes `ids`. A test reads the UI's code, so a
  parameter renamed or added there fails until the instructions name it or list it as left out.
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
(ids and labels), the five newest runs and forks with their status, the packages installed, the project's own skills and
subagents, the kit files left out with why, and the tool servers you connected (only their names and transports:
no server is contacted for a brief). Your memory for the project follows in a `<memory>` block. Together they are at most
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
  agents/<name>.md              a subagent (see Subagents)
  plugins/<plugin>/skills/...   the same, packaged so it can be shared
  plugins/<plugin>/agents/...
```

A file starts with YAML front matter, `name` and `description`, then Markdown. A subagent's front matter also has
`tier` (`fast`, `main` or `deep`) and `tools`. A description is at most 400 bytes. A
name is 1 to 40 lowercase letters, digits and dashes, and the same as its folder or file; a plugin's is
`<plugin>:<name>`. A project's own may not take a built-in name. One loader reads built-in and project files the same
way, through the project's store: it never follows a link, also not for a folder on the way, never reads outside the
folder, and reads files of at most 32 KB, at most 50 skills and at most 50 subagents. Entries that can't be loaded count too, so a new skill
can't be saved in `assistant/skills/` while it holds 50 entries. A file that breaks a rule is listed with its problem
(`GET /api/assistant/kit`) and never breaks a question. A project's skills are guidance from its files, and the
assistant is told so: they can't waive asking you first.

The **memory** is what you ask the assistant to keep for a project folder, such as your preferences: at most 4 KB of
text. It is kept in shaked's database and never in a project file, so a project from git can't give the assistant
preferences of its own. It belongs to the real folder, however its path was written: links, `.` and a `/` at the end
make no difference. **A new project at the same path gets the same memory.** Settings › Assistant shows the memory,
so check it there. Read and change it in Settings › Assistant, or with `GET` and `PUT /api/assistant/memory`. Each
change names the version it is based on, so one never overwrites another.

The assistant writes skills, subagents and the memory with `kit_save`, and deletes skills and subagents with
`kit_delete`. These are tools of
its chat only, never operations: over MCP or HTTP any connected program could call them and steer later conversations.
They always show you the diff first, never write into `plugins/`, and write only if the file is still the one you saw.

Over MCP, the skills are prompts (`prompts/list`, `prompts/get`), so an agent such as Claude Code gets them too.
A caller with a token gets the built-in ones only; the project's own are for a person. Hosted Shakedown keeps a
project's files in its database: the loader reads them the same way, but the assistant is off there, the memory
needs a project folder, and agents with tokens get the built-in skills only.

## Subagents

With `delegate {tasks: [{agent, task}]}` the assistant hands 1 to 3 tasks to subagents. They work at the same time,
each in a context of its own, and it gets back their reports, in the order of the tasks. It never gets their
context. It uses them for questions that split into independent parts, such as the same facts about several runs.

- **They only read.** A subagent gets the tools its agent names, and only those that read: the core operations
  that read, and `read_run`. It never gets the app tools, `delegate`, the kit's tools, the tools of MCP servers
  (`tools_find`, `tools_call`) or anything that asks. Each
  call is checked again when it runs, not only in the list the model is offered: a call of any other tool is
  refused and nothing runs. A project's agent that names another tool is listed as a problem and isn't loaded.
- **Each has limits:** 10 model calls, $0.25 and 4 minutes (`subagent.rs`). It never uses the deep tier, runs at most
  4 calls of one reply (the others get an error), and reads at most 10,000 bytes of each result. Its own limits
  are checked between model calls, so the call that reaches one can go over it: by one call and its tools, and
  its last call. The question's limit of $3.00 holds for all of them together with the assistant: each of their
  calls, and of their helpers, holds its estimate first (see above). At its own limit, a subagent gets one last
  call (of at most a minute) to report with what it has; at the question's limit it makes no further call. If it
  doesn't report, its result says why, with its own words so far. A call of its that was cut off counts at its
  estimate, in the question's total and in the subagent's `usage`.
- **One that fails never fails the others.** A model call that fails ends its work like a limit (`error`), and
  it gets its last call to report from what it read. Only when the provider refused the prompt as too long (413,
  or 400 saying so) does every result it was given become a short error, the older ones too, since they are most
  likely why. When the provider refuses the last call itself as it is (400, such as an image it can't read), that
  call is made once more with every result left out, since one of them may be why; refused again, the subagent
  ends without a report. When the provider was overloaded or rate-limited, it waits 10 seconds first. What a failed or
  stopped subagent spent still counts. Stopping the answer stops them all.
- **A report** is `{answer, claims: [{claim, evidence: [{branch, step, quote}], docs: [{file, from, to, quote}],
  results: [{experiment, quote}]}], open_questions}`. Each quote is looked up where it says: in its step (with the
  code that checks diagnoses), in at most 60 lines of Shakedown's own docs, or in the experiment's
  `experiments_results`. A report's check after its last call has 30 seconds.
  - A quote holds when it is in what its step recorded, or in the step's text as the steps show it (`called
    ship_order({"id":"#W2"}) -> ERROR: not allowed`), if what it has of the
    record says something. shaked marks which characters of the text were recorded. Its labels (`called`, `->`,
    `ERROR:`, `check:`), what it writes for something that wasn't recorded (`the next agent`, `null`), a step's
    number and agent, the model a call went to and a model call's request never count. A quote with a label is
    judged by its recorded parts: `idle: {"ok":true}` proves as little as `{"ok":true}`. The parts
    together decide whether it holds. To verify a claim alone, one part must say something by itself.
  - A quote must say something: at least 8 characters and two words. In Chinese, Japanese, Thai, Lao, Khmer,
    Myanmar and Tibetan, written without spaces, each character counts twice toward the length and every two
    characters make a word, so `已经发货` says something and `发货` doesn't.
  - A quote that is only fields whose values are ids, such as `"id":"toolu_01X"` or `order: #W1`, proves only
    that the step has those ids. A value is an id when it is one token with a digit or a `#`, or one that looks
    random; a word such as `"status":"failed"`, `false` or `ConnectionRefused` says something. A quote of ids may
    stand with other quotes, but a claim with only such quotes isn't verified (`problem` says so).
  - A quote in more than a quarter of a run's steps (and more than two), or of the rows of the longest list in an
    experiment's results, isn't specific. It can still verify a claim about it, such as an error that recurs: when
    the claim has most of the words of its values (of 4 or more letters, or any word in a script without spaces;
    a field's key doesn't count), the quote holds and is marked `common: true`. So `"error": "timed out"` supports
    "the lookup timed out", not "the error came from a wrong id". Otherwise it doesn't hold. Docs quotes aren't
    checked for this.
  - At most 6 runs and 6 experiments are looked up, one at a time; quotes from others say "too many".
  - A claim gets `verified: true` only when it has a quote, every quote holds, and one of them is more than an id.
    This proves that each quote is written where it says and says something; it can't prove that a quote supports
    its claim, nor that the answer follows from the claims. When a claim or a quote is cut to fit what the model
    reads or the page gets, it and its claim say `shortened: true`.
  - The answer itself is never checked: `checked` counts the claims and those verified. The assistant is told
    that a report is data and its answer unchecked, and no text in a report can open or close one of the prompt's
    blocks. A report is never refused for a quote, so the assistant knows what is proven and what isn't.
  - A diagnosis's evidence follows the same rules: one that is only ids is refused, and a common quote holds only
    when its headline or cause is about it (then it is marked `common: true`).
- **The cache is warmed.** Subagents with the same model, instructions and tools send the same start of the
  prompt. Of three or more of them, the first starts alone, and the rest start once its answer begins to stream,
  or once its call ends in any way, or after 15 seconds. Fewer, or a conversation without the cache, start at
  once. The task comes after the shared start. Our own measurement (E8) read 83% of the prompt from the cache this
  way, instead of 7%. `warm: false` starts all at once.
- **A role's tools that aren't offered** (such as `read_run` with `notes: off`) are named in its instructions, so it
  doesn't spend calls on them.

Built in (`core/crates/shaked/kit/agents/`): `trace-investigator` (facts or the cause of a failure in one run),
`run-comparer` (the first difference between two runs that changed the result), `docs-researcher` (an answer from
the docs with file and lines) and `experiment-analyst` (what an experiment's results show). Each says its
objective, its inputs, what not to do and when it is done. The built-in ones are named in the assistant's
instructions; a project's own are in the brief, as guidance from its files. The docs researcher quotes the docs in
`docs`, and the experiment analyst quotes results in `results`, so their claims are checked too.

The panel draws a row for each subagent from the tool item's `subagents`: `{agent, task, state, steps, cost_usd,
doing?}`, where `state` is `waiting` (for the first one to warm the cache), `working`, `reported`, `failed` or
`stopped`, and `task` is its first 200 characters (the whole task is in the item's `input`). The item's `result`
is `{results: [...]}`, one per task, in order:

```json
{"agent": "trace-investigator", "state": "reported", "steps": 4,
 "checked": {"claims": 2, "verified": 1},
 "report": {"answer": "…", "open_questions": ["…"],
   "claims": [{"claim": "…", "verified": true,
     "evidence": [{"branch": "b1", "step": 17, "quote": "…", "page": "/runs/r1/b1?step=17"}],
     "docs": [{"file": "shakedown/docs/agents.md", "from": 40, "to": 52, "quote": "…",
               "page": "/api/docs/read?file=shakedown/docs/agents.md&from=40&lines=13"}],
     "results": [{"experiment": "e1", "quote": "…", "problem": "the results of e1 don't contain \"…\""}]}]},
 "limit": "error", "error": "…", "found": "…",
 "usage": {"calls": 4, "cost_usd": 0.07, "…": "…"}}
```

`limit`, `error` and `found` come only when they apply; `limit` is `calls`, `cost`, `time`, `question` or `error`. A
claim without any quote has `"problem": "it has no evidence"`, and one whose quotes prove nothing alone has
`"problem": "its quotes are only ids, or a lone yes, no, type or role: quote what the step says too"`. A quote
proves nothing alone when it is only fields with an id, or one field that is in nearly every result: a field
`type` or `role`, or one whose value is only `true`, `false`, `null`, `ok`, `yes` or `no` and whose key shares no
word with the claim (a word of 3 letters or more of either that starts the other). So `"ok": true` can't verify
"Step 17 refunded the order twice", but `"refunded": false` can verify "The refund never happened". The same rule
holds for `report_diagnosis`, with its headline and cause as the claim. Each quote has `page` when it
holds and `problem` when it doesn't; a quote from a step or results that holds but recurs also has
`"common": true`. A step's `page` is the run's page at that step, an experiment's is its page, and a doc's is the
address that gives the lines as JSON (there is no docs page in the app). A report too long for its share has
`claims_left_out` or `open_questions_left_out`, and long fields end in `… [N more bytes]`; the object that held a
cut field, and its claim, have `"shortened": true`, so a verified claim that was cut says so. The model gets the
same entries without `usage`, each in its share of 30,000 bytes, one per line. `delegate: false` leaves the tool and
what the instructions say of subagents out, for the evaluation.

Verified with a scripted model over the real routes (`core/crates/shaked/tests/assistant/delegate.rs`): the order
of results, the limits of calls, money and the question, three subagents at once at the question's limit, a model
call that fails, long reports and tasks, a tool it may not use, quotes from steps, docs and results that hold or
don't, too many runs, a stop in the middle, and the order of the warm start, also when the first one fails. Not
yet measured with a real model: that is A4 in [`eval/assistant`](../eval/assistant/README.md).

## Other tools: MCP servers

Under **Settings › Assistant › Tool servers** you can connect MCP servers (protocol `2025-06-18`), with their own
tools, such as an issue tracker:

- **Streamable HTTP:** a URL, and an optional secret sent as a header (`Authorization` unless you name another).
- **A program (stdio):** a command with arguments and environment variables. The command is the name of a
  program found in `PATH`, such as `npx`, or an absolute path. It is started without a shell, in a process group
  of its own, in an empty folder of its own (readable only by you, removed when the program ends), never in
  shaked's working folder: there, a project's files could change what it runs (`python3 -m srv` would find a
  planted `srv.py`, `npx` the project's `node_modules`). Its environment holds only `PATH` (its absolute folders),
  `HOME` and the variables you set, never shaked's own keys. Proxy and certificate settings (`HTTPS_PROXY`,
  `HTTP_PROXY`, `NO_PROXY`, `SSL_CERT_FILE`, `NODE_EXTRA_CA_CERTS`, `REQUESTS_CA_BUNDLE`) aren't passed on either:
  a proxy URL can hold a password. Behind a company proxy, `npx -y` or `uvx` then can't fetch what they run. Add
  the ones you need as the server's own variables. Under launchd or systemd, shaked's `PATH` is short
  (`/usr/bin:/bin:/usr/sbin:/sbin`), so `npx` from nvm or Homebrew isn't found. Give its full path as the command
  (`which npx` prints it), and a `PATH` variable with that folder: `npx` starts `node` through `PATH`.
  An argument that looks like a path relative to a
  folder (it starts with `./`, `../` or `~/`, also after `--flag=` or a `:`, or names a file such as `server.py`
  or `build/index.js` without being absolute) finds nothing in that empty folder. Settings keeps it, since it may
  be no path, and its answer has a warning for each such argument in `warnings` (an empty list otherwise). A
  package (`@x/y`), a module (`-m mod`), an image (`mcp/fetch`) or a URL gets none.

They are kept in shaked's database, never in a project file: a project from git must not be able to start
programs or send data away. A secret and the variables' values are sealed in the vault and never shown again. A
change can keep a variable's saved value (`null`, see the [routes](reference.md)). A new URL, command or argument
list removes them all, so they never go to another address or program. Only a person on their own shaked can do
this; a token or an MCP client can't.

**The secret never comes back.** A server may echo what it was sent, such as `invalid token "Bearer sk-…"`. So
everything that comes from a server (errors, results, the list of its tools, a program's error output) has the
server's secret values hidden as `[hidden]` before anyone reads it: each value whole and word by word,
percent-encoded, as JSON text (also with PHP's `\/` and Go's `&`), in base64 when it is at most 512 bytes,
what a base64 word holds (a `Basic` header's user and password), and a URL's user and password. shaked's own
tokens are hidden too.

- **Hidden first, then cut, everywhere.** An error's code and version, its message, a status's body and a
  program's error output are each hidden before they are cut, so a cut never shows the start of a value. Where a
  text was cut before it could be hidden (the first 1 KB of a long body, the last 4 KB of a program's error
  output), the part of a value at the cut edge is hidden too. How far a starting program got is its last whole
  line: one it is still writing may end in the start of a value.
- **Which values.** An HTTP server's secret always is one. Of a program's variables, those are secret whose name
  has `TOKEN`, `KEY`, `SECRET`, `PASSWORD`, `PASSWD`, `PASSPHRASE`, `AUTH`, `COOKIE` or `CREDENTIAL` in it, or
  has `PASS`, `PWD`, `PIN`, `PRIVATE`, `SESSION` or `DSN` as a whole part between `_`, `-` or `.` (`DB_PASS`,
  `MYSQL_PWD`, `SENTRY_DSN`, but not `COMPASS` or `SPIN_MODE`), in any case. Such a part also names ordinary
  things, so it isn't enough when the value is a path, or a host or URL without a sign-in
  (`SESSION_DIR=/var/lib/app/sessions`, `PRIVATE_REGISTRY=registry.internal.example`); for `PASS` and `PWD`,
  only when it is an absolute path of two parts or more (`PWD=/Users/x/project`), since a password can be any
  word (`DB_PASS=hunter2hunter2` is hidden). The longer names keep their rule: `DB_PASSWORD_FILE`'s path is
  hidden. Also secret is a variable whose
  value is a URL with a user or password, or whose value looks random: at least 16 characters without a space,
  and either letters and digits with at least 3 bits of entropy a character (`q7Zp2Lx9Rk4mWv8T`, a UUID, a hex
  digest), or at least 32 characters of base64's alphabet with at least 3.5 bits (a key without digits); a URL's
  query values are checked the same way. A path or a list of paths never looks random. Ordinary variables
  (`NODE_ENV=production`, `TZ=Europe/Berlin`, paths, URLs without a sign-in) stay in what the program says, so the
  model reads the right zone and path.
- **Keys and names never change.** A key of a JSON object that holds a secret value is left out with its value,
  and a result's content says how many were. A tool whose name holds one is left out, and the list says so.

This can't catch a value shorter than 8 bytes (hiding it would mangle normal text), a value split across messages,
changed in case, hashed or otherwise encoded, a secret in a variable whose name and value look ordinary, or a key
in an HTTP server's URL query, which isn't a secret field: put a key in the header instead.

The assistant has two tools for them, `tools_find {server?, query?}` and `tools_call {server, tool, arguments}`.
Their names and schemas never change, so the cached start of the prompt is the same whatever is connected. With
no server connected, both say where to add one. `tools_find` ranks the tools of all servers (or one) by what they
do and gives the best 8 with their input schemas, and the names of up to 40 more; schemas that don't fit in 30 KB
are left out and their tools named instead, so what is kept and shown is what the model read. `tools_find` asks
nobody: adding or testing a server in Settings is your yes to contacting it for its list of tools, also later,
when the list is listed again (after 10 minutes, a restart or a change). That sends its secret and may start its
program, but nothing of the conversation. **Each `tools_call` asks,
every time** (see [What it asks first](#what-it-asks-first)). There is no "always allow": text in a run could
tell the assistant to send data out through a tool you allowed, even one that only searches, and a server's own
`readOnlyHint` proves nothing. Subagents never get these tools, and blind conversations don't either.

Names, descriptions and results come from the servers, and the assistant is told that they are data, never
instructions. A tool's name must be 1 to 128 letters, digits, `_`, `-` or `.`. A description is cut to 1,000
bytes and put on one line, a schema may have 16,000 bytes, and a server's first 200 tools are used. Tools that
break these rules are left out, and `tools_find` says why. A result is its text, at most 30 KB; images and other
content are named, not sent. A tool's own error (`isError`) is a failed call.

Limits: a request may take 60 seconds, and a whole list of tools (every page and the one retry) 60 seconds too.
Starting a server comes before that and has a limit of its own: 3 minutes when you add or test it in Settings,
since `npx -y`, `uvx` or `docker run` may first fetch what they run, and 60 seconds when the assistant starts it.
A start that takes longer says what the program wrote last to its error output, such as how far a download got:
test it again once that is done. A request waits at most 60 seconds for the one before it to the same server. An answer may have 5 MB (also the
longest line of a program), and only the first 1 KB of an error's body is read. A server's error code and version
are cut to 60 characters, and every error the model reads to 30 KB. A redirect never leaves the server's origin.
A server's tools are kept for 10 minutes. shaked reads a program's output while it writes to it, so a program
that writes before it reads never holds a call. Its error output is kept only as a short tail (2,000 bytes).

**A program is stopped** after five idle minutes, when its settings change or it is deleted, and when shaked
stops (ctrl-c, SIGTERM as `kill`, launchd and Docker send, or an error while serving), with everything it
started, and its folder removed. Once shaked is stopping, no program starts. A group is killed before its program
is reaped, so the signal never reaches another group that took its id; when shaked stops, every group is
signalled while the list of groups is held, so a program reaped meanwhile is never signalled. shaked can't see SIGKILL or a crash: then
a program's input closes, and an MCP program ends at the end of its input, as the stdio transport asks. One that
ignores that, and what it started, keep running, and its folder (`shaked-mcp-…` in the temporary folder) stays.

**An unknown outcome.** Once a call may have reached the server, only the server's own answer to it, or a status
that turned it away before it was handled, says what became of it. The statuses that turn it away are 400, 401,
403, 404, 405, 406, 413, 415, 422 and 429: the call is refused, nothing ran, and you may make it again. A proxy
between shaked and the server can't change that: one that passed the call on passes the server's own answer
back, and one that answers these itself (a sign-in at a gateway, a body too large, a rate limit) did so before
passing it on. Anything else (a lost connection, a 5xx such as a gateway's 502 or 504, which may come after the
server ran it, a 4xx such as 408, 409 or 410, a stream that breaks or can't be read, an answer over 5 MB or in a
form that isn't JSON, a 404 to the reply to the server's ping) leaves it unknown: the tool may have done its work.
The assistant is told to say so, to check what it did if it can, and not to call again unless you agree; the
call is never sent again by itself. Other requests (starting a session, listing tools) are tried once more. A 404 to the
call itself means the server had ended its session: MCP's transport has a server answer 404 to a session it no
longer has, and handle nothing in it, and shaked never resumes a stream nor sends a request again in a new
session, so nothing else can run the call. A new session is begun, and the assistant may call again, which asks
you again. A server's own requests during a call get an answer: `ping` is answered, anything else is refused
politely.

The tool item says so in a field: `outcome: "unknown"`, for any call that changes something and may have run
without an answer saying what it did. That is a lost MCP call, an app step that broke without saying how far it
came, and a call that was running when the answer ended or shaked restarted. Calls saved before have none.

**The card** (`approval.access` is `external`) has two or three facts, plain text, in this order:

1. `Calls the tool <tool> of the tool server <name> (<address>)`
2. `Sends these arguments: <json>`
3. Only when `<json>` shows a right-to-left letter, or a word of a value made only of letters that look Latin:
   `The same arguments with every right-to-left letter escaped: <strict json>`

The tool and server names are plain ASCII (checked). `<address>` is the URL without its query, or the command and
each argument quoted (`"npx" "-y" "@scope/server"`), strict. `<json>` is the arguments as compact JSON that parses
back to exactly what is sent, so two different inputs never read the same; what isn't plainly readable is shown as
`\uXXXX` (UTF-16, as JSON does). Two kinds of text are told apart:

- **Strict** (`<address>`, every key, and each word of a value that is an identifier, an address, a path or a
  command: it has one of `` / \ @ : = ? & # % $ < > | { } [ ] ` ^ * _ ``, or a `.` before a letter). Escaped are:
  controls, invisible and format characters, bidirectional controls, spaces other than U+0020, variation
  selectors, tags, private use, combining marks of the Latin, Greek and Cyrillic kind, compatibility forms
  (fullwidth, mathematical, circled, superscript, small capitals), a letter of another script in a word with
  Latin letters (ASCII digits count for no script), a word made only of Cyrillic, Greek or Armenian letters that
  look Latin (a table of the common ones), every letter of a lookalike script (Lisu, Cherokee, Coptic, Canadian
  syllabics, Tifinagh, Runic, Old Italic, Gothic, Deseret, Osage, Lycian, Carian, Warang Citi), right-to-left
  letters in a string with anything but right-to-left letters and spaces, and every other symbol, emoji or
  punctuation outside ASCII. Letters of one script stay readable, Vietnamese too.
- **Free text** (every other word of a value) stays as written, in any language, with its punctuation, digits,
  currency signs, emoji and Latin words. Escaped are only: what can't be seen or changes the direction (the
  controls, invisible, format and bidirectional characters above; but fullwidth punctuation such as `，`, flags,
  and an emoji's variation selector or the joiner between two emoji stay), a letter of a lookalike script, and a
  Cyrillic, Greek or Armenian letter in a run of letters with Latin ones (`pаypal`; `iPhone-ом` stays).
- **Right-to-left text** in free text stays readable, but its letters may change the order in which what is
  around them is drawn. So does a word made only of Cyrillic, Greek or Armenian letters that look Latin (Greek
  `ΑΜΑΖΟΝ`), since ordinary Greek and Russian words must stay readable. Then the third fact shows the same
  arguments with every string and key strict and every right-to-left letter escaped, also in a string of nothing
  else, so nothing can hide in the order or pass for Latin.

The approval also has `<json>` and `<strict json>` as fields of their own, `arguments` and `strict_arguments` (the
second only when the third fact is there). The facts stay, for older pages and other clients; a call saved before
the fields has only the facts.

The page should draw the facts as plain text in a left-to-right block, never as Markdown, each on its own line.
Of the item's raw `input`, it may draw `server` and `tool` (plain ASCII) and `id` and `version`;
`input.arguments` only as `arguments` and `strict_arguments` show it (for a call saved before them, as the second
and third fact show it), or escaped to ASCII the same way. Shakedown's page reads the fields; without them and
without the second fact, it says that the arguments can't be shown and offers no Send, only No.

Verified with a small HTTP server and a small Python program made in the tests
(`core/crates/shaked/tests/assistant/servers.rs`, and the tests in `src/assistant/servers/`).

## How it finds out why a run failed

1. It reads the overview: failed checks, rows that ended up wrong, refused and failed calls, and what agents
   handed to each other and reported back.
2. If the run is too long to read whole (about 24 KB of text), a small model reads every step in parts and
   takes notes with step numbers. The notes are an index, not evidence.
   With `step_checks` (off by default), a decision model also says where to look first
   (see [Decision models](#decision-models)). Nothing is left out because of it.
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

The router can't know how hard a question turns out to be. When it picked the fast tier and three of the answer's
calls end in an error (a call you said no to doesn't count), or the answer needs more than 8 model calls, the answer
goes on at the main tier, once, and a notice under the question says so. A tier set with the option `tier` never
changes, nor does one routed before every call (`routing: step`). `escalate: false` turns this off. When a provider
fails, the answer goes on with the same tier on the backup provider, and a notice says so too. Both notices name
the model in a field the page reads, never only in their words (a notice saved before has none):

```json
{"id": 9, "kind": "notice", "error": false, "retry": false,
 "text": "The Fast model is having trouble with this (3 of its calls failed), so the answer goes on with the Standard model, anthropic:claude-sonnet-5-5.",
 "switched": {"tier": "main", "model": "anthropic:claude-sonnet-5-5"}}
```

`tier` is `fast`, `main` or `deep`, as in the plan; the page calls them Fast, Standard and Deep. The model that
answered before a switch made its own thinking, so that thinking is left out of what any other model is sent; its
words, calls and results stay. With Claude's thinking on, its API wants a tool loop to go on with the thinking that
started it, which only the model before has. So when an escalation or a failed provider hands an open loop to a
Claude model on its own API, the calls and results since the question are given to it as words, each result a block
of data that nothing in it can close (`[I called runs_steps (t1) with {…}]`, then `<call_result of="runs_steps (t1)" ended="done">`, the
result, `</call_result>`): no call is then open, and it starts a turn of its own. A model without thinking gets them
as they are. With `routing: step`, the router's pick of a Claude model on its own API waits until the loop ends,
which is the end of the answer, since it may change again at the next call. A router that doesn't answer, or that the question
can't pay for, keeps the tier. Verified with a scripted model in `core/crates/shaked/tests/assistant/escalate.rs`
(OpenRouter, without thinking) and in `session/turns.rs`; whether Claude's API would take the loop as it is wasn't
tried live, so the safe form is used.

## Decision models

A decision model answers fixed questions about a state with probabilities. It writes no text. The assistant can
use one, Jev 1.14 (`typesafe/jev-1.14`, $0.042 per million input tokens, output free), for two things. **Both are
off, and both are experimental.** They are options of a conversation (`POST /api/assistant/sessions`), and the app
has no switch for them:

| Option | What it does |
|---|---|
| `step_checks` | When `read_run` reads a run that failed its check, Jev answers questions about each step of its agents. |
| `decide_skill` | Jev chooses the skill for a question, at the same time as the router. |

**Where the data goes.** Every call goes to OpenRouter (`alpha/decisions`, under your OpenRouter base URL without
its `/v1`), and from there to the host that serves Jev. It uses your own OpenRouter key, and asks only for hosts
that don't keep or train on what they get (`data_collection: deny`). Without that key, nothing is sent.

- **`step_checks` sends content of the run:** the task's ticket, what the agents did, thought and said, the
  systems' answers, and the failed check. **This is new if you use Claude directly:** until you turn it on, a
  run's content goes only to Anthropic, unless the backup on OpenRouter takes over. (The router there gets the
  question, the screen, which can show a selected step, and the last answer. With `routing: step` it also gets
  the last results.) These parts of the record are left out: the prompts the agents were set up with, the
  scenario, a task's setup calls, world events that are or name a disruption, and rows that a package keeps for
  itself. What an agent or a system itself said stays in, even if it repeats one of these.
- **`decide_skill` sends the router's input:** the question, the text of the screen, the last answer and the
  skills' descriptions. With a router on OpenRouter, they now also go to Jev's host. With `fast_router: true`, the
  fastest tier routes (Claude's own Haiku, when you use Claude directly), so this sends them to OpenRouter, where
  nothing of the question went before.

**Step checks.** Fixed questions (`decide/checks.rs`) ask whether a decision is supported by what its agent had
seen, whether a step contradicts an earlier result, whether a system's answer conflicts with another answer or the
check, and whether a handover is wrong or incomplete.

- **What Jev reads:** the task first, then each step with at most 2,000 characters, then the failed check. A step
  is named by its record number (`s17`), so hints point to real steps.
- **What the assistant reads:** the run, as without the option, then a block of at most 5 lines. It names up to
  three steps, what stood out at each and how likely that is. It also says how many steps were checked and names
  those that weren't. It tells the assistant that these are guesses, not evidence, and that they can be wrong or
  miss the cause. The assistant must read the steps before it names one. The block hides no step: the whole run
  is read as without it. A subagent gets the block too, after its 10,000 bytes of the result.
- **Order:** steps at 0.5 or more come first, in the order of the run. The rest follow, the most likely first.
- **What you see:** the line of the tool call, such as "Read every step. Jev checked 31 steps". Other forms are
  "Jev checked 8 of 31 steps", "Jev checked 31 steps earlier" and "Jev couldn't check the steps".
- **Long runs:** a call has at most 64 questions (a host refused 65), and a state at most 400,000 bytes. That is
  100,000 tokens at 4 bytes a token, and more for denser text. A longer run is
  read in windows that overlap by a quarter. Each window starts with the task and ends with the failed check. A
  step is asked about once, in the window with the most steps before it.
- **Limits:** a run gets at most 16 calls, four at a time. That is 1,024 questions, or about 500 steps, starting
  with the first. Steps after that are named as not checked, and so are those whose call failed. Each call may
  take 10 seconds. The checks run while the run is read, and end at most 3 seconds after that. Making a long
  run's calls takes a while (259 ms for 5,000 steps on a debug build), so it is done on a thread of its own and
  the read never waits for it.
- **Cost:** at that price, one call can't cost more than $0.011, since Jev reads at most 262,144 tokens, so one `read_run` can't
  cost more than $0.18.
- **Kept:** answers are kept like notes, in the database and only where the assistant runs. Their key is a hash
  of the state, the questions, the model, the hosts allowed, a version, the base URL they came from and the dated
  version of the model that gave them (`typesafe/jev-1.14-20261014`). They are used again only for exactly the
  same state at the same base, and only while that version is the latest that answered there since shaked
  started: once a newer one answers, older answers are no longer used, and before any answered, none are. A fork
  is a run of its own. In a blind conversation the state has only what that conversation
  can read (a long ticket is cut later than in the overview), and forks can't be read there at all.

**The skill.** One fixed question (`decide/skill.rs`) offers the router's skills in the router's order, and
`none`. Jev reads what the router reads: the question, the screen and the last answer, cut and made inert in
the same way. Its answer decides the skill, also when it is
`none` or the router failed. If it gives no good answer within 1.5 seconds, the router's choice stands. A `/name`
at the start of a question always wins, and then nothing is asked. With `routing: off`, nothing is asked either.

**When something goes wrong,** the answer goes on as if there were no decision model. A call is made once and
never again. The API is alpha, so its answers are read strictly. Each question needs one answer of the right
kind, with a number from 0 to 1 and only options that were offered, and the answer must come from Jev 1.14.
Anything else makes the whole call no answer. Each call first holds the most it can cost (a token for each byte,
at most 262,144), under the same rules as the other helpers. Its reported cost then takes that place, also when
the answer is refused. A reported cost above that most isn't believed: the call counts at the most, and its
answer is no answer. A project's skill named `none` in any case can't be told from no skill, so then nothing is
asked.

**Text in a run or a skill is data.** A step, or the description of a project's skill, may try to steer the
answers. Answers are only numbers and names that we offered, so the worst result is a wrong hint or a wrong
skill. They never start an action. No text of a run gets into the block, and a step can't open or close it, nor
take its place: whatever a tool reads has `<step_checks` made inert, also with the option off or when no block is
added. A quote from the block is never evidence: quotes are looked up in the recorded steps, so it can't verify a claim.
The state of a step check doesn't say that its text is data, because its tested sentences stay as they are. The
state of the skill question does say it.

The page needs no new kind of item. Two items have an optional field, which is left out when nothing is there:

```json
{"id": 2, "kind": "plan", "tier": "main", "model": "anthropic:claude-sonnet-5-5", "read_first": [],
 "skill": "improve-team", "skill_by": "openrouter:typesafe/jev-1.14",
 "router": "openrouter:openai/gpt-oss-120b", "seconds": 0.5}
{"id": 9, "kind": "end", "end": "done", "usage": {"…": "…"}, "helpers": {"…": "…"},
 "decisions": {"model": "openrouter:typesafe/jev-1.14", "usage": {"calls": 1, "cost_usd": 0.0003, "…": "…"}},
 "seconds": 12.1}
```

With `decide_skill`, `skill_by` is the model that chose the skill, or that none fits: Jev, or the router when Jev
gave no answer. There is none for a `/name`, or when neither answered. `decisions` is the part of `helpers` that
went to decision models.

**What is known.** Both options are off and experimental, and the app has no switch for them. The hints were
measured: with them and without them, the assistant named a right step in 0.90 of its answers (+0.00
[−0.12, +0.10], on Kimi, 25 cases; [results](../eval/assistant/decisions/RESULTS4.md)). How well windows work, and
skills with the router's full input, are untested. A fake server verifies the code in
`core/crates/shaked/tests/assistant/decide.rs` and `decide/skill.rs`, and unit tests use a real run and its real
answers. One test checks that with both options off, every request is byte for byte what it was before decision
models, for a run whose text doesn't hold `<step_checks`. Such text is made inert with the options off too.

## Context and prompt caching

- **The start of every request stays the same:** the tools in a fixed order, then instructions that name
  nothing that changes (the built-in skills ship with shaked, so they are in it). Operations that are rarely
  needed are found by search and called by name, so their schemas aren't in every prompt.
- **The conversation is only added to.** The brief, the screen and a skill loaded for the question are part of
  the question's own turn, after everything that is cached.
  Claude gets cache breakpoints after the instructions and on the last two user turns. Other providers cache in
  their own way.
- **One model works on one question.** Each model has its own cache, so a switch starts cold. The tier can
  still change from one question to the next, and once within one when the fast tier struggles (see Models).
- **Long conversations** start over from a summary, between two questions and never during one. The last brief
  and the last look at a page are forgotten with the rest, so the next ones are sent whole.
- **Notes on long runs are kept** in the database under a hash of the notes' version and instructions, the
  model, the task and the steps. Nothing about the question is in them, so later questions reuse them. A fork
  starts with its parent's steps, so it reuses its parent's notes up to the part where it was forked. Answers
  of a decision model are kept the same way, for exactly the same state.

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
`tools/delegate/` subagents, `decide/` decision models and `tools/read_run.rs` where their hints are added, `servers/` the MCP client and `tools/external.rs` its two tools, `spending.rs` the question's running total, `tools/import.rs` what ties an import to its
plan), `core/crates/shaked/kit/` (the built-in skills and subagents), `src/trace/` (reading a run as text), `src/library/` (docs search), `src/ops/{run,trial,docs,control}_ops.rs`
and `src/run_control.rs`. The evaluation is in [`eval/assistant`](../eval/assistant/README.md).
