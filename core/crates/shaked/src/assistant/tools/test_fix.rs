//! Testing a fix: rerun a branch from a step with the change and, as often, without it.
//!
//! Agents vary from run to run, so an unchanged rerun can pass too. The reruns without the
//! change are the control: a fix that does no better than they do has shown nothing. They run in
//! pairs, so both see the machine equally busy.

use serde::Deserialize;
use serde_json::{json, Value};

use super::{
    spec as tool,
    stakes::{FromRun, Limit},
    wait, Needs, Proposal, Stakes, Toolbox, TEST_FIX,
};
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
of times without it as a control. Waits for the results. Costs money, so the person is asked first. Every \
rerun keeps the run's spending limit, if it has one. It is cheap evidence that a fix can work. To measure how often, use experiments_start.";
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
pub(super) async fn needs(tools: &Toolbox, input: &Value) -> Needs {
    match checked(tools, input).await {
        Err(why) => Needs::Refused(why),
        Ok((runs, stakes)) => {
            let mut input = input.clone();
            input["runs"] = json!(runs);
            Needs::Yes(Proposal {
                access: "spend",
                diff: None,
                stakes,
                input,
                sends: None,
            })
        }
    }
}

/// How many reruns there are with the fix, and what they and the unchanged ones would use.
async fn checked(tools: &Toolbox, input: &Value) -> Result<(usize, Stakes), String> {
    let i = Input::of(input)?;
    let ctx = tools.ctx();
    let trace = Trace::load(&ctx, &i.branch).await;
    let trace = trace.map_err(|e| e.message().to_string())?;
    if trace.branch.status.goes_on() {
        return Err("the branch is still running".into());
    }
    trace.step(i.at_step).ok_or("the branch has no such step")?;
    changes_to(&trace.branch.team, &i.changes).map_err(|e| e.message().to_string())?;
    let from = FromRun {
        branch: &i.branch,
        runs: 2 * i.runs(),
        limit: Limit::Kept,
    };
    Ok((i.runs(), from.stakes(&ctx).await?))
}

pub(super) async fn run(
    tools: &Toolbox,
    input: Value,
    told: &(dyn Fn(String) + Sync),
) -> Result<Value, String> {
    let i = Input::of(&input)?;
    let ctx = tools.ctx();
    let trace = Trace::load(&ctx, &i.branch).await;
    let trace = trace.map_err(|e| e.message().to_string())?;
    let changes = changes_to(&trace.branch.team, &i.changes);
    let changes = json!(changes.map_err(|e| e.message().to_string())?);
    let (mut pairs, mut moved) = (Pairs::default(), Value::Null);
    let ended_early = all_pairs(tools, &i, &changes, (&mut pairs, &mut moved), told).await;
    if pairs.started() == 0 {
        return Err(ended_early.unwrap_or_else(|| "nothing was started".into()));
    }
    let (with, without) = pairs.outcomes(&ctx).await;
    Ok(json!({
        "fix": input["changes"],
        "why": input["why"],
        "original": {"branch": i.branch, "status": trace.branch.status, "page": trace.page(None)},
        "from": moved,
        "with_fix": arm(&with),
        "without_fix": arm(&without),
        "ended_early": ended_early,
        "note": "Few reruns: this shows whether the fix can work, not how often it does.",
    }))
}

/// Runs the pairs one after another; why it ended before the last one, if it did.
async fn all_pairs(
    tools: &Toolbox,
    i: &Input,
    changes: &Value,
    (pairs, moved): (&mut Pairs, &mut Value),
    told: &(dyn Fn(String) + Sync),
) -> Option<String> {
    let total = i.runs();
    for n in 1..=total {
        if tools.is_stopped() {
            return Some("the person stopped the answer".into());
        }
        told(format!("Rerun {n} of {total}, with and without the fix"));
        if let Err(why) = pair(tools, i, changes, pairs, moved).await {
            return Some(why);
        }
    }
    None
}

/// The branches started so far. Each is kept from the moment it starts, so whatever goes wrong
/// later, the result names every rerun that was paid for.
#[derive(Default)]
struct Pairs {
    with: Vec<String>,
    without: Vec<String>,
}

impl Pairs {
    fn started(&self) -> usize {
        self.with.len() + self.without.len()
    }

    async fn outcomes(&self, ctx: &crate::ops::OpCtx<'_>) -> (Vec<Value>, Vec<Value>) {
        let (mut with, mut without) = (vec![], vec![]);
        for id in &self.with {
            with.push(outcome(ctx, id).await);
        }
        for id in &self.without {
            without.push(outcome(ctx, id).await);
        }
        (with, without)
    }
}

/// One rerun with the fix and one without it, at the same time.
async fn pair(
    tools: &Toolbox,
    i: &Input,
    changes: &Value,
    pairs: &mut Pairs,
    moved: &mut Value,
) -> Result<(), String> {
    let fixed = fork(tools, i, changes).await?;
    *moved = json!({"starts_at_step": fixed.start_seq, "why": fixed.reason});
    pairs.with.push(fixed.branch_id.clone());
    let mut ids = vec![fixed.branch_id];
    let control = fork(tools, i, &json!({})).await;
    if let Ok(control) = &control {
        pairs.without.push(control.branch_id.clone());
        ids.push(control.branch_id.clone());
    }
    // A rerun that started is waited for even when its partner didn't.
    wait::until_done(tools, &ids, &|_| {}).await?;
    control.map(|_| ())
}

async fn fork(
    tools: &Toolbox,
    i: &Input,
    changes: &Value,
) -> Result<crate::fork::ForkResponse, String> {
    let body = json!({ "at_seq": i.at_step, "changes": changes });
    let forked = fork_for(&tools.state, &tools.caller, &i.branch, body).await;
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
