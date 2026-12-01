//! The operation registry: every operation Shakedown offers, defined once with its name, access
//! class and input schema. The HTTP routes and the control MCP server are both generated from it,
//! so the buttons, the API, the assistant and any agent can do the same things.

mod analytics_ops;
mod connector_ops;
mod control_ops;
mod data_ops;
pub(crate) mod delete_ops;
pub(crate) mod deploy;
mod deploy_ops;
pub(crate) mod docs_ops;
mod error;
mod example_ops;
mod explore_ops;
mod group_ops;
mod history_ops;
pub mod http;
mod import_git_ops;
mod import_ops;
mod item_ops;
mod madl_ops;
pub mod mcp;
mod migrate;
mod observability_ops;
mod project_ops;
mod restore_ops;
mod run_ops;
mod runtime_ops;
pub mod stdio;
mod step_ops;
pub(crate) mod trial_ops;
mod view;

use std::ops::ControlFlow;
use std::sync::{Arc, OnceLock};

use futures_util::future::BoxFuture;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use shakedown_project::format::{EditPolicy, Kind};

use crate::app::AppState;
use crate::auth::Caller;
use crate::project_state::ProjectState;

pub(crate) use deploy::world_package;
pub(crate) use deploy_ops::register_imports;
pub use error::OpError;

/// What an operation can do, which decides who may call it without asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Reads anything; always allowed.
    Read,
    /// Changes project files.
    Edit,
    /// Starts runs or costs money.
    Spend,
    /// Deletes something.
    Delete,
}

/// The future an operation's handler returns.
pub type OpFuture<'a> = BoxFuture<'a, Result<Value, OpError>>;

/// An operation's handler: its context, the operation itself (for its target kind) and the input.
pub type OpFn = for<'a> fn(&'a OpCtx<'a>, &'static Operation, Value) -> OpFuture<'a>;

/// What an operation runs against: the project, and the running shaked when there is one.
/// `shaked mcp` (stdio) runs project operations with no shaked, so no database is needed to
/// edit files; operations that start runs need `app`.
pub struct OpCtx<'a> {
    /// The caller's project folder.
    pub project: Arc<ProjectState>,
    /// The running shaked, if any.
    pub app: Option<&'a Arc<AppState>>,
    /// Who is calling: the person at this machine unless an API token says otherwise.
    pub caller: Arc<Caller>,
    /// Evaluation only: runs are read without what their record says about planted disruptions.
    pub blind: bool,
    /// Only to see what an edit would change: one that isn't confirmed writes nothing, also in a
    /// project whose edits are made at once.
    pub preview: bool,
    /// What the person agreed to, when the call waited for them.
    pub agreed: Option<Arc<Agreed>>,
}

/// What a person saw and agreed to. The operation compares it with the very data it uses, so
/// nothing can change between that check and the work.
#[derive(Debug)]
pub struct Agreed {
    /// The change, for an edit that showed one.
    pub diff: Option<String>,
    /// The files a deploy runs, as YAML.
    pub files: Vec<String>,
}

impl<'a> OpCtx<'a> {
    /// Whether `project`'s edits show their change first.
    fn edit_policy(&self, project: &shakedown_project::Project) -> EditPolicy {
        match self.preview {
            true => EditPolicy::DiffFirst,
            false => project.config.permissions.edit,
        }
    }

    /// Like [`diff_first`], and refused when the person agreed to another change.
    fn diff_first(
        &self,
        project: &shakedown_project::Project,
        (old, new): (&str, &str),
        confirm: bool,
    ) -> Result<ControlFlow<Value, String>, OpError> {
        let flow = diff_first(self.edit_policy(project), old, new, confirm);
        let seen = self.agreed.as_ref().and_then(|a| a.diff.as_ref());
        match (&flow, seen) {
            (ControlFlow::Continue(diff), Some(seen)) if diff != seen => Err(changed()),
            _ => Ok(flow),
        }
    }

    /// Makes `edit`. After a yes, only if `seen` still holds for the project `edit` is made on.
    async fn change_seen<T>(
        &self,
        seen: impl FnOnce(&shakedown_project::Project) -> bool,
        edit: impl FnOnce(&mut shakedown_project::Project) -> Result<T, shakedown_project::ProjectError>,
    ) -> Result<T, OpError> {
        let check = self.agreed.is_some();
        let edit = |p: &mut shakedown_project::Project| match check && !seen(p) {
            true => Ok(None),
            false => edit(p).map(Some),
        };
        self.project.change(edit).await??.ok_or_else(changed)
    }

    /// The context of a running shaked, for the person at this machine.
    pub fn of(app: &'a Arc<AppState>) -> OpCtx<'a> {
        OpCtx::as_caller(app, Arc::new(Caller::person()))
    }

    /// The context of a running shaked for `caller`.
    pub fn as_caller(app: &'a Arc<AppState>, caller: Arc<Caller>) -> OpCtx<'a> {
        OpCtx {
            project: app.project_for(&caller),
            app: Some(app),
            caller,
            blind: false,
            preview: false,
            agreed: None,
        }
    }

    /// The context of a project alone, with no shaked.
    pub fn project_only(project: Arc<ProjectState>) -> OpCtx<'a> {
        OpCtx {
            project,
            app: None,
            caller: Arc::new(Caller::person()),
            blind: false,
            preview: false,
            agreed: None,
        }
    }

    /// The running shaked, or 409 for an operation that needs one (over stdio there is none).
    pub fn app(&self, what: &str) -> Result<&'a Arc<AppState>, OpError> {
        let needs = || {
            OpError::new(
                axum::http::StatusCode::CONFLICT,
                format!("{what} needs a running shaked"),
            )
        };
        self.app.ok_or_else(needs)
    }
}

/// One operation.
#[derive(Debug)]
pub struct Operation {
    /// `<area>.<verb>`, e.g. `scenarios.put`.
    pub name: &'static str,
    /// The group it is listed under, e.g. `Scenarios`.
    pub area: &'static str,
    /// One line on what it does.
    pub summary: &'static str,
    pub access: Access,
    /// The HTTP method of its route.
    pub method: &'static str,
    /// The path of its route; `{id}` is taken into the input.
    pub path: &'static str,
    /// The kind of item it acts on, for the generic item operations.
    pub target: Option<Kind>,
    /// The JSON Schema of its input object.
    pub input_schema: fn() -> Value,
    pub run: OpFn,
}

/// Every operation, in a stable order.
pub fn all() -> &'static [Operation] {
    static ALL: OnceLock<Vec<Operation>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut ops = project_ops::ops();
        ops.extend(item_ops::ops());
        ops.extend(history_ops::ops());
        ops.extend(data_ops::ops());
        ops.extend(connector_ops::ops());
        ops.extend(group_ops::ops());
        ops.extend(restore_ops::ops());
        ops.extend(deploy_ops::ops());
        ops.extend(madl_ops::ops());
        ops.extend(import_ops::ops());
        ops.extend(example_ops::ops());
        ops.extend(import_git_ops::ops());
        ops.extend(runtime_ops::ops());
        ops.extend(step_ops::ops());
        ops.extend(run_ops::ops());
        ops.extend(trial_ops::ops());
        ops.extend(docs_ops::ops());
        ops.extend(observability_ops::ops());
        ops.extend(analytics_ops::ops());
        ops.extend(explore_ops::ops());
        ops.extend(control_ops::ops());
        ops
    })
}

/// The operation named `name`.
pub fn find(name: &str) -> Option<&'static Operation> {
    all().iter().find(|op| op.name == name)
}

/// The operations most work needs. The assistant offers them as tools of its own, and
/// `/mcp?tools=core` and `shaked mcp --core` list only these. The order is part of the
/// assistant's cached prompt: add new ones at the end.
pub const CORE: [&str; 25] = [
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
    // Set-up work, and steering a live run.
    "project.status",
    "worlds.get",
    "worlds.put",
    "scenarios.get",
    "scenarios.put",
    "setups.get",
    "setups.put",
    "experiments.get",
    "experiments.put",
    "experiments.deploy",
    "project.example",
    "project.import_git",
    "runs.control",
];

/// How many of [`CORE`] there were at first: the evaluation compares with only these.
pub const CORE_FIRST: usize = 12;

/// Names one item.
#[derive(serde::Deserialize, schemars::JsonSchema)]
struct IdInput {
    /// The item's id: lowercase letters, digits and dashes.
    id: String,
}

/// Reads an operation's input; a malformed input is 400.
fn input<T: DeserializeOwned>(value: Value) -> Result<T, OpError> {
    serde_json::from_value(value).map_err(|e| OpError::bad_request(e.to_string()))
}

/// A yes-or-no input, as JSON's `true`/`false` or, from a query string, `"true"`/`"false"`.
fn flag<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Flag {
        Bool(bool),
        Text(String),
    }
    match <Flag as serde::Deserialize>::deserialize(d)? {
        Flag::Bool(b) => Ok(b),
        Flag::Text(t) if t == "true" => Ok(true),
        Flag::Text(t) if t == "false" => Ok(false),
        Flag::Text(t) => Err(serde::de::Error::custom(format!(
            "expected true or false, got {t:?}"
        ))),
    }
}

/// An optional whole number, as a JSON number or, from a query string, its text.
fn number<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    match <Option<Value> as serde::Deserialize>::deserialize(d)? {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(t)) if t.trim().is_empty() => Ok(None),
        Some(Value::String(t)) => t.trim().parse().map(Some).map_err(serde::de::Error::custom),
        Some(v) => (v.as_i64().map(Some))
            .ok_or_else(|| serde::de::Error::custom(format!("expected a whole number, got {v}"))),
    }
}

/// The JSON Schema of `T`, as a value.
fn schema<T: schemars::JsonSchema>() -> Value {
    serde_json::to_value(schemars::schema_for!(T)).unwrap_or(Value::Null)
}

/// An input body as YAML, to be parsed as a file would be; one that can't be is 400.
fn as_yaml(body: &Value) -> Result<String, OpError> {
    serde_yaml_ng::to_string(body).map_err(|e| OpError::bad_request(e.to_string()))
}

/// The unified diff of an edit from `old` to `new` YAML. When the project's edit `policy` shows a
/// diff first and the edit is not confirmed, breaks with the reply to give instead of writing.
fn diff_first(
    policy: EditPolicy,
    old: &str,
    new: &str,
    confirm: bool,
) -> ControlFlow<Value, String> {
    let diff = unified_diff(old, new);
    if policy == EditPolicy::DiffFirst && !confirm {
        return ControlFlow::Break(json!({ "proposed": true, "diff": diff }));
    }
    ControlFlow::Continue(diff)
}

/// The change from `old` to `new` text, as a unified diff.
pub(crate) fn unified_diff(old: &str, new: &str) -> String {
    similar::TextDiff::from_lines(old, new)
        .unified_diff()
        .to_string()
}

/// What the person agreed to isn't what would happen now (409).
fn changed() -> OpError {
    let why = "this changed after it was shown to the person, so nothing was done";
    OpError::new(axum::http::StatusCode::CONFLICT, why)
}

/// A request that names something unusable (422).
fn unprocessable(message: String) -> OpError {
    OpError::new(axum::http::StatusCode::UNPROCESSABLE_ENTITY, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The last check is made in the write itself, and only after a yes.
    #[tokio::test]
    async fn an_edit_is_not_made_on_a_project_the_person_did_not_see() {
        let dir = tempfile::tempdir().unwrap();
        let state = ProjectState::unopened(dir.path().to_path_buf());
        state.init("Test", false).await.unwrap().unwrap();
        let plain = OpCtx::project_only(Arc::new(state));
        let agreed = Agreed {
            diff: None,
            files: vec![],
        };
        let after_yes = OpCtx {
            agreed: Some(Arc::new(agreed)),
            ..OpCtx::project_only(plain.project.clone())
        };
        let refused = after_yes.change_seen(
            |_| false,
            |_| -> Result<(), _> { panic!("the edit was made") },
        );
        assert_eq!(refused.await.unwrap_err().status.as_u16(), 409);
        assert_eq!(after_yes.change_seen(|_| true, |_| Ok(1)).await.unwrap(), 1);
        assert_eq!(plain.change_seen(|_| false, |_| Ok(2)).await.unwrap(), 2);
    }
}
