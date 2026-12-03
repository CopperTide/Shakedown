# Changelog

## Unreleased

### Breaking

- **`Layer::project_dir` is now `Layer::project_home`**, answering a `ProjectHome`: a folder as before, or a
  `ProjectDb` the layer keeps projects in (every file read into memory, each change saved in one transaction).
  `ProjectState::current` and `change` are async, and `shakedown_project::Project` reads and writes through a
  `Store` (`open_in`, `init_in`; `open` and `init` still take a folder). Local projects are unchanged.
- **Agents must send their token to MCP and the model gateway.** Each agent's endpoints (from
  `POST /api/runs`, a suite's claim, or registering an agent) carry a `token`. Every call to that
  agent's `/mcp/...` and `/gateway/...` URLs must send it as `Authorization: Bearer <token>`; a call
  without it is refused 401, with a body that says so. The Python SDK sends it from
  `shakedown-sdk` 0.2.0. Upgrade older SDKs, and add the header to HTTP agents and anything else
  that calls those URLs itself.
- **`/api` answers loopback names only on a local shaked.** A tunnel reaches the token-guarded MCP
  and gateway URLs, never the API. `SHAKEDOWN_PUBLIC_URL` now only shapes the URLs handed out, and
  a local shaked with `SHAKEDOWN_ALLOWED_HOSTS` set refuses to start.
- **An `Authorization` header that is not a Bearer token is refused** instead of being read as the
  person at this machine. The scheme matches in any case (`bearer`, `Bearer`).
- **Deleting a project item that something uses is refused** (409 with `dependents`) unless the
  delete is sent with `cascade: true`, which deletes those too (a setup instead leaves the
  experiments that compare others).

### Added

- **Shipped example projects** (`SHAKEDOWN_EXAMPLES`): `project.examples` lists them and `project.add_example` adds
  one's worlds, scenarios, setups and experiments in one change, leaving out worlds whose package isn't installed
  and, on hosted, world data files (runs use the package's own data). Home shows them under **Examples**.
- **The sandbox template carries extra project repositories** (`build-template.sh` `EXTRA_PROJECTS`, e.g.
  CopperTide/ops-desks): their packages are installed and synced for offline runs.
- **Retry a run the platform failed.** A run that ended `infra_error` or `interrupted` (a provider error, a lost
  sandbox, shaked restarting) has **Retry** beside its ⋯, and its experiment's page has **Retry N runs** for all of
  them. A retry is a rerun from the run's start with no change, so it lands in the same experiment and counts there
  in place of the failure. A fork at the run's start of a run whose agents never began now starts right after the
  task's setup, keeping what the setup armed; a Claude Code or Codex agent that never began no longer refuses it.
- **The assistant can use the app.** With your screen shared, it reads the page you have open, opens pages, acts on
  them and points at controls while you watch (`app_look`, `app_open`, `app_act`, `app_point`). The page that asked
  does the work, with your access. A step that may save, start or delete asks first, and so does every step while the
  page has unsaved work. It never acts under Settings, on Get started or on Connect, never reads password fields, acts
  only on the page it planned for, and does each request at most once. Asked to show, filter, sort or find something,
  it does it on the page, also when nothing matches, and opens views that pages keep in their address (such as
  `/runs?scenario=27` or a run's event log filtered by outcome). A look says what the page is narrowed to and which
  tab or section is open. See [docs/assistant.md](docs/assistant.md#using-the-app).
- **Core tools.** The 25 operations most work needs are the assistant's own tools, set-up work included
  (`project_status`, `worlds_get`, `worlds_put`, `scenarios_get`, `scenarios_put`, `setups_get`, `setups_put`,
  `experiments_get`, `experiments_put`, `experiments_deploy`, `project_example`, `project_import_git`); the rest
  stay behind `find_operations`. `POST /mcp?tools=core` and `shaked mcp --core` list only these, for other agents.
- **`runs.control`** (`POST /api/branches/{id}/control`, `{action: pause|resume|stop}`): the same code as the pause,
  resume and stop routes, for the assistant and agents over MCP. The assistant always asks, naming the run, its
  status and its spending limit.
- **A project brief.** With a question, the assistant gets the project's items, its newest runs, the packages
  installed, the project's own skills, the kit files left out, and your memory of the project, at most 6,000 bytes
  in all, only when that changed since it last got it.
- **Skills and memory.** Seven built-in skills (`diagnose-run`, `improve-team`, `build-experiment`,
  `import-world`, `connect-agent`, `walk-through`, `write-a-skill`) and a project's own in `assistant/skills/`
  and `assistant/plugins/`, read by one loader that never follows a link and lists a bad file
  as a problem (`GET /api/assistant/kit`). A question starting with `/name` loads a skill, and the router can pick
  one. The assistant saves skills and its memory of a project folder (`GET`, `PUT
  /api/assistant/memory`; migration 12) only after you see the diff; these saves are never operations, so no other
  program can make them. Over MCP, the skills are prompts: a token gets the built-in ones only.
- **Settings › Assistant** shows and changes the assistant's memory of the project, and lists its skills with the
  files left out. Typing `/` in the question box lists the skills.
- **A web page elsewhere can't change anything** in a local Shakedown: every request to `/api` that isn't a `GET`
  answers 403 to another origin. Programs, pages on this machine and `SHAKEDOWN_CORS_ORIGIN` aren't affected.
- **Subagents.** With `delegate`, the assistant hands 1 to 3 tasks to subagents that work at the same time, each in
  its own context, and only read. Each has 10 model calls, $0.25 and 4 minutes, never the deep tier, and all share the
  question's $3.00; at a limit of its own, or after a model call that failed, it gets one last call to report. It
  keeps what it read when a model call fails, unless the provider refused the prompt as too long; a last call the
  provider refuses as it is (400) is made once more without the results. Each
  claim in a report says whether its quotes hold where they say: in a step of a run, in lines of the docs or in an
  experiment's results (`verified`, with a `page` for each quote that holds), and `checked` counts them. A quote must
  be two words or more (counted for languages without spaces too), more than a field with an id, and specific to its
  step, unless the claim is about it (`common: true`, as with an error that recurs). A quote found in many steps
  supports only a claim about its values, and a lone `"ok": true`, `"type"` or `"role"` field verifies nothing
  alone. Reports reach the assistant
  whole, as data, each in its share, cut by their fields; what was cut says `shortened: true`. One that fails fails no other, and stopping the answer stops them all. Subagents with
  one prompt start after the first one's answer begins, or after 15 seconds, so they read its cache entry. Four are built in (`trace-investigator`,
  `run-comparer`, `docs-researcher`, `experiment-analyst`); a project adds its own in `assistant/agents/`, saved with
  `kit_save` after you see the diff, and listed in the brief and in `GET /api/assistant/kit`. The tool item's
  `subagents` gives the panel a row for each. Options `delegate` and `warm` turn each part off for the evaluation.
  See [docs/assistant.md](docs/assistant.md#subagents).
- **MCP servers for the assistant.** A person connects servers over streamable HTTP (a URL, with an optional secret
  sent as a header) or stdio (a command with arguments and variables) with `/api/assistant/servers` (list, add,
  change, delete, test). They are kept in the database (migration shakedown 13), never in a project file. Secrets
  are sealed and never shown, and a new URL or command line removes them. The assistant finds tools with
  `tools_find` and calls one with `tools_call`; every call asks, with the server, the tool and all the arguments.
  Finding tools doesn't ask: adding or testing a server is your yes to that, and it may start the program and send
  the secret. A lost call is an unknown outcome and is never sent again by itself. Programs get a clean environment,
  without proxy or certificate settings (add them as the server's own variables), and are
  stopped after five idle minutes, on a change and when shaked stops, with what they started. Subagents and blind
  conversations never get these tools. See [docs/assistant.md](docs/assistant.md#other-tools-mcp-servers).
  In detail:
  - Once a call may have reached the server, only its own answer counts, or a status that turned it away before it
    was handled (400, 401, 403, 404, 405, 406, 413, 415, 422, 429: refused, and it may be made again). A 5xx, any
    other 4xx, a broken or unreadable stream, or a 404 to a reply leaves the call unknown, never "not taken".
  - A server's secret values are hidden in all that comes from it: errors, results, its tools, a program's output.
    Each text is hidden before it is cut, and the part of a value at the edge of a text cut before (a long body, a
    program's output) is hidden too, and so are values a server echoes as PHP or Go write JSON (`\/`, `&`). Of a
    program's variables only the secret ones are hidden: by name (`TOKEN`, `KEY`, `SECRET`, `PASSWORD`, `AUTH`,
    `COOKIE`, `CREDENTIAL`, or a part such as `DB_PASS`, `MYSQL_PWD` or `SENTRY_DSN`), a URL with a sign-in, or a
    value that looks random; `NODE_ENV`, `TZ` and paths stay. A name that is secret only by such a part keeps a path,
    or a host or URL without a sign-in, in view. How far a starting program got is its last whole line, never the
    start of a value. Keys and tool names are never changed: one that holds a secret is left out, and that is said.
  - Every text and time a server controls is bounded: error fields, error bodies (1 KB), a whole listing (60 s),
    the wait for a busy server (60 s), and a program that writes before it reads no longer holds a call. A first
    start has its own limit (3 minutes from Settings, 60 s from the assistant), and one that takes longer says what
    the program wrote last.
  - A program starts in an empty private folder of its own, never in shaked's; a command is a program name in
    `PATH` or an absolute path, and Settings' answer has `warnings` for an argument that looks like a relative path.
    Programs are stopped on SIGTERM and on an error too, none starts once shaked is stopping, and a group is killed
    before its program is reaped, also when shaked stops.
  - The card escapes what can't be seen, changes the direction or looks like something else in an identifier, an
    address, a path or a command (lookalike scripts such as Lisu and Cherokee too), quotes each argument of a
    command, and is pinned to the server's id as well as its version. Free text in any language stays readable.
    Right-to-left text, and a word made only of letters that look Latin (Greek `ΑΜΑΖΟΝ`), are also shown with every
    right-to-left letter escaped, in a third fact. The approval also gives both forms as fields of their own
    (`arguments`, `strict_arguments`); the panel draws them, and without either it offers no Send. A `tools_find`
    answer fits what the model reads.
  - A tool item has `outcome: "unknown"` when a call that changes something may have run without an answer
    saying so (also after a restart or the end of the answer).
  - A `PUT` keeps a variable's saved value with `null`, and removes the names left out, in one transaction. A
    header's name has at most 100 characters.
- **The answer goes on at the main tier** when the fast tier the router picked has three calls end in an error, or
  needs more than 8 model calls: once, and it says so. A tier fixed in the options never changes. This notice, and the one for a switch of provider, name the model in `switched: {tier, model}`.
  One model's thinking is never sent to another, and Claude that takes over mid-answer gets the open calls and
  results as words, so no call is left without the thinking that made it. Each result is then a `<call_result>`
  block that nothing in it can close, named as data in the instructions. With `routing: step`, a router's pick of
  Claude waits until the loop ends.
- **A question's $3.00 holds before each call, and it gets its last answer, with one known exception.** Every model
  call of the answer, its routers, the summary of a long chat, its subagents and the helpers that read runs first
  holds the most it can cost from the question's total, in one step. What the cache can still hold, counted from
  the start of the last call, is priced as a read. The answer's calls ask for at most 16,000 tokens, and its last
  call for at most 8,000, thinking included. Each call keeps back a last call at the dearest model the answer may
  use. A call for which that doesn't fit becomes the last, also right after a provider failed or when the prompt
  grew since the last check. When even the last call can't pay to read a step's results, it gets them shortened:
  first those of calls that read, to how they ended and 200 characters (or one line); only then those of calls that
  changed something or called a tool server, never below how they ended, the line that says you agreed and 200
  characters. The conversation keeps every result whole. A last answer that runs out of room keeps its words, with
  a notice that you can ask again to go on. **The known exception:** what is kept back counts on the provider's
  cache still being warm, so a step of more than about four minutes near the limit can leave the question without
  its answer. A call that is stopped or cut off counts at its estimate; one the provider surely didn't bill (no
  connection, 401, 429, 529) costs nothing, so the backup still answers. A router that times out before it says
  anything costs only its prompt. A model on OpenRouter that `docs/prices.toml` doesn't list, the routers too, is
  priced from OpenRouter's public list of its hosts, at the dearest host
  (`GET <base>/models/<author>/<slug>/endpoints`, with no key and nothing of the conversation). It is asked for at
  the start of a question, only for the models that question may use, and again after an hour. A question waits
  for it, at most 2 seconds, only when such a model may answer; a router's list comes in the background, so a
  question on Claude or a local model never waits. Any other model without a known price counts at Claude Fable's
  price; a free local model costs nothing. See [docs/assistant.md](docs/assistant.md#what-it-asks-first).
- **Decision models in the assistant: two experimental options, both off,** with no switch in the app. Jev 1.14
  answers fixed questions with probabilities through OpenRouter's decisions API (alpha), on your own OpenRouter
  key. With `step_checks`, `read_run` adds at most 5 lines after a failed run: where to look first, how likely that
  is, and which steps weren't checked. These are guesses and never evidence, and nothing is hidden because of them.
  **This sends the run's steps to OpenRouter and Jev's host**, also if you use Claude directly. With
  `decide_skill`, Jev chooses the skill beside the router, from the router's input (with `fast_router: true`, that
  input then goes to OpenRouter too). Each call first holds the most it can cost, and a reported cost above that
  isn't believed. A failure, a slow call or an unexpected answer never stops the question. Kept answers are used
  only for the base URL and the dated model version that gave them, a skill named `None` isn't offered beside
  `none`, and a long run's checks are made on a thread of their own. The plan item can have `skill_by`, and the end
  item `decisions`. An option that is off isn't saved with a conversation, so an older shaked still opens it. Text
  a tool read can't pass for the hints: `<step_checks` in it is made inert, also with both options off. Apart from
  that, requests with both off are the same byte for byte. See
  [docs/assistant.md](docs/assistant.md#decision-models).
- **An import from git is tied to its plan.** The assistant can confirm one only with the full commit that its plan
  named. For everyone, a full SHA as `ref` imports exactly that commit or nothing.
- **The assistant is an agent.** It sees what you see, reads runs step by step, tests fixes against a control,
  starts experiments, edits project files and cites the docs. It asks inside the answer before it changes files
  (as the project's settings say), starts runs or deletes, then goes on with the result. Answers are worked on
  by shaked, and conversations are kept (migration 11, personal use only). It replaces
  `POST /api/assistant/chat`, and isn't available where shaked serves others yet. See
  [docs/assistant.md](docs/assistant.md).
- **Runs, forks, comparisons and the docs are operations**, so any agent has them over MCP: `runs.list`,
  `runs.overview`, `runs.steps`, `runs.find`, `runs.state`, `runs.compare`, `runs.start`, `runs.fork`, `experiments.start`,
  `experiments.results`, `docs.search` and `docs.read`. `SHAKEDOWN_DOCS` adds folders to the docs search.
- **A fork can be given its own spend cap.** `POST /api/branches/{id}/fork` takes `max_cost_usd` (a positive
  number; 400 otherwise), the fork's limit on its own spend from the fork point, and "Change and rerun" has a
  **Spend cap (USD)** box that shows the run's cap while empty. Without one a fork keeps its parent's limit, as
  before (a fork of a fork now keeps its parent's own, not the run's). `GET /api/branches/{id}`'s
  `budget.max_cost_usd` is the branch's own limit, and the run page shows it as **Spend cap** with the spend of it.
  The Python SDK's `Branch.fork` and `Rewind.fork` take `max_cost_usd`.
- **HTTP agents on the stepped clock.** An `http` agent (`shakedown-agent/1`) can now be a member or the lead of
  a dispatch team, so a scenario on the stepped clock runs it. Each turn is one `run` POST, as before, with a
  token for that turn only and a new `turn` object: `{n, reason, lead, mail, clock}` (why it was woken, its mail
  with a world's alerts, the world clock). The answer may say `text`, what the agent says at the turn's end. The
  world waits while the agent works and moves on once it answers; forks and rewinds start a new session from
  the fork point. Additive: an agent that ignores `turn` works as before ([agents.md](docs/agents.md#turns-dispatch-runs-and-the-stepped-clock)).

- **Start from an example.** `project.example` (`POST /api/project/example`, MCP `project_example`) adds one small,
  real example to the project: a world on the built-in `retail` benchmark, a scenario (one customer ticket), an
  agent setup on the caller's newest working model key and a one-setup experiment ready to deploy. It works in a
  folder and in a hosted project, answers what it would write unless `confirm`, and is 409 when any of its ids is
  taken (nothing is overwritten). The content is data in `core/crates/shaked/example/`. Home offers it while the
  project has no worlds, then opens the experiment.
- Typed experiment deployments use design-row identity, keeping equal slugs in different projects separate.
- Hosted project menu and New project dialog when the layer advertises `projects`. Editors send
  loaded item/settings revisions so stale writes are refused with a reload message.

- Per-kind project storage through `Snapshot` and `ChangeSet`, with transactional row revision
  checks and history for typed homes. Default file homes remain unchanged. Project export/import
  operations use a base64 file map; project and item history operations expose recent changes.

- **Tables for a project's state (used by opt-in typed homes).** Migration shakedown 10 adds `projects`,
  `project_scenarios`, `project_setups`, `project_setup_files`, `project_experiments`, `project_changes`,
  `project_change_items` and `project_imports`, plus `experiments.project_experiment_id`. Each item's row keeps its
  file's contents as JSON, with a revision so a stale write is refused, and a delete only marks the row. The store
  reads and writes them (`store/project_items.rs`, `store/project_history.rs`). Projects still live in their folder.

- **Install a runtime from the app, and build a world from scratch.** **Build → Runtimes** installs the package that
  runs a world from a git URL (optionally one folder of the repo) or an uploaded `.zip`/`.tar.gz`: its Python
  dependencies with uv, its packages registered, and each package's conformance check (`shakedown-part-check`) shown.
  Each install lists its source, packages, versions, check and the worlds it runs, with Check again, Update and Remove
  (refused while a world uses it, naming the worlds). The app warns that a runtime is code that runs on this machine;
  a hosted shaked refuses installs (403), as it refuses Import from git. **New world** picks an installed runtime, the
  world's Runtime section can install one, and shaked starts with no benchmark when none is
  chosen, so a fresh Shakedown with nothing installed is built from the app alone. API `GET/POST /api/runtimes`,
  `POST /api/runtimes/{id}/check`, `DELETE /api/runtimes/{id}`; MCP `runtimes_*`.
- **Worlds run from their own data files.** The world's Data section uploads JSON, CSV, YAML or text files (10 MiB
  each) into its folder through the project store, views JSON records as tables where a value is edited in place,
  replaces and deletes them (`worlds.data_put`, `worlds.data_delete`). Files marked "Every run starts from this" reach
  every part of each run as `world_data` in its `start` config, and the benchmark in `gold_actions` and `score`
  (protocol: [World data](docs/protocol.md#world-data)); the data's digest names the base and gold saves and joins each
  part's recorded fingerprint, and forks keep the data their run started on. The kits read it:
  `shakedown_part::world_data` (Rust) and `shakedown_part.worlddata` (Python). A world without data runs as before.
  A hosted shaked refuses to deploy a world that has start data (409) until sandboxes can fetch it.

- **Get started can't be skipped.** Until a project, a model, a world, agents and a first scenario exist (read
  from shaked, never the browser), every page sends you to Get started; **Ready** opens the rest. Connections &
  models, the item editors the steps open and the account menu stay reachable meanwhile. "Skip for now" is gone.

- **Switch runs from the run page, and compare three or more.** A run of an experiment has a folded switcher under
  its header: hop to the previous or next run, or open it for every setup's runs and this run's reruns. Tick
  runs there and **Compare** opens `/compare?branches=a,b,c`: a column per run with the best of each row in
  bold, and where each run first leaves the first one, built from the pairwise compare (no API change).
- **Previous and next step buttons.** The step panel on the run page and the process view, and Run once's step
  drawer, have ‹ › buttons with where the step sits ("12 of 340"), the same moves as ←/→. Arrow keys no longer
  also move the step while a tab has focus.
- **The event log shows each step's whole text, and the step panel renders Markdown and can go full width.**
  The detail column comes last and wraps the full text: a tool call's arguments, a model call's reply (or its
  model and tokens), a message in full. In the step panel, messages, reports and other prose render as
  Markdown (JSON stays JSON), and **Full width** gives the step the whole page; **Side panel** or Esc puts it
  back. The process view's step panel has the same toggle.
- **A scenario's page lists its experiments in their own section.** Experiments (N) lists every experiment
  that plays the scenario, sub-experiments under their parent, each with a link and whether it has run.
- **Experiments show whether they ran.** The experiments list has a Status column: has results, running, ran
  with no results, or not run yet, read from each experiment's deployments. Filter by status, and sort with
  the ones that have results first or by the last deployment.
- **Analytics.** A new Analytics page (sidebar, under Experiments) shows figures across runs: runs, passes, pass
  rate, total cost, cost per passed run and median run time; pass rate over time per setup or model; cost per run
  against pass rate, one dot per setup or model; and a sortable setup × scenario leaderboard. Filters (7, 30 or 90
  days or all time, world, scenario, setup, model) stay in the address, and a dot or a row opens its runs (the runs
  list now takes `setup`, `scenario`, `model`, `from` and `to`). The same figures are `GET /api/analytics/summary`
  and the `analytics.summary` operation for the assistant and MCP. Each ended branch's figures are worked out once
  by a background job and kept in the new `branches.stats` column (migration 7), old runs included. See
  [docs/analytics.md](docs/analytics.md).
- **Search every run's steps.** Analytics › Search (or the ⌘K palette's *Search every run's steps for …*) finds
  any step across runs by its words: reasoning, messages, reports and delegations, tool calls' names, arguments,
  results and errors, checks. Results come newest first, grouped by run, each with a snippet of the match; Kind and
  Agent chips narrow them, and a click opens the run page at that step. The same search is
  `GET /api/analytics/search` and the `analytics.search` operation for the assistant and MCP. A full-text index on
  the events (migration shakedown 8, an expression GIN index: no table rewrite) keeps it fast. See
  [docs/analytics.md](docs/analytics.md#search).
- **Explore.** Analytics › Explore answers your own questions about runs. The builder takes measures (runs, pass
  rate, cost, input, output and cached tokens, model and tool calls, refusals, errors, run time, thinking time,
  steps) by up to two dimensions (agent, model, setup, scenario, world, experiment, tool, step kind, day), filtered
  by time, experiment, setup and agent, as a table and a bar, stacked or line chart; every value drills through to
  the runs or steps behind it. The SQL tab runs one read-only `SELECT` over documented views (`runs`, `steps`,
  `model_calls`, `tool_calls`, `agents`) behind a SQL parser's check, a read-only transaction with a 5 s timeout, a
  pinned search_path and a role that can read only those views, with a chart toggle and CSV download. Views of
  either kind can be saved by name. All of it is the `explore.*` operations, so the assistant and MCP get it too.
  Migration shakedown 9 adds `call_usage` (one lean row per model call, kept by the analytics job: no call body is
  ever read), `saved_views`, the `explore` views and the `shakedown_explore` role; branch figures move to version 3,
  so each ended branch is worked out once more after the upgrade. A hosting layer with row-level security gives the
  explore views an owner its policies cover, since a view reads its tables as its owner. See
  [docs/analytics.md](docs/analytics.md#explore).
- **Observability.** Settings → Observability sends every run as an OpenTelemetry trace (OTLP/HTTP protobuf) to
  Langfuse, Arize Phoenix or any OTLP collector: run, branch, agent turns, model calls (GenAI semantic conventions
  and OpenInference), tool calls with rows read and written, reasoning and the check; content only where the target
  takes it. Exports are queued, sent from the record once a branch ends, retried with backoff, and can be asked for
  (`POST /api/branches/{id}/export`, `runs.export`). `GET /metrics` serves Prometheus text; an OTLP target can also
  get OTLP metrics. An agent's own OTel SDK can send its spans to `/otlp/{branch}/{agent}/v1/traces` (each agent's
  endpoints carry `otlp_url` and `OTEL_EXPORTER_OTLP_*` in `env`); they are kept as a new `spans` event. Model
  calls now record `duration_ms`. Migration shakedown 6. See `docs/observability.md`.
- **Product analytics in hosted Shakedown.** Served under `/sd/` by CopperTide's gateway with a PostHog key,
  the UI starts PostHog: the person by id, their org as a group, masked autocapture and session replay,
  page addresses as route templates, and named steps of the core flow (never names or content). A local
  shaked never loads PostHog, nor does a browser with Global Privacy Control or Do Not Track on.
- Delete for worlds, scenarios, setups and experiments in the app, on each editor page and list
  row: the dialog lists what uses the item, then deletes it only if unused or with everything that
  uses it. `<kind>.dependents` previews the same over HTTP, MCP and the assistant.
- Deleted project files go to `.shakedown/trash/` and come back with Undo (`project.restore`); a
  cascade is planned and checked before anything changes, and refused if what uses the item changed
  since the preview (`expect`). The assistant's delete card shows the same choice as the dialog.
  Undo never overwrites a later edit, relinks a deleted experiment's runs, and is also under
  Project settings → Deleted files.
- World groups: an optional `group` in `world.yaml` (e.g. the customer). The Worlds page and the
  sidebar list worlds under their groups; set a group in the world's Overview, drag a world onto a
  group, or rename a group from its header (`worlds.rename_group`).
- The Worlds page opens each world onto its scenarios and their experiments; a world's page lists
  its scenarios, a scenario's page its experiments, and an experiment's page shows
  World › Scenario › Experiment.
- API tokens (`sd_`), capped by read, run or admin; made in Settings, in the API, or with
  `shaked token create`. The SDK reads one from `SHAKEDOWN_TOKEN`.
- A layer interface for embedding shaked (`docs/embedding.md`). Every way a run starts (a run, a
  suite, an experiment, a suite's claim) is admitted and metered through it.

### Changed

- **Fewer settings: the assistant always asks first.** Project settings no longer has Permissions. Every edit
  shows its change first (`edit: apply_then_tell` is gone), and every run or spend asks (the `spend` setting, with
  its daily cap, was stored but never enforced). `shakedown.yaml` files and project rows that still say either
  load as before and behave as diff-first; the file no longer writes `permissions`. The conversation options
  `brief` and `escalate` are gone too: the project brief is always sent and a struggling fast tier always hands
  over. Conversations saved with them still open. The remaining options are evaluation settings, described in
  [`eval/assistant`](eval/assistant/README.md#options).
- **The assistant's $3.00 per question is simpler.** Each call still holds a cautious estimate before it runs, and
  settles at its real cost. Gone: pricing tokens as cache reads while the provider's cache may be warm, OpenRouter's
  per-host price lookup (a model without a table price is held at Claude Fable's, then charged what the provider
  reports), the room kept back for a last answer, and the shortened results a last call was sent. Near the limit the
  next call is still made the last, with a shorter answer; when not even that fits, the question stops with a
  notice. Opus with a 150,000-token prompt gets 14 calls before its last instead of 17.

- **One design spec for the whole UI** (`ui/DESIGN.md`): five text sizes (nothing under 12px; body 16px on phones), the 4px spacing scale, 4px and 8px corners, one filled button per screen, tabs for views (Watch / Timeline / Compare, Settings pages), cards only for things you open (sections are headings and dividers), failures first with passes folded, Lucide icons for every status mark, copper only for selection, green only for passed. Buttons and inputs are 44px tall on phones; form errors sit under their field and say how to fix them. ESLint rejects sizes off the scale.
- **Needs a human is one line**: a chip per moment (Message #1606) that opens its step; the message shows on hovering the chip and in full in the step panel.
- **No heavy scrollbars**: tab rows, chip rows and the builder's steps scroll sideways with no scrollbar; every other scroll area has a thin scrollbar in the theme's line colour.
- **The event log is compact by default**: one line per step, the whole text on hover; **Full text** wraps it.
- **Less text on screen**: help sentences under fields, switches, empty states and errors show on hovering (or tapping) the label or title instead of always (`Hint`); cards keep a short data line and take explanation as `hint`.
- **Quieter shell, Home, Get started, Settings, Runtimes, Connect and Ask**: subtitles, helper lines and policy notes moved onto their titles and labels (hover or tap); the key promises on Get started show on hovering **Your keys stay yours**.
- **Quieter runs and experiments**: the run page, its step panel, Agent and Coordination tabs, Process, Compare, Run once, the runs list, AI review and experiment results show names, figures and results; chart captions, legends, how-to sentences and review reasons moved into hints on their titles.
- **Compare drops the differing-rows diff**: Details shows the steps strip, each side's figures and the first differing step; the per-row JSON diff of the final worlds is gone. `GET /api/compare` still returns `differing_rows`, and comparing three or more runs still counts them.
- **Quiet editors**: the Worlds, Scenarios and Agent setups lists and editors, the world builder, the connector catalog, Team and the import and delete dialogs show titles, labels, data and buttons; each section's and field's explanation moved onto its heading or label, and long notes fold under `<details>`.

- **A simpler web app.** The Analytics page (Overview, Search, Explore) is gone from the UI, with its sidebar item
  and the ⌘K palette's *Analytics* and *Search every run's steps*; `/analytics` opens Experiments. The figures,
  step search and Explore stay as the `analytics.*` and `explore.*` operations and their API, for the assistant
  and MCP ([docs/analytics.md](docs/analytics.md)).
- **The sidebar shows only the core:** Home, Experiments, Worlds, Scenarios, Agent setups, plus Get started and
  Settings. Settings has three tabs: Connections & models, Project settings and Advanced, which links Runtimes,
  Observability, API tokens and Connect an agent. Runtimes is also a world's Runtime section's *Manage runtimes*;
  Connect an agent is also a button on Agent setups. Every address still works.
- **Experiment pages lead with results.** An experiment file's page shows its runs first and folds its configuration
  (a one-line summary; open, the editor) instead of Overview, Runs and Settings tabs. An experiment's results page
  gains a folded Configuration under the checks: seed, world time window, spend cap and each setup's agents.
- **Every request of the assistant is 3,372 bytes longer,** also with no tool server connected: its instructions and
  tool schemas went from 64,375 to 67,747 bytes. The tools `tools_find` and `tools_call` take 1,325 bytes of that,
  the instructions 1,931 more, and `delegate`'s text and the list's punctuation 116. They never change, so Claude's prompt cache pays for them once per conversation; a
  local model without a cache pays for them on every call.
- **The assistant knows the list prices of OpenAI's models called directly** (`docs/prices-assistant.toml`): the
  Standard tier's text models, from OpenAI's pricing page of 30 November 2026, with the long-context rates above
  272,000 input tokens. Runs, their spending limits and their metrics don't use them: an agent of a run may ask for
  a dearer service tier. The assistant's limit counts them at their own price: GPT-5.1 and GPT-4.1 mini get
  all 39 calls before the last, also at 150,000 tokens. A model called directly that neither file lists is held
  at Claude Fable's price under the new limit, so it gets few calls (9 before the last at 20,000 tokens, none from
  60,000).

### Fixed

- **The Python SDK's tests deleted the app's saves.** They start a shaked of their own on the same Postgres, and
  its startup cleanup dropped every save its database doesn't name: all of them. Recorded steps stayed, but
  forks from them and looking up rows failed. The tests now keep their databases in a namespace of their own.

- **An emptied model box in "Change and rerun" keeps the agent's model.** It sent an empty model, which reset the
  agent to its provider's default (DeepSeek on OpenRouter) instead of the model the run used. The box now shows the
  agent's model while empty; only a new mode or provider takes that one's default.
- **An `http` agent's own model calls are held to the run's spend limit.** Its calls through the gateway were
  priced into the estimate but never refused, so it could spend past `max_cost_usd` (or
  `SHAKEDOWN_MAX_COST_USD`) until its run ended. Now the gateway refuses its next call (402, recorded once as
  `budget/limit_reached`) and the run ends `budget_exceeded`, scored, on every runner.
- **A fork inside a stepped world's move keeps what was due at its clock.** A fork at an alert (or between a
  `clock/advance` and the events it brought) dropped the events due exactly at the fork clock, so the alert never
  woke the fork's lead. The fork now raises them again.

- **An HTTP agent that answers without its own figures is costed from its gateway calls.** Its tokens and cost
  used to show as zero and unknown ("tokens only") though every model call through its `gateway_url` was
  recorded with the provider's cost; those calls now count. A fork that moves back to an HTTP agent's start says
  so, instead of naming only Claude Code and Codex.

- **Switches are Radix's Switch** (`@radix-ui/react-switch` 1.4.1, beside the Radix dialog, menus, tabs and tooltips already used), styled in our colours, instead of a hand-made button.

- **Setup is the project and a model key, both done in Get started**: the key is added on the model step itself (no trip to Settings), and once both are done Shakedown opens. Worlds, agents and scenarios no longer hold the app shut or send you back and forth.

- **Get started moves on by itself**: it opens on the first step not done and goes to the next one when a step is done, rather than staying on "Your project is ready".
- **A key's name can't be refused for its letters**: the Name field turns what you type into lowercase letters, digits, `-` and `_` ("OpenRouter Key" becomes `openrouter-key`), and a new key is named after its kind until you name it.

- **Switches show their knob**: it sat off the right edge (the button centred it) and was dark on dark, so an on switch looked like a plain green pill.

- **Creating a hosted project with git answers 400, not 500, and Get started no longer offers git there.**
  A project kept in a database cannot be tracked with git; `POST /api/project` with `git: true` now says so
  with a 400. `GET /api/project`'s 409 (no project yet) carries `folder`, whether a project made here is a
  folder on disk, and **Track with git** shows only when it is.

- **←/→ and the step buttons stay on the selected agent's lane**: they go to that agent's previous or next step, not the next step by anyone. ↑/↓ still move through every step in order, and the buttons say whose steps they move through (‹ Planner · 4 of 37 ›).

- **Connector logos are in their brand colours** in the world catalog, not black (Simple Icons' brand colours).

- **Re-importing a repo removes what the repo no longer has.** A re-import kept every setup, experiment,
  scenario and world an earlier import wrote, even once the repo had dropped them. Now an item the last import
  wrote that the repo no longer has is removed (to the project's trash, so it can be restored) when it is
  unchanged since, nothing left in the project uses it and no other import holds it; one you changed, or still
  use, is kept and the plan says why. Items you made in the project, and runs, are never removed.
- **A rate limit (429) no longer ends a run in seconds.** The API-mode agent loop tried a 429 three times over
  about 7 s, too short for a per-minute limit such as OpenRouter's 20 requests a minute on a new account, so a
  team with two agents on one model ended `infra_error`. A 429 is now tried up to 6 times, each after the
  provider's `retry-after`, else the time until its limit resets (its `x-ratelimit-reset`, also read from
  OpenRouter's error body), else 1 s doubling, at most 30 s. The timeline marks each rate-limited try as
  `Model call rate-limited (429)`, and a call that still fails says `rate-limited by the model provider (7 tries
  over 61 s)` before the provider's message.
- **A fork at the step where an alert woke the lead now wakes it with the alert again.** On a stepped clock,
  forking a dispatch run at the lead's wake for a world's alert restarted the lead idle: the alert was not
  delivered again and the world ran to its horizon with no one deciding (forking one step later worked). The
  fork now delivers an alert the lead had not been woken with, as it delivers mail, so the lead acts on it with
  the fork's changes.
- **Compare shows only the rows the two runs have.** The outcome table read a fixed list from one
  world (valid plan, orders on time, transport cost), so other worlds' runs showed rows of "–".
  Its rows now come from the runs: checks passed, safety violations when a check is a safety one, a
  row per figure a check measured (Total cost, Late orders, ...), the twin's KPIs when there is a
  twin, agent cost, and escalations when an agent asked for approval.
- **Claude Code, Codex and the AI reviewer get an allowlisted environment.** Of shaked's
  environment they now get only `PATH`, `HOME`, `USER`, `LOGNAME`, `SHELL`, `LANG`, `LC_*`, `TERM`,
  `TZ`, `TMPDIR`, `XDG_*`, `SSL_CERT_FILE`, `SSL_CERT_DIR`, `NODE_EXTRA_CA_CERTS` and their own
  vendor's key. Before, a denylist let through the vault key, endpoint credentials
  (`SHAKEDOWN_AGENT_*`), AWS credentials, object-store secret keys, `GH_TOKEN`, `HF_TOKEN` and any
  other token, secret or password, and a parent `ANTHROPIC_AUTH_TOKEN` reached the gateway as a
  bearer token on routed runs. Proxy settings (`HTTPS_PROXY` and the like) no longer reach them
  either.
- **Shared saves of unrelated hubs are no longer made one at a time.** The lock that makes each
  base and gold save once is now per hub saves folder and name, so runs on different hubs stop
  queueing behind each other.
- **A shaked that runs packages only in sandboxes refuses a run or a fork before starting
  anything**, with 403 and the reason (a fork answered 500). The check now comes before the
  benchmark is described and the world planned (which started their package programs), and
  before the run or branch is recorded.
- **A sandbox's chat call that takes its run past the limit stops the branch even when the call
  can't be recorded.** The gateway used to answer 500 without stopping it, so the branch ran on
  until its next call.
- **Claude Sonnet 5.5's cache reads are listed at $0.10 per million tokens**, its list price,
  not $0.20.
- **Open agents' chat calls to Claude are priced at the cache rates.** The Claude adapter's
  canonical usage now keeps the cache-write and cache-read counts, so a cache hit is no longer
  charged (and metered) as fresh input, 10 to 40 times its price. The Bedrock adapter keeps them
  too, but `docs/prices.toml` lists no Bedrock prices yet, so Bedrock calls stay unpriced.
- **A dispatch run's open agents can name your stored keys (`key:<name>`).** Their sessions now
  resolve providers with the caller's keys, as other runs do, instead of the environment's only.
- **An open agent on Claude ends with a known cost.** Its end now sums its calls at the list price
  the gateway charges them (cache rates included), labelled `list_price_estimate`, instead of
  `unknown`. On a provider `docs/prices.toml` lists no prices for (Bedrock and OpenAI, for now)
  the cost stays `unknown`. A branch's metrics label such a cost `list-price estimate`, not
  `reported`.
