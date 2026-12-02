//! Trying things out: start a run, rerun a recorded one from a step with a change, or compare
//! changed teams with the one that ran. Each starts from a recorded branch, so a caller names
//! only what is different; what it starts is checked and metered as its HTTP route's is.

use std::collections::{BTreeMap, HashMap};

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::{input, schema, Access, IdInput, OpCtx, OpError, OpFn, OpFuture, Operation};
use crate::{
    api::{branches::fork_for, experiments::create_experiment, runs::start_for},
    experiment,
    fork::apply_changes,
    model::{AgentKind, Change, RunStartPayload, Runner, Team},
    trace::Trace,
};

/// The runs per setup of a comparison that doesn't say.
const RUNS: i32 = 3;

pub(super) fn ops() -> Vec<Operation> {
    let op = |name, area, summary, access, method, path, input_schema, run| Operation {
        name,
        area,
        summary,
        access,
        method,
        path,
        target: None,
        input_schema,
        run,
    };
    vec![
        op("runs.start", "Runs", "Starts a run: a recorded branch's task and team again, with changes if you name some. Costs money",
            Access::Spend, "POST", "/api/runs/start", schema::<StartInput>, start as OpFn),
        op("runs.fork", "Runs", "Puts every system back as it was just before a step of a finished branch and runs on from there, with a change to an agent if you name one. The cheapest way to test one fix. At step 1 (the run's start) with no change, it retries a run a provider error ended, and the retry counts in its experiment. Keeps the run's spending limit, if it has one. Costs money",
            Access::Spend, "POST", "/api/branches/{id}/rerun", schema::<ForkInput>, fork),
        op("experiments.start", "Experiments", "Compares changed teams with the team of a recorded branch on the same task: every team runs the same number of times on paired seeds. Use it to see whether a change helps beyond one lucky run. Costs money",
            Access::Spend, "POST", "/api/experiments/start", schema::<TrialInput>, trial),
        op("experiments.results", "Experiments", "An experiment's results so far: each setup's pass rate with its range, failed checks, cost, time and runs",
            Access::Read, "GET", "/api/experiments/{id}/results", schema::<IdInput>, results),
    ]
}

/// What to change about one agent. What is missing stays as it is.
#[derive(Debug, Default, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AgentChange {
    /// A whole new prompt.
    #[serde(default)]
    prompt: Option<String>,
    /// Text to add at the end of its prompt: the way to add one rule.
    #[serde(default)]
    add_to_prompt: Option<String>,
    /// Another model.
    #[serde(default)]
    model: Option<String>,
    /// Another provider for an API agent, such as `openrouter` or `anthropic`.
    #[serde(default)]
    provider: Option<String>,
    /// Another kind of agent: `claude_code`, `codex` or `open` (an API model).
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    kind: Option<AgentKind>,
    /// True keeps it from writing, false lets it write.
    #[serde(default)]
    read_only: Option<bool>,
    /// Exactly the world tools it may use.
    #[serde(default)]
    tools: Option<Vec<String>>,
}

pub(crate) type Changes = BTreeMap<String, AgentChange>;

/// `changes` to `team` as the engine takes them; 422 for an agent it doesn't have.
pub(crate) fn changes_to(
    team: &Team,
    changes: &Changes,
) -> Result<HashMap<String, Change>, OpError> {
    let one = |(id, c): (&String, &AgentChange)| {
        let agent = team.agents.iter().find(|a| a.id == *id).ok_or_else(|| {
            let known: Vec<&str> = team.agents.iter().map(|a| a.id.as_str()).collect();
            super::unprocessable(format!(
                "the team has no agent {id:?} (it has {})",
                known.join(", ")
            ))
        })?;
        let base = c.prompt.as_ref().unwrap_or(&agent.prompt);
        let added = |more: &String| format!("{}\n\n{}", base.trim_end(), more.trim());
        let change = Change {
            prompt: (c.add_to_prompt.as_ref().map(added)).or_else(|| c.prompt.clone()),
            model: c.model.clone(),
            kind: c.kind,
            provider: c.provider.clone(),
            read_only: c.read_only,
            tools: c.tools.clone(),
        };
        Ok((id.clone(), change))
    };
    changes.iter().map(one).collect()
}

/// A run like a recorded one.
#[derive(Deserialize, JsonSchema)]
struct StartInput {
    /// The recorded branch whose task, team, runner and disruptions to use.
    like: String,
    /// What to change, by agent id.
    #[serde(default)]
    changes: Changes,
    /// Leave out the disruptions the recorded run had.
    #[serde(default)]
    without_disruptions: bool,
    /// The most the run may spend on models, in dollars.
    #[serde(default)]
    max_cost_usd: Option<f64>,
}

/// A rerun from a step.
#[derive(Deserialize, JsonSchema)]
struct ForkInput {
    /// The finished branch to rerun.
    id: String,
    /// The step to go back to: the world is put back as it was just before it, and the agent of
    /// that step runs again. Claude Code and Codex agents start again from their own first step.
    at_step: i64,
    /// What to change, by agent id. Only agents that run at or after the step can change.
    #[serde(default)]
    changes: Changes,
    /// Ids of scheduled disruptions to take out from the step on.
    #[serde(default)]
    remove_disruptions: Vec<String>,
}

/// Changed teams to compare with a recorded branch's.
#[derive(Deserialize, JsonSchema)]
struct TrialInput {
    /// The recorded branch whose task, team, runner and disruptions are the baseline.
    like: String,
    /// The changed teams. The unchanged team always runs too, as `Baseline`.
    variants: Vec<Variant>,
    /// How often each team runs, the baseline too (3 when missing). More runs tell small
    /// differences apart and cost more.
    #[serde(default)]
    runs: Option<i32>,
    /// The most each run may spend on models, in dollars.
    #[serde(default)]
    max_cost_usd: Option<f64>,
    /// The experiment's name.
    #[serde(default)]
    name: Option<String>,
}

/// One changed team.
#[derive(Deserialize, JsonSchema)]
struct Variant {
    /// A short name that says what is different, such as `Check stock first`.
    name: String,
    /// What to change, by agent id.
    #[serde(default)]
    changes: Changes,
    /// Agents to leave out of the team, by id.
    #[serde(default)]
    remove_agents: Vec<String>,
    /// How the team runs: `chain`, `concurrent` or `dispatch` (as it did when missing).
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    runner: Option<Runner>,
}

/// What a recorded branch ran, to run again.
struct Recorded {
    task: String,
    team: Team,
    runner: Runner,
    benchmark: Option<String>,
    scenario: Option<Value>,
    /// Its spending limit, which a new run keeps unless another is named.
    max_cost_usd: Option<f64>,
}

impl Recorded {
    async fn load(ctx: &OpCtx<'_>, id: &str) -> Result<Recorded, OpError> {
        let trace = Trace::load(ctx, id).await?;
        let start = RunStartPayload::of(&trace.events);
        let start = start.ok_or_else(|| super::unprocessable("the branch never started".into()))?;
        let rules = crate::recorded::rules(&trace.events);
        Ok(Recorded {
            task: start.task_id.clone().unwrap_or_default(),
            team: trace.branch.team,
            runner: rules.runner,
            benchmark: start.benchmark.clone(),
            scenario: asked_for(&start)?,
            max_cost_usd: rules.max_cost_usd,
        })
    }

    /// `changes` made to its team.
    fn changed(&self, changes: &Changes) -> Result<Team, OpError> {
        Ok(apply_changes(&self.team, &changes_to(&self.team, changes)?))
    }

    fn setup(&self, name: &str, team: &Team, runner: Runner) -> Value {
        json!({ "name": name, "team": team, "runner": runner })
    }
}

/// The request behind a recorded scenario: its disruptions by id and parameters. A scenario
/// with anything a request can't ask for again (timed events, generators, a stepped clock, the
/// world's own data) is refused: without it the new run would be of something else.
fn asked_for(start: &RunStartPayload) -> Result<Option<Value>, OpError> {
    let scenario = start.scenario.as_ref().unwrap_or(&Value::Null);
    let has = |key: &&&str| match &scenario[**key] {
        Value::Null => false,
        Value::Array(all) => !all.is_empty(),
        _ => true,
    };
    let world = json!(start.world).to_string();
    let data = world.contains("\"world_data\"").then_some("world_data");
    let parts = ["timed", "generators", "clock", "world_data"];
    if let Some(part) = parts.iter().find(has).copied().or(data) {
        return Err(super::unprocessable(format!(
            "this run's scenario has {part}, which can't be started again from its record; \
             deploy its experiment again, or fork the run"
        )));
    }
    let one = |d: &Value| Some(json!({ "id": d["id"].as_str()?, "params": d["params"] }));
    let listed = scenario["disruptions"].as_array();
    let disruptions: Vec<Value> = listed.into_iter().flatten().filter_map(one).collect();
    Ok((!disruptions.is_empty()).then(|| json!({ "disruptions": disruptions })))
}

fn start<'a>(ctx: &'a OpCtx<'a>, _: &'static Operation, value: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let i: StartInput = input(value)?;
        let was = Recorded::load(ctx, &i.like).await?;
        let scenario = was.scenario.clone().filter(|_| !i.without_disruptions);
        let body = json!({
            "task_id": was.task,
            "team": was.changed(&i.changes)?,
            "runner": was.runner,
            "benchmark": was.benchmark,
            "scenario": scenario,
            "max_cost_usd": i.max_cost_usd.or(was.max_cost_usd),
        });
        let app = ctx.app("starting a run")?;
        let started = start_for(app, &ctx.caller, body).await?;
        Ok(with_page(started))
    })
}

/// `started` with the app's page of its branch.
fn with_page(mut started: Value) -> Value {
    let id = |key: &str| started[key].as_str().unwrap_or_default().to_string();
    let page = format!("/runs/{}/{}", id("run_id"), id("branch_id"));
    started["page"] = json!(page);
    started
}

fn fork<'a>(ctx: &'a OpCtx<'a>, _: &'static Operation, value: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let i: ForkInput = input(value)?;
        let app = ctx.app("forking a run")?;
        let trace = Trace::load(ctx, &i.id).await?;
        let body = json!({
            "at_seq": i.at_step,
            "changes": changes_to(&trace.branch.team, &i.changes)?,
            "disruptions": { "remove": i.remove_disruptions },
        });
        let forked = fork_for(app, &ctx.caller, &i.id, body).await?;
        Ok(with_page(json!({
            "run_id": trace.branch.run_id,
            "branch_id": forked.branch_id,
            "starts_at_step": forked.start_seq,
            "moved_from_step": forked.moved_from,
            "why_moved": forked.reason,
        })))
    })
}

fn trial<'a>(ctx: &'a OpCtx<'a>, _: &'static Operation, value: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let i: TrialInput = input(value)?;
        let was = Recorded::load(ctx, &i.like).await?;
        let mut setups = vec![was.setup("Baseline", &was.team, was.runner)];
        for v in &i.variants {
            setups.push(was.setup(&v.name, &variant(&was, v)?, v.runner.unwrap_or(was.runner)));
        }
        let mut body = Map::new();
        let mut put = |key: &str, v: Value| (!v.is_null()).then(|| body.insert(key.into(), v));
        put("task", json!(was.task));
        put("setups", json!(setups));
        put("runs", json!(i.runs.unwrap_or(RUNS)));
        put("name", json!(i.name));
        put("benchmark", json!(was.benchmark));
        put("scenario", json!(was.scenario));
        put("max_cost_usd", json!(i.max_cost_usd.or(was.max_cost_usd)));
        let req = serde_json::from_value(Value::Object(body));
        let req = req.map_err(|e| OpError::bad_request(e.to_string()))?;
        let app = ctx.app("starting an experiment")?;
        let made = create_experiment(app, &ctx.caller, None, req).await?;
        Ok(
            json!({ "experiment_id": made.head.id, "name": made.head.name,
            "page": format!("/experiments/{}", made.head.id) }),
        )
    })
}

/// The team of a variant: agents left out, then changes made.
fn variant(was: &Recorded, v: &Variant) -> Result<Team, OpError> {
    let mut team = was.changed(&v.changes)?;
    let known = |id: &String| team.agents.iter().any(|a| a.id == *id);
    if let Some(id) = v.remove_agents.iter().find(|id| !known(id)) {
        return Err(super::unprocessable(format!(
            "the team has no agent {id:?} to remove"
        )));
    }
    team.agents.retain(|a| !v.remove_agents.contains(&a.id));
    if team.agents.is_empty() {
        return Err(super::unprocessable(format!(
            "{}: a team needs at least one agent",
            v.name
        )));
    }
    Ok(team)
}

/// How many runs `experiments.start` starts with `args`, the baseline's too.
pub(crate) fn runs_of(args: &Value) -> usize {
    let each = args["runs"].as_u64().unwrap_or(RUNS as u64) as usize;
    let teams = args["variants"].as_array().map_or(0, Vec::len) + 1;
    teams.saturating_mul(each)
}

fn results<'a>(ctx: &'a OpCtx<'a>, _: &'static Operation, value: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let IdInput { id } = input(value)?;
        let app = ctx.app("reading an experiment")?;
        let records = app.store.at(&ctx.caller);
        let stored = records.experiment(&id).await.map_err(OpError::internal)?;
        let stored = stored.ok_or_else(|| OpError::missing("experiment", &id))?;
        let detail = experiment::detail(records, &stored).await;
        let detail = detail.map_err(OpError::internal)?;
        let mut out = serde_json::to_value(detail).map_err(|e| OpError::internal(e.into()))?;
        out["page"] = json!(format!("/experiments/{id}"));
        Ok(out)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::AgentSpec;

    fn recorded() -> Recorded {
        let agent = |id: &str| AgentSpec::new(id, AgentKind::ClaudeCode).with_prompt("Be kind.\n");
        Recorded {
            task: "27".into(),
            team: Team {
                id: "t".into(),
                name: "T".into(),
                agents: vec![agent("triage"), agent("resolver")],
            },
            runner: Runner::Chain,
            benchmark: None,
            scenario: None,
            max_cost_usd: None,
        }
    }

    fn changes(v: Value) -> Changes {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn a_rule_is_added_to_the_prompt_and_the_rest_stays() {
        let c = changes(json!({"resolver": {"add_to_prompt": "Exchange first."}}));
        let team = recorded().changed(&c).unwrap();
        assert_eq!(team.agents[1].prompt, "Be kind.\n\nExchange first.");
        assert_eq!(team.agents[0], recorded().team.agents[0]);
    }

    #[test]
    fn an_unknown_agent_is_named_with_the_ones_there_are() {
        let c = changes(json!({"reviewer": {"model": "haiku"}}));
        let e = recorded().changed(&c).unwrap_err();
        assert!(e.message().contains("triage, resolver"), "{}", e.message());
    }

    #[test]
    fn a_variant_can_drop_an_agent_but_not_all_of_them() {
        let make = |ids: &[&str]| Variant {
            name: "Solo".into(),
            changes: Changes::new(),
            remove_agents: ids.iter().map(|s| s.to_string()).collect(),
            runner: None,
        };
        let solo = variant(&recorded(), &make(&["triage"])).unwrap();
        assert_eq!(solo.agents.len(), 1);
        assert!(variant(&recorded(), &make(&["triage", "resolver"])).is_err());
        assert!(variant(&recorded(), &make(&["nobody"])).is_err());
    }

    fn started(scenario: Value) -> RunStartPayload {
        RunStartPayload {
            scenario: Some(scenario),
            ..RunStartPayload::default()
        }
    }

    #[test]
    fn a_recorded_scenario_is_asked_for_again_by_id() {
        let recorded = json!({"disruptions": [{"id": "lost-write", "label": "A write is lost",
            "part": "retail", "params": {"after": 0}, "disruption": {"do": {}}}], "timed": []});
        let again = json!({"disruptions": [{"id": "lost-write", "params": {"after": 0}}]});
        assert_eq!(asked_for(&started(recorded)).unwrap(), Some(again));
        assert_eq!(
            asked_for(&started(json!({"disruptions": []}))).unwrap(),
            None
        );
    }

    /// A baseline that leaves part of the scenario out would be compared as if it were the run.
    #[test]
    fn a_scenario_that_cannot_be_asked_for_is_refused() {
        for (part, value) in [
            ("timed", json!([{"at": 1}])),
            ("generators", json!([{}])),
            ("clock", json!({"step_ms": 1})),
        ] {
            let e = asked_for(&started(json!({ part: value }))).unwrap_err();
            assert!(e.message().contains(part), "{}", e.message());
        }
    }
}
