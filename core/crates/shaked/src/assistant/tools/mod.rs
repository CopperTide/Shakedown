//! What the assistant can do. The core operations ([`ops::CORE`]: runs, experiments, the docs
//! and the project's items) are tools of their own, since most work needs them. Every other
//! operation is found by what it does and called by name ([`catalog`]): a list of all their
//! schemas would fill every prompt. A few tools exist only here: reading a whole run, testing a
//! fix, waiting for runs, reporting a diagnosis whose evidence is checked, using the app the
//! person has open, loading and saving skills ([`kit`]), handing tasks to subagents that only
//! read ([`delegate`]), and finding and calling the tools of MCP servers a person connected
//! ([`external`]).

pub(super) mod app;
mod catalog;
mod delegate;
mod diagnosis;
pub(super) mod external;
mod import;
mod kit;
mod stakes;
mod test_fix;
mod wait;

use std::sync::{atomic::AtomicBool, Arc, Mutex};

use serde_json::{json, Value};
use tokio::sync::watch;

use super::{
    hands::Tab,
    llm::{Model, BAD_INPUT},
    models::Models,
    notes::Reader,
    options::{NotesMode, Options, Tier},
    prompt,
    session::Session,
    spending::Spending,
    transcript::Subagent,
};
use crate::{
    app::AppState,
    auth::Caller,
    ops::{self, mcp, Access, Agreed, OpCtx, Operation},
    text::cut,
    trace::Trace,
};

pub use delegate::DELEGATE;
use diagnosis::DIAGNOSIS;
pub use stakes::Stakes;

/// The operations that are tools of their own under `options`, in the order the model sees
/// them: all of [`ops::CORE`], or (with `core: false`) the first ones only. A blind evaluation
/// gets only those too: the project's items say which disruptions were planted.
fn direct(options: &Options) -> &'static [&'static str] {
    match options.core && !options.blind {
        true => &ops::CORE,
        false => &ops::CORE[..ops::CORE_FIRST],
    }
}

/// The most of a result the model is sent, in bytes.
pub const MAX_RESULT: usize = 30_000;
/// The largest result a page is sent whole, in bytes of JSON.
pub const MAX_SHOWN: usize = 40_000;

pub const READ_RUN: &str = "read_run";
pub const TEST_FIX: &str = "test_fix";
pub const WAIT: &str = "wait_for_runs";
const FIND: &str = "find_operations";
const USE: &str = "use_operation";

/// What a call came to. The model calls a tool makes itself count in the question's spending
/// as they end.
pub struct Outcome {
    /// For the model: the result, or the error.
    pub text: String,
    /// For the person: what to draw.
    pub shown: Value,
    pub ok: bool,
    /// The call may have done something, or all of it, but no answer says so.
    pub unknown: bool,
}

impl Outcome {
    fn of(result: Result<Value, String>) -> Outcome {
        match result {
            Ok(v) => Outcome {
                text: cut(&v.to_string(), MAX_RESULT),
                shown: v,
                ok: true,
                unknown: false,
            },
            Err(why) => Outcome::error(why),
        }
    }

    /// A call that failed. Its error is cut to [`MAX_RESULT`], whoever wrote it.
    pub fn error(why: impl Into<String>) -> Outcome {
        let why = cut(&why.into(), MAX_RESULT);
        Outcome {
            text: format!("Error: {why}"),
            shown: Value::String(why),
            ok: false,
            unknown: false,
        }
    }

    /// A call that may have done something, though no answer says so: `why` says what to do.
    pub fn unknown(why: impl Into<String>) -> Outcome {
        Outcome {
            unknown: true,
            ..Outcome::error(why)
        }
    }
}

/// What a tool is, which decides how its calls run. Every tool that is offered has one; a name
/// without one is refused, never run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// It only reads, so it runs beside others without asking.
    Reads,
    /// Testing a fix: it asks, with what the reruns would use.
    TestFix,
    /// An operation, directly or through `use_operation`: what it needs depends on its access.
    Operation,
    /// Using the app: one page, one call at a time, in the order the model made them.
    App,
    /// Saving or deleting a skill, a subagent or the memory: it always asks, with a diff.
    Kit,
    /// Calling a tool of an MCP server: it always asks, with the server, the tool and all the
    /// arguments, since whatever it sends leaves shaked.
    External,
}

/// The kind of tool `name`, under `options`; `None` for one that isn't offered.
fn kind(options: &Options, name: &str) -> Option<Kind> {
    let blind = options.blind;
    match name {
        READ_RUN => (options.notes != NotesMode::Off).then_some(Kind::Reads),
        WAIT | DIAGNOSIS | kit::LOAD => Some(Kind::Reads),
        FIND => (!blind).then_some(Kind::Reads),
        // Its subagents only read, and each of their calls is checked again when it runs.
        DELEGATE => options.delegate.then_some(Kind::Reads),
        TEST_FIX => Some(Kind::TestFix),
        USE => (!blind).then_some(Kind::Operation),
        kit::SAVE | kit::DELETE => (!blind).then_some(Kind::Kit),
        // Listing a server's tools was agreed to when the person added it.
        external::FIND => (!blind).then_some(Kind::Reads),
        external::CALL => (!blind).then_some(Kind::External),
        _ if app::NAMES.contains(&name) => (!blind).then_some(Kind::App),
        _ => (mcp::by_tool(name).is_some_and(|op| direct(options).contains(&op.name)))
            .then_some(Kind::Operation),
    }
}

/// The operation a call is of under `options`, and its input: directly, or through
/// `use_operation`.
fn operation(options: &Options, name: &str, input: &Value) -> Option<(&'static Operation, Value)> {
    if name == USE && !options.blind {
        return catalog::called(input);
    }
    let op = mcp::by_tool(name).filter(|op| direct(options).contains(&op.name))?;
    Some((op, input.clone()))
}

/// True for a call that only reads under `options`: it runs beside others, and stopping it
/// changes nothing.
pub fn only_reads(options: &Options, name: &str, input: &Value) -> bool {
    match kind(options, name) {
        Some(Kind::Reads) => true,
        Some(Kind::Operation) => {
            operation(options, name, input).is_some_and(|(op, _)| op.access == Access::Read)
        }
        Some(Kind::TestFix | Kind::App | Kind::Kit | Kind::External) | None => false,
    }
}

/// The tools as the model is offered them under `options`. New ones come after all the old
/// ones, so the cached prompt before them stays the same.
fn specs_of(options: &Options) -> Vec<Value> {
    let (first, later) = direct(options).split_at(ops::CORE_FIRST);
    let operations = |names: &[&str]| -> Vec<Value> {
        let found = names.iter().filter_map(|name| ops::find(name));
        found.map(of_operation).collect()
    };
    let mut out = operations(first);
    out.extend(own_specs(options));
    out.extend(operations(later));
    let (load, kit) = kit::specs();
    out.push(load);
    if !options.blind {
        out.extend(kit);
    }
    if options.delegate {
        out.push(delegate::spec());
    }
    // A blind evaluation measures the assistant alone.
    if !options.blind {
        out.extend(external::specs());
    }
    out
}

/// The tools of the assistant's own that came first, and the app's.
fn own_specs(options: &Options) -> Vec<Value> {
    let mut out = vec![];
    if options.notes != NotesMode::Off {
        out.push(spec(
            READ_RUN,
            READ_RUN_ABOUT,
            json!({
            "branch": {"type": "string", "description": "The branch to read."}}),
            &["branch"],
        ));
    }
    out.extend([test_fix::spec(), wait::spec(), diagnosis::spec()]);
    // Other operations can read the record as it is, and so can a page of the app, so a blind
    // evaluation has neither.
    if !options.blind {
        out.extend(catalog::specs());
        out.extend(app::specs());
    }
    out
}

/// Where a running call says how far it is.
pub struct Told<'a> {
    /// What it does now, in a few words.
    pub doing: &'a (dyn Fn(String) + Sync),
    /// For `delegate`: a row per subagent, all of them each time one changes.
    pub subagents: &'a (dyn Fn(Vec<Subagent>) + Sync),
}

/// What a call needs before it runs.
#[derive(Debug, PartialEq)]
pub enum Needs {
    Nothing,
    /// The person's yes.
    Yes(Proposal),
    /// It can't run, and why.
    Refused(String),
}

/// What the person decides on. A yes counts only while a new proposal is the same.
#[derive(Debug, PartialEq)]
pub struct Proposal {
    pub access: &'static str,
    pub diff: Option<String>,
    pub stakes: Stakes,
    /// Exactly what runs after the yes.
    pub input: Value,
}

/// The tools of one answer. A copy works on a call in a task of its own, so stopping the answer
/// never leaves approved work half done.
#[derive(Clone)]
pub struct Toolbox {
    pub state: Arc<AppState>,
    pub caller: Arc<Caller>,
    pub options: Options,
    /// The models of the answer: the fastest reads runs, and subagents use their tier's. They
    /// are others once the answer goes on with another provider.
    pub models: Arc<Mutex<Models>>,
    /// What the question has used so far, subagents included.
    pub spending: Spending,
    /// True once the person stopped the answer: work in several parts starts no further one.
    pub stopped: watch::Receiver<bool>,
    /// What the person agreed to, for the call that waited for them.
    pub agreed: Option<Arc<Agreed>>,
    /// The conversation: what waits for a page, and the last look the model was given.
    pub session: Arc<Session>,
    /// The tab that asked, which does what the app tools ask for.
    pub tab: Tab,
    /// True once that tab didn't take a request in time. Each answer starts with a new one.
    pub page_missed: Arc<AtomicBool>,
}

impl Toolbox {
    pub fn ctx(&self) -> OpCtx<'_> {
        OpCtx {
            blind: self.options.blind,
            agreed: self.agreed.clone(),
            ..OpCtx::as_caller(&self.state, self.caller.clone())
        }
    }

    /// These tools for a call the person agreed to as `proposal`.
    pub fn after_yes(&self, proposal: &Proposal) -> Toolbox {
        let agreed = Agreed {
            diff: proposal.diff.clone(),
            files: proposal.stakes.files.clone(),
        };
        Toolbox {
            agreed: Some(Arc::new(agreed)),
            ..self.clone()
        }
    }

    fn is_stopped(&self) -> bool {
        *self.stopped.borrow()
    }

    /// The model of `tier`.
    fn model(&self, tier: Tier) -> Model {
        let models = self.models.lock().unwrap_or_else(|e| e.into_inner());
        models.at(tier).clone()
    }

    fn helper(&self) -> Model {
        let models = self.models.lock().unwrap_or_else(|e| e.into_inner());
        models.helper().clone()
    }

    /// Works with `models` from now on.
    pub fn use_models(&self, models: &Models) {
        let mut now = self.models.lock().unwrap_or_else(|e| e.into_inner());
        *now = models.clone();
    }

    /// The tools as the model is offered them. The list depends only on the options, so it
    /// stays the same for a whole conversation.
    pub fn specs(&self) -> Vec<Value> {
        specs_of(&self.options)
    }

    /// True for a tool the model is offered.
    pub fn offers(&self, name: &str) -> bool {
        kind(&self.options, name).is_some()
    }

    fn operation(&self, name: &str, input: &Value) -> Option<(&'static Operation, Value)> {
        operation(&self.options, name, input)
    }

    /// True for a call that only reads, so it can run beside others.
    pub fn only_reads(&self, name: &str, input: &Value) -> bool {
        only_reads(&self.options, name, input)
    }

    /// True for a call that runs in a task of its own, so stopping the answer never leaves it
    /// half done. Using the app never does: its request is withdrawn when the answer ends.
    pub fn runs_apart(&self, name: &str) -> bool {
        kind(&self.options, name) != Some(Kind::App)
    }

    /// What a call needs before it runs. Nothing is changed finding out.
    pub async fn needs(&self, name: &str, input: &Value) -> Needs {
        match kind(&self.options, name) {
            None => Needs::Refused(catalog::unknown(name, input)),
            Some(Kind::Reads) => Needs::Nothing,
            Some(Kind::TestFix) => test_fix::needs(self, input).await,
            Some(Kind::App) => app::needs(self, name, input),
            Some(Kind::Kit) => kit::needs(self, name, input).await,
            Some(Kind::External) => external::needs(self, input).await,
            Some(Kind::Operation) => self.operation_needs(name, input).await,
        }
    }

    async fn operation_needs(&self, name: &str, input: &Value) -> Needs {
        let Some((op, args)) = self.operation(name, input) else {
            return Needs::Refused(catalog::unknown(name, input));
        };
        let ctx = self.ctx();
        let asker = mcp::Asker::Caller(&ctx.caller);
        if let Err(why) = mcp::allowed(&ctx, &asker, op, &args).await {
            return Needs::Refused(why);
        }
        if let Some(why) = import::refused(&self.session, op, &args) {
            return Needs::Refused(why);
        }
        let mut needs = catalog::needs(&ctx, op, args).await;
        // What is agreed to is the call as the model makes it, not the operation's input alone.
        if let (USE, Needs::Yes(p)) = (name, &mut needs) {
            p.input = json!({"name": mcp::tool_name(op), "arguments": p.input.take()});
        }
        needs
    }

    /// Runs a call. One that needed a yes is given the input that was agreed to; `told` hears
    /// what it is doing.
    pub async fn run(&self, name: &str, input: Value, told: &Told<'_>) -> Outcome {
        let doing = told.doing;
        match name {
            READ_RUN => self.read_run(&input, doing).await,
            TEST_FIX => Outcome::of(test_fix::run(self, input, doing).await),
            WAIT => Outcome::of(wait::run(self, input, doing).await),
            DIAGNOSIS => Outcome::of(diagnosis::check(&self.ctx(), input).await),
            FIND if !self.options.blind => Outcome::of(Ok(catalog::find(&self.options, &input))),
            DELEGATE if self.options.delegate => delegate::run(self, input, told.subagents).await,
            kit::LOAD => kit::load(self, &input).await,
            external::FIND if !self.options.blind => external::find(self, &input).await,
            _ => match kind(&self.options, name) {
                Some(Kind::App) => app::run(self, name, &input).await,
                Some(Kind::Kit) => kit::run(self, name, input).await,
                Some(Kind::External) => external::run(self, input).await,
                _ => self.run_operation(name, input).await,
            },
        }
    }

    async fn run_operation(&self, name: &str, input: Value) -> Outcome {
        match self.operation(name, &input) {
            Some((op, args)) => {
                let done = (op.run)(&self.ctx(), op, args.clone()).await;
                if let Ok(answer) = &done {
                    import::keep_plan(&self.session, op, &args, answer);
                }
                Outcome::of(done.map_err(|e| e.message().to_string()))
            }
            None => Outcome::error(catalog::unknown(name, &input)),
        }
    }

    async fn read_run(&self, input: &Value, told: &(dyn Fn(String) + Sync)) -> Outcome {
        let Some(id) = input["branch"].as_str() else {
            return Outcome::error("branch is missing");
        };
        match Trace::load(&self.ctx(), id).await {
            Ok(trace) => self.short(&trace, told).await,
            Err(e) => Outcome::error(e.message()),
        }
    }

    /// `trace` made short enough to read.
    async fn short(&self, trace: &Trace, told: &(dyn Fn(String) + Sync)) -> Outcome {
        let model = self.helper();
        let reader = Reader {
            state: &self.state,
            caller: &self.caller,
            model: &model,
            mode: self.options.notes,
            keep: !self.state.store.layer().policy().serves_others,
            spending: &self.spending,
        };
        let short = reader.short(trace, told).await;
        Outcome {
            shown: json!({"how": short.how, "page": trace.page(None)}),
            text: short.text,
            ok: true,
            unknown: false,
        }
    }
}

const READ_RUN_ABOUT: &str = "Reads a whole run, however long. A short run comes back as its exact steps. \
For a long one, helpers read every step and you get their notes with step numbers. Use it when you don't \
know where a run went wrong. Notes are an index, not evidence: then read the steps that matter with \
runs_steps. Takes up to a minute for a very long run.";

/// A tool with the given properties.
fn spec(name: &str, about: &str, properties: Value, required: &[&str]) -> Value {
    json!({"name": name, "description": about, "input_schema": {
        "type": "object", "properties": properties, "required": required,
        "additionalProperties": false}})
}

fn of_operation(op: &Operation) -> Value {
    json!({"name": mcp::tool_name(op), "description": op.summary,
        "input_schema": (op.input_schema)()})
}

/// The block that answers tool call `id`; a failed call is marked for the model.
pub fn tool_result(id: &str, (ok, text): (bool, String)) -> Value {
    let mut block = json!({"type": "tool_result", "tool_use_id": id, "content": text});
    if !ok {
        block["is_error"] = json!(true);
    }
    block
}

/// Why a call isn't run at all: its input came out wrong, or it was made before.
pub fn unusable(input: &Value, repeated: bool) -> Option<String> {
    if let Some(text) = input[BAD_INPUT].as_str() {
        let why = "the input wasn't a whole JSON object, so nothing ran. Send it again, shorter \
                   if it was cut off. It was";
        return Some(format!("{why}: {text}"));
    }
    repeated.then(|| prompt::REPEATED.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(options: &Options) -> Vec<String> {
        let specs = specs_of(options);
        specs
            .iter()
            .map(|s| s["name"].as_str().unwrap().to_string())
            .collect()
    }

    fn first_only() -> Options {
        Options {
            core: false,
            ..Options::default()
        }
    }

    /// Every core operation exists, and those that start or steer runs are asked about.
    #[test]
    fn the_core_tools_are_operations() {
        let spend = [
            "runs.start",
            "runs.fork",
            "experiments.start",
            "experiments.deploy",
            "runs.control",
        ];
        for name in ops::CORE {
            let op = ops::find(name).unwrap_or_else(|| panic!("no operation {name}"));
            assert_eq!(op.access == Access::Spend, spend.contains(&name), "{name}");
        }
    }

    /// A tool is offered exactly when it has a kind of its own, so no call falls through to a
    /// default, and a name without one is refused.
    #[test]
    fn every_offered_tool_has_its_own_kind() {
        let base = Options::default;
        let variants = [
            base(),
            Options {
                blind: true,
                ..base()
            },
            Options {
                notes: NotesMode::Off,
                ..base()
            },
            first_only(),
            Options {
                delegate: false,
                ..base()
            },
        ];
        // Every tool there is is offered by default.
        let mut all = names(&Options::default());
        all.push("no_such_tool".into());
        for options in variants {
            let specs = specs_of(&options);
            for name in &all {
                let offered = specs.iter().any(|s| s["name"] == *name);
                assert_eq!(kind(&options, name).is_some(), offered, "{name}");
            }
        }
        assert_eq!(kind(&Options::default(), "no_such_tool"), None);
        assert_eq!(kind(&Options::default(), "app_act"), Some(Kind::App));
        assert_eq!(kind(&Options::default(), "kit_save"), Some(Kind::Kit));
    }

    /// The tools of connected servers come through two tools whose schemas never change, so
    /// the prompt is the same whatever is connected. A blind evaluation has neither.
    #[test]
    fn other_tools_are_two_fixed_tools_outside_blind_conversations() {
        let blind = Options {
            blind: true,
            ..Options::default()
        };
        for name in [external::FIND, external::CALL] {
            assert!(
                names(&Options::default()).contains(&name.to_string()),
                "{name}"
            );
            assert!(!names(&blind).contains(&name.to_string()), "{name}");
            assert_eq!(kind(&blind, name), None);
        }
        let default = Options::default();
        assert_eq!(kind(&default, external::CALL), Some(Kind::External));
        assert_eq!(kind(&default, external::FIND), Some(Kind::Reads));
    }

    /// Subagents only read, and whatever a tool of a server does is unknown: they never get
    /// these two.
    #[test]
    fn subagents_never_get_the_tools_of_servers() {
        use crate::assistant::kit::{agent_tools, parse, Shape};
        let theirs = agent_tools();
        assert!(
            !theirs.iter().any(|t| t.starts_with("tools_")),
            "{theirs:?}"
        );
        let file = "---\nname: x\ndescription: d\ntier: fast\ntools: [tools_call]\n---\nGo.";
        let why = parse(file, Shape::Agent, "x").err().unwrap();
        assert!(why.contains("isn't a tool a subagent may use"), "{why}");
    }

    /// New tools come after all the old ones, so the cached prompt before them stays the same.
    #[test]
    fn new_tools_come_after_the_old_ones() {
        let (now, before) = (names(&Options::default()), names(&first_only()));
        let last = [
            kit::LOAD,
            kit::SAVE,
            kit::DELETE,
            DELEGATE,
            external::FIND,
            external::CALL,
        ];
        let old = &before[..before.len() - last.len()];
        assert_eq!(now[..old.len()], *old);
        assert_eq!(old[0], "runs_list");
        assert_eq!(old[old.len() - app::NAMES.len()..], app::NAMES);
        let new: Vec<&str> = now[old.len()..].iter().map(String::as_str).collect();
        assert_eq!(new[0], "project_status");
        assert_eq!(new[new.len() - last.len()..], last);
    }

    /// `delegate: false` leaves the tool out, and a call of it is refused like any unknown one.
    #[test]
    fn delegate_false_leaves_the_tool_out() {
        let without = Options {
            delegate: false,
            ..Options::default()
        };
        assert!(!names(&without).contains(&DELEGATE.to_string()));
        assert_eq!(kind(&without, DELEGATE), None);
        assert_eq!(kind(&Options::default(), DELEGATE), Some(Kind::Reads));
    }

    #[test]
    fn a_broken_input_never_runs() {
        let why = unusable(&json!({ BAD_INPUT: "{\"id\": " }), false).unwrap();
        assert!(why.contains("{\"id\": ") && why.contains("nothing ran"));
        assert_eq!(unusable(&json!({"id": "b"}), false), None);
    }

    #[test]
    fn a_failed_call_is_marked_for_the_model() {
        assert_eq!(tool_result("t", (false, "no".into()))["is_error"], true);
        assert!(tool_result("t", (true, "ok".into()))["is_error"].is_null());
    }

    /// Each operation is either a tool of its own or found by `find_operations`, never both.
    #[test]
    fn core_false_offers_the_first_tools_and_finds_the_rest() {
        assert!(names(&Options::default()).contains(&"worlds_put".to_string()));
        assert!(!names(&first_only()).contains(&"worlds_put".to_string()));
        let found = |options: &Options| {
            catalog::find(options, &json!({"query": "change a world"})).to_string()
        };
        assert!(found(&first_only()).contains("worlds_put"));
        assert!(!found(&Options::default()).contains("\"worlds_put\""));
        let operations = names(&first_only())
            .into_iter()
            .filter(|n| mcp::by_tool(n).is_some());
        assert_eq!(operations.count(), ops::CORE_FIRST);
    }

    #[test]
    fn a_long_result_is_cut_for_the_model_and_says_so() {
        let o = Outcome::of(Ok(json!("x".repeat(MAX_RESULT * 2))));
        assert!(o.text.len() < MAX_RESULT + 100 && o.text.contains("more bytes"));
        assert!(Outcome::of(Err("no such run".into()))
            .text
            .contains("no such run"));
    }
}
