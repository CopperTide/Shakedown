//! Reading recorded runs: list them, see what one did, read its exact steps, search it, and set
//! two side by side ([`crate::trace`]). Starting and forking runs is in `trial_ops`.

use std::collections::HashMap;

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{input, number, schema, Access, OpCtx, OpError, OpFn, OpFuture, Operation};
use crate::{
    api::rows::rows_for,
    model::{Branch, RunSummary},
    trace::{self, step::Detail, Filter, Trace, MAX_PAGE},
};

/// How many branches a list gives unless it asks for another number, and the most it may.
const LISTED: i64 = 20;
const MAX_LISTED: i64 = 100;

pub(super) fn ops() -> Vec<Operation> {
    let op = |name, summary, path, input_schema, run| Operation {
        name,
        area: "Runs",
        summary,
        access: Access::Read,
        method: "GET",
        path,
        target: None,
        input_schema,
        run,
    };
    vec![
        op("runs.list", "Recent runs and their forks, newest first: each branch's id, task, team, status and page. Can be limited to a task or a status",
            "/api/runs/recent", schema::<ListInput>, list as OpFn),
        op("runs.overview", "What one branch of a run did, from its record: status, task, team and prompts, failed checks, refused and failed calls, handoffs, writes, cost. Each fact has its step number. Start here",
            "/api/branches/{id}/overview", schema::<BranchInput>, overview),
        op("runs.steps", "Exact steps of a branch in order: every agent's reasoning, tool calls with arguments and results, handoffs and messages. Read a range, one agent, or page on from `next`",
            "/api/branches/{id}/steps", schema::<StepsInput>, steps),
        op("runs.find", "The steps of one branch whose text holds some words or an id, each with the words around it",
            "/api/branches/{id}/find", schema::<FindInput>, find),
        op("runs.compare", "Two branches side by side: how each ended, its failed checks, cost and time, the first step that differs and what each did from there",
            "/api/branches/{id}/compare", schema::<CompareInput>, compare),
        op("runs.state", "What a system of a branch really held: some of its rows just after a step, or at the end. Compare it with what a call reported to see whether a write was really made or an answer was true. Never the expected result",
            "/api/branches/{id}/state", schema::<StateInput>, state),
    ]
}

/// Which runs to list.
#[derive(Deserialize, JsonSchema)]
struct ListInput {
    /// Only runs of this task.
    #[serde(default)]
    task: Option<String>,
    /// Only branches with this status, such as `passed`, `failed` or `running`.
    #[serde(default)]
    status: Option<String>,
    /// How many branches, from 1 to 100 (20 when missing).
    #[serde(default, deserialize_with = "number")]
    #[schemars(with = "Option<i64>")]
    limit: Option<i64>,
}

/// Names a branch.
#[derive(Deserialize, JsonSchema)]
struct BranchInput {
    /// The branch.
    id: String,
}

/// Which steps to read, and how closely.
#[derive(Deserialize, JsonSchema)]
struct StepsInput {
    /// The branch.
    id: String,
    /// The first step (the start when missing).
    #[serde(default, deserialize_with = "number")]
    #[schemars(with = "Option<i64>")]
    from: Option<i64>,
    /// The last step (the end when missing).
    #[serde(default, deserialize_with = "number")]
    #[schemars(with = "Option<i64>")]
    to: Option<i64>,
    /// Only this agent's steps, by its id.
    #[serde(default)]
    agent: Option<String>,
    /// `brief` (long values cut short), `full` (the default) or `whole` (nothing cut; for a step
    /// or two).
    #[serde(default)]
    detail: How,
    /// Where to go on in one very long step (`from` and `to` the same), as its text says.
    #[serde(default, deserialize_with = "number")]
    #[schemars(with = "Option<i64>")]
    offset: Option<i64>,
}

/// How closely to read.
#[derive(Debug, Default, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum How {
    Brief,
    #[default]
    Full,
    Whole,
}

impl From<How> for Detail {
    fn from(how: How) -> Detail {
        match how {
            How::Brief => Detail::Brief,
            How::Full => Detail::Full,
            How::Whole => Detail::Whole,
        }
    }
}

/// What to find in a branch.
#[derive(Deserialize, JsonSchema)]
struct FindInput {
    /// The branch.
    id: String,
    /// The words or id, matched as they are (any case), such as `#W7181492`.
    query: String,
}

/// Which branch to compare with.
#[derive(Deserialize, JsonSchema)]
struct CompareInput {
    /// The branch.
    id: String,
    /// The other branch.
    with: String,
}

/// Which rows to read, and when.
#[derive(Deserialize, JsonSchema)]
struct StateInput {
    /// The branch.
    id: String,
    /// The rows, as `<kind>/<id>`, comma-separated, such as `orders/#W7181492`: the overview's
    /// differing rows, and what a step read or wrote.
    rows: String,
    /// The step to read them just after; the end of the run when missing.
    #[serde(default, deserialize_with = "number")]
    #[schemars(with = "Option<i64>")]
    after_step: Option<i64>,
    /// The part of the world (the step's own, or the first, when missing).
    #[serde(default)]
    part: Option<String>,
}

impl StateInput {
    /// True when a row is one a package keeps for itself (its kind starts with `_`): a planted
    /// disruption is one.
    fn asks_for_internal(&self) -> bool {
        self.rows.split(',').any(|r| r.trim().starts_with('_'))
    }

    /// The query the rows route takes.
    fn query(&self) -> HashMap<String, String> {
        let at = self.after_step.map(|n| n.to_string());
        let keys: Vec<&str> = self.rows.split(',').map(str::trim).collect();
        let mut q = HashMap::from([
            ("seq".to_string(), at.unwrap_or_else(|| "final".into())),
            ("keys".to_string(), keys.join(",")),
        ]);
        q.extend(self.part.clone().map(|p| ("part".to_string(), p)));
        q
    }
}

fn list<'a>(ctx: &'a OpCtx<'a>, _: &'static Operation, value: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let i: ListInput = input(value)?;
        let app = ctx.app("listing runs")?;
        let runs = app.store.at(&ctx.caller).runs().await;
        let runs = runs.map_err(OpError::internal)?;
        let asked = |r: &&RunSummary| i.task.as_ref().is_none_or(|t| *t == r.task_id);
        let has = |b: &Branch| {
            let shown = !ctx.blind || b.parent_id.is_none();
            shown && (i.status.as_deref()).is_none_or(|s| s == b.status.as_str())
        };
        let mut found: Vec<(&RunSummary, &Branch)> = (runs.iter().filter(asked))
            .flat_map(|r| r.branches.iter().map(move |b| (r, b)))
            .filter(|(_, b)| has(b))
            .collect();
        found.sort_by_key(|(_, b)| std::cmp::Reverse(b.created_at));
        let total = found.len();
        found.truncate(i.limit.unwrap_or(LISTED).clamp(1, MAX_LISTED) as usize);
        let lines: Vec<Value> = found.into_iter().map(|(r, b)| line(r, b)).collect();
        Ok(json!({ "branches": lines, "total": total }))
    })
}

fn line(run: &RunSummary, b: &Branch) -> Value {
    json!({
        "branch": b.id,
        "run": run.id,
        "name": run.name,
        "task": run.task_id,
        "team": b.team.name,
        "status": b.status,
        "error": b.error,
        "fork_of": b.parent_id,
        "forked_at_step": b.start_seq,
        "started": b.created_at,
        "page": format!("/runs/{}/{}", run.id, b.id),
    })
}

fn overview<'a>(ctx: &'a OpCtx<'a>, _: &'static Operation, value: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let BranchInput { id } = input(value)?;
        Ok(Trace::load(ctx, &id).await?.overview())
    })
}

fn steps<'a>(ctx: &'a OpCtx<'a>, _: &'static Operation, value: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let i: StepsInput = input(value)?;
        let t = Trace::load(ctx, &i.id).await?;
        if let (Some(offset), Some(seq)) = (i.offset, i.from.filter(|n| Some(*n) == i.to)) {
            let e = t.step(seq);
            let e = e.ok_or_else(|| OpError::missing("step", &seq.to_string()))?;
            let (piece, next) = t.piece(e, offset.max(0) as usize, MAX_PAGE);
            return Ok(json!({ "steps": piece, "next_offset": next }));
        }
        let filter = Filter {
            from: i.from,
            to: i.to,
            agent: i.agent,
        };
        let page = t.read(&filter, i.detail.into(), MAX_PAGE);
        Ok(json!({ "steps": page.text, "next": page.next, "last_step": t.last() }))
    })
}

fn find<'a>(ctx: &'a OpCtx<'a>, _: &'static Operation, value: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let FindInput { id, query } = input(value)?;
        Ok(Trace::load(ctx, &id).await?.search(&query))
    })
}

fn compare<'a>(ctx: &'a OpCtx<'a>, _: &'static Operation, value: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let CompareInput { id, with } = input(value)?;
        let (a, b) = (Trace::load(ctx, &id).await?, Trace::load(ctx, &with).await?);
        Ok(trace::compare::compare(&a, &b))
    })
}

fn state<'a>(ctx: &'a OpCtx<'a>, _: &'static Operation, value: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let i: StateInput = input(value)?;
        if ctx.blind && i.asks_for_internal() {
            return Err(OpError::missing("row", &i.rows));
        }
        // Also checks that the branch may be read.
        let trace = Trace::load(ctx, &i.id).await?;
        let app = ctx.app("reading a run")?;
        rows_for(app, &ctx.caller, &trace.branch.id, &i.query()).await
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_read_at_the_end_unless_a_step_is_named() {
        let of = |v: Value| serde_json::from_value::<StateInput>(v).unwrap();
        let end = of(json!({"id": "b", "rows": "orders/#W1, users/u1"}));
        assert_eq!(end.query()["seq"], "final");
        assert_eq!(end.query()["keys"], "orders/#W1,users/u1");
        assert!(!end.asks_for_internal());
        let after = of(json!({"id": "b", "rows": "orders/#W1", "after_step": "17"}));
        assert_eq!(after.query()["seq"], "17");
        assert!(of(json!({"id": "b", "rows": "a/1, _disruption/x"})).asks_for_internal());
    }
}
