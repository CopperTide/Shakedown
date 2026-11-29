//! Testing a fix: rerun a branch from a step with the change and, as often, without it.
//!
//! Agents vary from run to run, so an unchanged rerun can pass too. The reruns without the
//! change are the control: a fix that does no better than they do has shown nothing. They run in
//! pairs, so both see the machine equally busy.

use serde::Deserialize;
use serde_json::{json, Value};

use super::{spec as tool, wait, Needs, Toolbox, TEST_FIX};
use crate::{
    api::branches::fork_for,
    compare::summary,
    model::BranchStatus,
    ops::trial_ops::{changes_to, AgentChange, Changes},
    trace::Trace,
};

/// The reruns of each kind when a test doesn't say, and the most it may ask for.
const RUNS: usize = 2;
const MAX_RUNS: usize = 5;

pub(super) fn spec() -> Value {
    let about = "Tests a fix for a failed run: rerun it from a step with the change, and the same number \
of times without it as a control. Waits for the results. Costs money, so the person is asked first. It is \
cheap evidence that a fix can work. To measure how often, use experiments_start.";
    let change = serde_json::to_value(schemars::schema_for!(AgentChange)).unwrap_or_default();
    let properties = json!({
        "branch": {"type": "string", "description": "The finished branch to rerun."},
        "at_step": {"type": "integer", "description": "The step to rerun from: the first one the fix \
            should change. Claude Code and Codex agents start again from their own first step."},
        "changes": {"type": "object", "additionalProperties": without_meta(change),
            "description": "The fix: what to change, by agent id."},
        "why": {"type": "string", "description": "In one short sentence, why this should help."},
        "runs": {"type": "integer", "minimum": 1, "maximum": MAX_RUNS,
            "description": "Reruns with the fix, and as many without it (2 when missing)."},
    });
    tool(
        TEST_FIX,
        about,
        properties,
        &["branch", "at_step", "changes", "why"],
    )
}

/// A schema without the fields that only a whole document has.
fn without_meta(mut schema: Value) -> Value {
    if let Some(map) = schema.as_object_mut() {
        map.remove("$schema");
        map.remove("title");
    }
    schema
}

#[derive(Debug, Deserialize)]
struct Input {
    branch: String,
    at_step: i64,
    changes: Changes,
    #[serde(default)]
    runs: Option<usize>,
}

impl Input {
    fn of(input: &Value) -> Result<Input, String> {
        let i: Input = serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
        match i.changes.is_empty() {
            true => Err("changes is empty: there is no fix to test".into()),
            false => Ok(i),
        }
    }

    fn runs(&self) -> usize {
        self.runs.unwrap_or(RUNS).clamp(1, MAX_RUNS)
    }
}

/// Asks the person, after checking what can be checked for free.
pub(super) async fn needs(tools: &Toolbox<'_>, input: &Value) -> Needs {
    match checked(tools, input).await {
        Err(why) => Needs::Refused(why),
        Ok(runs) => {
            let mut input = input.clone();
            input["runs"] = json!(runs);
            Needs::Yes {
                access: "spend",
                diff: None,
                input,
            }
        }
    }
}

async fn checked(tools: &Toolbox<'_>, input: &Value) -> Result<usize, String> {
    let i = Input::of(input)?;
    let ctx = tools.ctx();
    let trace = Trace::load(&ctx, &i.branch).await;
    let trace = trace.map_err(|e| e.message().to_string())?;
    if trace.branch.status.goes_on() {
        return Err("the branch is still running".into());
    }
    trace.step(i.at_step).ok_or("the branch has no such step")?;
    changes_to(&trace.branch.team, &i.changes).map_err(|e| e.message().to_string())?;
    Ok(i.runs())
}

pub(super) async fn run(
    tools: &Toolbox<'_>,
    input: Value,
    told: &(dyn Fn(String) + Sync),
) -> Result<Value, String> {
    let i = Input::of(&input)?;
    let ctx = tools.ctx();
    let trace = Trace::load(&ctx, &i.branch).await;
    let trace = trace.map_err(|e| e.message().to_string())?;
    let changes = changes_to(&trace.branch.team, &i.changes);
    let changes = json!(changes.map_err(|e| e.message().to_string())?);
    let total = i.runs();
    let (mut with, mut without, mut moved) = (vec![], vec![], Value::Null);
    for n in 1..=total {
        told(format!("Rerun {n} of {total}, with and without the fix"));
        let fixed = fork(tools, &i, &changes).await?;
        // The control starts too, or the fixed rerun is waited for alone and says so.
        let control = fork(tools, &i, &json!({})).await?;
        moved = json!({"starts_at_step": fixed.start_seq, "why": fixed.reason});
        let ids = [fixed.branch_id, control.branch_id];
        wait::until_done(tools, &ids, &|_| {}).await?;
        with.push(outcome(&ctx, &ids[0]).await);
        without.push(outcome(&ctx, &ids[1]).await);
    }
    Ok(json!({
        "fix": i.changes_shown(&input),
        "why": input["why"],
        "original": {"branch": i.branch, "status": trace.branch.status, "page": trace.page(None)},
        "from": moved,
        "with_fix": arm(&with),
        "without_fix": arm(&without),
        "note": "Few reruns: this shows whether the fix can work, not how often it does.",
    }))
}

impl Input {
    fn changes_shown(&self, input: &Value) -> Value {
        input["changes"].clone()
    }
}

async fn fork(
    tools: &Toolbox<'_>,
    i: &Input,
    changes: &Value,
) -> Result<crate::fork::ForkResponse, String> {
    let body = json!({ "at_seq": i.at_step, "changes": changes });
    let forked = fork_for(tools.state, tools.caller, &i.branch, body).await;
    forked.map_err(|e| format!("a rerun didn't start: {}", e.message()))
}

/// How a rerun ended.
async fn outcome(ctx: &crate::ops::OpCtx<'_>, id: &str) -> Value {
    let Ok(t) = Trace::load(ctx, id).await else {
        return json!({"branch": id, "status": "unknown"});
    };
    let s = summary(&t.branch, &t.events);
    json!({
        "branch": id,
        "page": t.page(t.branch.start_seq),
        "status": t.branch.status,
        "seconds": s["seconds"],
        "cost_usd": s["cost_usd"],
    })
}

/// The reruns of one kind. Those that broke for reasons of their own (a provider down, a limit,
/// someone stopping them) are counted apart: they say nothing about the fix.
fn arm(reruns: &[Value]) -> Value {
    let are = |s: BranchStatus| reruns.iter().filter(|r| r["status"] == s.as_str()).count();
    let (passed, failed) = (
        are(BranchStatus::Passed),
        are(BranchStatus::Failed) + are(BranchStatus::BudgetExceeded),
    );
    json!({
        "passed": passed,
        "scored": passed + failed,
        "not_scored": reruns.len() - passed - failed,
        "reruns": reruns,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rerun_that_broke_is_not_a_failure_of_the_fix() {
        let of = |s: &str| json!({ "status": s });
        let got = arm(&[of("passed"), of("failed"), of("infra_error"), of("stopped")]);
        assert_eq!(
            (&got["passed"], &got["scored"], &got["not_scored"]),
            (&json!(1), &json!(2), &json!(2))
        );
    }

    #[test]
    fn a_test_needs_a_fix_and_is_bounded() {
        let input = |changes, runs: usize| json!({"branch": "b", "at_step": 3, "why": "w", "changes": changes, "runs": runs});
        assert!(Input::of(&input(json!({}), 1)).is_err());
        let fix = json!({"a": {"add_to_prompt": "Check first."}});
        assert_eq!(Input::of(&input(fix.clone(), 99)).unwrap().runs(), MAX_RUNS);
        assert_eq!(Input::of(&input(fix, 0)).unwrap().runs(), 1);
        let typo = json!({"a": {"promt": "x"}});
        assert!(Input::of(&input(typo, 1)).is_err(), "a typo is not a fix");
    }
}
