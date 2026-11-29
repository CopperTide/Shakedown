//! Waiting for runs and experiments to end.

use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Value};

use super::{spec as tool, Toolbox, WAIT};
use crate::experiment;

const EVERY: Duration = Duration::from_secs(1);
/// The longest one call waits.
const PATIENCE: Duration = Duration::from_secs(30 * 60);
/// The most branches one call waits for.
const MAX_BRANCHES: usize = 50;

pub(super) fn spec() -> Value {
    let about =
        "Waits until some branches, or an experiment's runs, have ended, for up to 30 minutes. \
Use it after starting something whose result you need. Costs nothing.";
    let properties = json!({
        "branches": {"type": "array", "items": {"type": "string"}},
        "experiment": {"type": "string", "description": "An experiment's id."},
    });
    tool(WAIT, about, properties, &[])
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Input {
    branches: Vec<String>,
    experiment: Option<String>,
}

pub(super) async fn run(
    tools: &Toolbox<'_>,
    input: Value,
    told: &(dyn Fn(String) + Sync),
) -> Result<Value, String> {
    let i: Input = serde_json::from_value(input).map_err(|e| e.to_string())?;
    match (&i.experiment, i.branches.len()) {
        (Some(id), _) => experiment_done(tools, id, told).await,
        (None, 0) => Err("name the branches or the experiment to wait for".into()),
        (None, n) if n > MAX_BRANCHES => Err(format!("at most {MAX_BRANCHES} branches")),
        (None, _) => until_done(tools, &i.branches, told).await,
    }
}

/// Waits until `ids` have all ended; how each did. An error names what is still running when
/// the time is up.
pub(super) async fn until_done(
    tools: &Toolbox<'_>,
    ids: &[String],
    told: &(dyn Fn(String) + Sync),
) -> Result<Value, String> {
    let started = Instant::now();
    loop {
        let mut branches = vec![];
        for id in ids {
            let records = tools.state.store.at(tools.caller);
            let found = records
                .find_branch(id)
                .await
                .map_err(|e| format!("{e:#}"))?;
            branches.push(found.ok_or_else(|| format!("there is no branch {id:?}"))?);
        }
        let open = branches.iter().filter(|b| b.status.goes_on()).count();
        if open == 0 {
            let line = |b: &crate::model::Branch| {
                json!({"branch": b.id, "status": b.status, "error": b.error,
                    "page": format!("/runs/{}/{}", b.run_id, b.id)})
            };
            return Ok(json!({ "branches": branches.iter().map(line).collect::<Vec<_>>() }));
        }
        told(format!("{} of {} have ended", ids.len() - open, ids.len()));
        pause(started, open).await?;
    }
}

async fn experiment_done(
    tools: &Toolbox<'_>,
    id: &str,
    told: &(dyn Fn(String) + Sync),
) -> Result<Value, String> {
    let started = Instant::now();
    loop {
        let records = tools.state.store.at(tools.caller);
        let stored = records.experiment(id).await.map_err(|e| format!("{e:#}"))?;
        let stored = stored.ok_or_else(|| format!("there is no experiment {id:?}"))?;
        let listed = experiment::list(records)
            .await
            .map_err(|e| format!("{e:#}"))?;
        let listed = listed.iter().find(|l| l.head.id == id);
        let (ended, runs) = listed.map_or((0, 0), |l| {
            let sum = |f: fn(&experiment::SetupLine) -> usize| l.setups.iter().map(f).sum();
            (sum(|s| s.ended), sum(|s| s.runs))
        });
        if stored.ended_at.is_some() {
            return Ok(json!({"experiment": id, "ended": true, "runs": ended,
                "page": format!("/experiments/{id}"), "next": "experiments_results"}));
        }
        told(format!("{ended} of {runs} runs have ended"));
        pause(started, runs.saturating_sub(ended)).await?;
    }
}

/// Waits a moment before looking again; an error when the time is up.
async fn pause(started: Instant, open: usize) -> Result<(), String> {
    if started.elapsed() > PATIENCE {
        return Err(format!(
            "{open} still running after 30 minutes. They go on; wait again if you need them."
        ));
    }
    tokio::time::sleep(EVERY).await;
    Ok(())
}
