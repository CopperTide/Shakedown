//! `runs.control`: pausing, resuming or stopping a live run, as its buttons and routes do
//! ([`crate::run_control`]). It changes a run that is spending money, so it is `Spend`.

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::{input, schema, Access, OpCtx, OpFuture, Operation};
use crate::run_control::{self, Control};

pub(super) fn ops() -> Vec<Operation> {
    vec![Operation {
        name: "runs.control",
        area: "Runs",
        summary: "Pauses, resumes or stops a live run (one branch). Pausing holds its agents' tool and model calls and its world clock; stopping ends it `stopped`, unscored",
        access: Access::Spend,
        method: "POST",
        path: "/api/branches/{id}/control",
        target: None,
        input_schema: schema::<ControlInput>,
        run: control,
    }]
}

/// What `runs.control` takes.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ControlInput {
    /// The branch.
    id: String,
    /// `pause`, `resume` or `stop`.
    action: Control,
}

fn control<'a>(ctx: &'a OpCtx<'a>, _: &'static Operation, value: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let ControlInput { id, action } = input(value)?;
        let app = ctx.app("controlling a run")?;
        run_control::apply(app, &ctx.caller, &id, action).await
    })
}
