//! What the assistant can do. The run, experiment and docs operations are tools of their own,
//! since nearly every question needs them. Every other operation is found by what it does and
//! called by name ([`catalog`]): a list of all their schemas would fill every prompt. A few tools
//! exist only here: reading a whole run, testing a fix, waiting for runs, and reporting a
//! diagnosis whose evidence is checked.

mod catalog;
mod diagnosis;
mod stakes;
mod test_fix;
mod wait;

use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use tokio::sync::watch;

use super::{
    llm::{Model, Usage},
    notes::Reader,
    options::{NotesMode, Options},
};
use crate::{
    app::AppState,
    auth::Caller,
    ops::{self, mcp, Access, Agreed, OpCtx, Operation},
    text::cut,
    trace::Trace,
};

use diagnosis::DIAGNOSIS;
pub use stakes::Stakes;

/// The operations that are tools of their own, in the order the model sees them. The order is
/// part of the cached prompt: add new ones at the end.
const DIRECT: [&str; 12] = [
    "runs.list",
    "runs.overview",
    "runs.steps",
    "runs.find",
    "runs.compare",
    "experiments.results",
    "docs.search",
    "docs.read",
    "runs.start",
    "runs.fork",
    "experiments.start",
    "runs.state",
];

/// The most of a result the model is sent, in bytes.
const MAX_RESULT: usize = 30_000;

pub const READ_RUN: &str = "read_run";
pub const TEST_FIX: &str = "test_fix";
pub const WAIT: &str = "wait_for_runs";
const FIND: &str = "find_operations";
const USE: &str = "use_operation";

/// What a call came to.
pub struct Outcome {
    /// For the model: the result, or the error.
    pub text: String,
    /// For the person: what to draw.
    pub shown: Value,
    pub ok: bool,
    /// The model calls it made itself.
    pub usage: Usage,
}

impl Outcome {
    fn of(result: Result<Value, String>) -> Outcome {
        match result {
            Ok(v) => Outcome {
                text: cut(&v.to_string(), MAX_RESULT),
                shown: v,
                ok: true,
                usage: Usage::default(),
            },
            Err(why) => Outcome::error(why),
        }
    }

    pub fn error(why: impl Into<String>) -> Outcome {
        let why = why.into();
        Outcome {
            text: format!("Error: {why}"),
            shown: Value::String(why),
            ok: false,
            usage: Usage::default(),
        }
    }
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
    /// The model that reads runs; another once the answer goes on with another provider.
    pub helper: Arc<Mutex<Model>>,
    /// True once the person stopped the answer: work in several parts starts no further one.
    pub stopped: watch::Receiver<bool>,
    /// What the person agreed to, for the call that waited for them.
    pub agreed: Option<Arc<Agreed>>,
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

    fn helper(&self) -> Model {
        let helper = self.helper.lock();
        helper.unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Reads runs with `model` from now on.
    pub fn use_helper(&self, model: &Model) {
        let mut helper = self.helper.lock().unwrap_or_else(|e| e.into_inner());
        *helper = model.clone();
    }

    /// The tools as the model is offered them. The list depends only on the options, so it
    /// stays the same for a whole conversation.
    pub fn specs(&self) -> Vec<Value> {
        let direct = DIRECT.iter().filter_map(|name| ops::find(name));
        let mut out: Vec<Value> = direct.map(of_operation).collect();
        if self.options.notes != NotesMode::Off {
            out.push(spec(
                READ_RUN,
                READ_RUN_ABOUT,
                json!({
                "branch": {"type": "string", "description": "The branch to read."}}),
                &["branch"],
            ));
        }
        out.extend([test_fix::spec(), wait::spec(), diagnosis::spec()]);
        // Other operations can read the record as it is, so a blind evaluation has none.
        if !self.options.blind {
            out.extend(catalog::specs());
        }
        out
    }

    /// True for a tool the model is offered.
    pub fn offers(&self, name: &str) -> bool {
        self.specs().iter().any(|s| s["name"] == name)
    }

    /// The operation a call is of, and its input: directly, or through `use_operation`.
    fn operation(&self, name: &str, input: &Value) -> Option<(&'static Operation, Value)> {
        if name == USE && !self.options.blind {
            return catalog::called(input);
        }
        let op = mcp::by_tool(name).filter(|op| DIRECT.contains(&op.name))?;
        Some((op, input.clone()))
    }

    /// True for a call that only reads, so it can run beside others.
    pub fn only_reads(&self, name: &str, input: &Value) -> bool {
        match name {
            READ_RUN | WAIT | DIAGNOSIS | FIND => true,
            TEST_FIX => false,
            _ => (self.operation(name, input)).is_none_or(|(op, _)| op.access == Access::Read),
        }
    }

    /// What a call needs before it runs. Nothing is changed finding out.
    pub async fn needs(&self, name: &str, input: &Value) -> Needs {
        if name == TEST_FIX {
            return test_fix::needs(self, input).await;
        }
        let Some((op, args)) = self.operation(name, input) else {
            return Needs::Nothing;
        };
        let ctx = self.ctx();
        let asker = mcp::Asker::Caller(&ctx.caller);
        if let Err(why) = mcp::allowed(&ctx, &asker, op, &args).await {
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
    pub async fn run(&self, name: &str, input: Value, told: &(dyn Fn(String) + Sync)) -> Outcome {
        match name {
            READ_RUN => self.read_run(&input, told).await,
            TEST_FIX => Outcome::of(test_fix::run(self, input, told).await),
            WAIT => Outcome::of(wait::run(self, input, told).await),
            DIAGNOSIS => Outcome::of(diagnosis::check(&self.ctx(), input).await),
            FIND if !self.options.blind => Outcome::of(Ok(catalog::find(&input))),
            _ => match self.operation(name, &input) {
                Some((op, args)) => {
                    let done = (op.run)(&self.ctx(), op, args).await;
                    Outcome::of(done.map_err(|e| e.message().to_string()))
                }
                None => Outcome::error(catalog::unknown(name, &input)),
            },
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
        };
        let short = reader.short(trace, told).await;
        Outcome {
            shown: json!({"how": short.how, "page": trace.page(None)}),
            text: short.text,
            ok: true,
            usage: short.usage,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Every operation named here exists, and those that start something are asked about.
    #[test]
    fn the_direct_tools_are_operations() {
        for name in DIRECT {
            let op = ops::find(name).unwrap_or_else(|| panic!("no operation {name}"));
            let spends = ["runs.start", "runs.fork", "experiments.start"].contains(&name);
            assert_eq!(op.access == Access::Spend, spends, "{name}");
        }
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
