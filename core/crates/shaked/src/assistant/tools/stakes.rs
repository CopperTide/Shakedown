//! What a call that starts runs would really use: the run or the files it starts from, how many
//! runs it starts and the spending limit that applies to them, named in the call or not. The
//! person decides on these facts, and a yes counts only while they are still the same.

use serde_json::Value;
use shakedown_project::Id;

use crate::{
    budget,
    ops::{deploy, trial_ops, OpCtx},
    trace::Trace,
};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Stakes {
    /// What the person reads, a line each.
    pub facts: Vec<String>,
    /// The files it would run, as they are now: compared again after the yes.
    pub files: Vec<String>,
}

/// Runs started from a recorded one.
pub(super) struct FromRun<'a> {
    pub branch: &'a str,
    pub runs: usize,
    pub limit: Limit,
}

/// Where the spending limit comes from.
pub(super) enum Limit {
    /// A fork keeps its run's.
    Kept,
    /// A new run has the one the call names, else the recorded run's, else this shaked's.
    Named(Option<f64>),
}

/// What operation `op` would use; nothing for one that starts no runs. Err says why it can't.
pub(super) async fn of(ctx: &OpCtx<'_>, op: &str, args: &Value) -> Result<Stakes, String> {
    let text = |key: &str| args[key].as_str().unwrap_or_default();
    let limit = Limit::Named(args["max_cost_usd"].as_f64());
    let (branch, runs, limit) = match op {
        "experiments.deploy" => return deployed(ctx, text("id")).await,
        "runs.control" => return controlled(ctx, text("id"), text("action")).await,
        "experiments.start" => (text("like"), trial_ops::runs_of(args), limit),
        "runs.start" => (text("like"), 1, limit),
        "runs.fork" => (text("id"), 1, Limit::Kept),
        _ => return Ok(Stakes::default()),
    };
    let from = FromRun {
        branch,
        runs,
        limit,
    };
    from.stakes(ctx).await
}

impl FromRun<'_> {
    pub(super) async fn stakes(&self, ctx: &OpCtx<'_>) -> Result<Stakes, String> {
        let trace = Trace::load(ctx, self.branch).await;
        let trace = trace.map_err(|e| e.message().to_string())?;
        let rules = crate::recorded::rules(&trace.events);
        // Not its status: a run that ends while the person decides changes nothing they agree to.
        let source = format!("Uses {}", named(&trace));
        let limit = match self.limit {
            Limit::Kept => rules.max_cost_usd,
            Limit::Named(named) => or_default(named.or(rules.max_cost_usd)),
        };
        Ok(Stakes {
            facts: vec![source, spends(limit, self.runs)],
            files: Vec::new(),
        })
    }
}

/// `the run of task 27 by The team (branch b1)`.
fn named(trace: &Trace) -> String {
    let task = crate::model::RunStartPayload::of(&trace.events).and_then(|s| s.task_id);
    format!(
        "the run of task {} by {} (branch {})",
        task.as_deref().unwrap_or("unknown"),
        trace.branch.team.name,
        trace.branch.id
    )
}

/// What pausing, resuming or stopping a run changes: which run, how it stands now, and what it
/// may spend while it goes on.
async fn controlled(ctx: &OpCtx<'_>, branch: &str, action: &str) -> Result<Stakes, String> {
    let does = match action {
        "pause" => "Pauses",
        "resume" => "Resumes",
        "stop" => "Stops, unscored,",
        _ => return Err("action must be pause, resume or stop".into()),
    };
    let trace = Trace::load(ctx, branch).await;
    let trace = trace.map_err(|e| e.message().to_string())?;
    let rules = crate::recorded::rules(&trace.events);
    let status = trace.branch.status.as_str();
    let limit = match rules.max_cost_usd {
        Some(limit) => format!("Its spending limit is ${limit:.2} of model costs"),
        None => "It has no spending limit".into(),
    };
    Ok(Stakes {
        facts: vec![
            format!("{does} {}, which is {status} now", named(&trace)),
            limit,
        ],
        files: Vec::new(),
    })
}

async fn deployed(ctx: &OpCtx<'_>, id: &str) -> Result<Stakes, String> {
    let plan = async {
        let project = ctx.project.current().await?;
        deploy::plan(&project, &Id::parse(id)?)
    };
    let plan = plan.await.map_err(|e| e.message().to_string())?;
    let (setups, each) = (plan.setups.len(), plan.per_setup);
    let runs = setups * each;
    Ok(Stakes {
        facts: vec![
            format!(
                "Starts {runs} run{}: {each} for each of {}",
                plural(runs),
                plan.setups.join(", ")
            ),
            format!("Scenario {}, world {}", plan.scenario, plan.world),
            spends(or_default(plan.limit), runs),
        ],
        files: plan.files,
    })
}

fn plural(n: usize) -> &'static str {
    match n {
        1 => "",
        _ => "s",
    }
}

/// A new run's limit: the one named, else this shaked's default.
fn or_default(named: Option<f64>) -> Option<f64> {
    named
        .and_then(budget::positive)
        .or_else(budget::env_default)
}

/// What each of `runs` runs may spend.
fn spends(limit: Option<f64>, runs: usize) -> String {
    match (limit, runs) {
        (None, _) => "No spending limit set".into(),
        (Some(each), 1) => format!("Stops at about ${each:.2} of model costs"),
        (Some(each), _) => format!(
            "Each run stops at about ${each:.2} of model costs, ${:.2} in total",
            each * runs as f64
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_is_told_per_run_and_in_total() {
        assert_eq!(spends(Some(2.0), 1), "Stops at about $2.00 of model costs");
        let all = "Each run stops at about $0.10 of model costs, $0.60 in total";
        assert_eq!(spends(Some(0.1), 6), all);
        assert_eq!(spends(None, 6), "No spending limit set");
    }
}
