//! Starting a fork: the new branch, its world restored, and its agents (or its driver) running
//! again.

use crate::{auth::Caller, store::Scoped};
use std::{collections::HashMap, sync::Arc};

use serde::Serialize;

use super::{
    apply_changes, disruptions, part_plans, prepare, rerun, settle_changes, ForkError, ForkPlan,
    ForkRequest, PartPlan, Rerun, TEAM_AND_CHANGES, TEAM_NOT_EXTERNAL,
};
use crate::{
    app::AppState,
    clock::BranchClock,
    exec::{BranchCtx, StoreRecords},
    external,
    model::*,
    overhead::{self, Cat},
    recorded,
    runner::{self, StartPoint},
    world::{Plan, World},
};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ForkResponse {
    pub branch_id: String,
    pub start_seq: i64,
    pub moved_from: Option<i64>,
    pub reason: Option<String>,
    /// For a run an external system drives: each agent's recorded history before `start_seq`
    /// and its endpoints on the new branch, which is live and waits for the system to resume it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agents: Option<Vec<external::Resumable>>,
    /// For a run a Code connection drives: `relaunched` when shaked started its driver again for
    /// the new branch (with `SHAKEDOWN_FORK_OF`), `failed` when it couldn't (the branch then ended
    /// `failed`, saying why).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver: Option<&'static str>,
}

impl ForkResponse {
    /// The response for the new branch `branch_id`, started where `plan` says.
    fn new(branch_id: String, plan: &ForkPlan) -> ForkResponse {
        ForkResponse {
            branch_id,
            start_seq: plan.start_seq,
            moved_from: plan.moved_from,
            reason: plan.reason.clone(),
            agents: None,
            driver: None,
        }
    }
}

/// Forks `branch_id` at `at_seq` with `changes`, restoring exactly, and starts the new branch,
/// for the local owner.
pub async fn fork(
    state: &Arc<AppState>,
    branch_id: &str,
    at_seq: i64,
    changes: HashMap<String, Change>,
) -> Result<ForkResponse, ForkError> {
    let req = ForkRequest {
        changes,
        ..ForkRequest::at(at_seq, RestoreMode::Exact)
    };
    let local = Arc::new(Caller::person());
    fork_with(state, &local, branch_id, req).await
}

/// Forks `branch_id` as `req` asks and starts the new branch running. A refusal comes before
/// anything is recorded; a replay that fails ends the new branch `infra_error`.
pub async fn fork_with(
    state: &Arc<AppState>,
    scope: &Arc<Caller>,
    branch_id: &str,
    mut req: ForkRequest,
) -> Result<ForkResponse, ForkError> {
    let records = state.store.at(scope);
    let parent = finished_branch(records, branch_id).await?;
    settle_changes(&parent.team, &mut req.changes, &state.config.providers);
    let events = records.events(branch_id).await?;
    let (rerun, world) = prepare(state, records, &parent, &events, &req).await?;
    let start = rerun.plan.start_seq;
    let schedule = disruptions::calls(&req.disruptions, &rerun.bench, &events, start);
    let schedule = schedule.map_err(ForkError::Disruptions)?;
    let task_id = task_of(records, &events, &parent).await?;
    let team = new_team(&parent.team, &events, &req)?;
    let rules = fork_rules(records, &parent.id, &events, req.max_cost_usd).await?;
    let new_id = create_child(records, &parent, &rerun, (&team, &rules), &req).await?;
    let child = (parent.id.as_str(), new_id.as_str());
    let (world, restore_ms) =
        start_child_world(state, records, &events, child, &rerun, world).await?;
    let ctx = BranchCtx::new(new_id, Arc::new(world), team, task_id.clone());
    let ctx = child_ctx(state, ctx, rules, &rerun, scope, restore_ms);
    reschedule(state, &ctx, &schedule).await?;
    if ctx.rules.runner == Runner::External {
        let ids = (parent.run_id.as_str(), parent.id.as_str(), task_id.as_str());
        return Ok(external_child(state, scope, ctx, &rerun.plan, &events, ids).await);
    }
    Ok(spawn_child(state, ctx, rerun.plan))
}

/// Makes the new branch of a run an external system drives live, its world time window watched,
/// and for a run a Code connection drove starts its driver again (`ids`: run, parent, task).
async fn external_child(
    state: &Arc<AppState>,
    scope: &Caller,
    ctx: BranchCtx,
    plan: &ForkPlan,
    events: &[Event],
    ids: (&str, &str, &str),
) -> ForkResponse {
    let conn = ctx.rules.connection.clone();
    let mut res = live_child(state, ctx, plan, events).await;
    crate::window::watch(state, &res.branch_id);
    if let Some(conn) = conn {
        res.driver = Some(relaunch(state, scope, &conn, ids, &res.branch_id).await);
    }
    res
}

/// The rules a fork runs under: its run's (from `RunStart`), with the spend limit `asked`, else
/// the parent's limit on record (so a fork of a fork keeps its parent's), else the run's. The
/// limit holds the fork's own spend from the fork point: its estimate starts from zero.
async fn fork_rules(
    records: Scoped<'_>,
    parent_id: &str,
    events: &[Event],
    asked: Option<f64>,
) -> anyhow::Result<Rules> {
    let mut rules = recorded::rules(events);
    let parents = records.rules_on_record(parent_id).await?;
    let inherited = parents.map_or(rules.max_cost_usd, |r| r.max_cost_usd);
    rules.max_cost_usd = asked.and_then(crate::budget::positive).or(inherited);
    Ok(rules)
}

/// The new branch's context: its rules, the clock at the fork point, the caller, and the time
/// restoring took.
fn child_ctx(
    state: &AppState,
    ctx: BranchCtx,
    rules: Rules,
    rerun: &Rerun,
    scope: &Arc<Caller>,
    restore_ms: f64,
) -> BranchCtx {
    let store = StoreRecords::new(state.store.clone(), scope.clone(), ctx.branch_id.clone());
    let clock = BranchClock::for_rules(&rules, rerun.clock_ms);
    let ctx = ctx
        .with_rules(rules)
        .with_clock(clock)
        .with_caller(scope.clone())
        .with_records(Arc::new(store));
    ctx.overhead.add(Cat::Restore, restore_ms);
    ctx
}

/// Makes the fork's change to the scheduled disruptions on the new branch's world (its setup
/// steps), before any agent. A part that refuses it stops the world and ends the branch
/// `infra_error` saying why.
async fn reschedule(
    state: &AppState,
    ctx: &BranchCtx,
    calls: &[parts::proto::SetupCall],
) -> Result<(), ForkError> {
    let exec = crate::exec::ToolExec::new(state.store.clone());
    let Err(e) = exec.setup(ctx, calls).await else {
        return Ok(());
    };
    ctx.world.stop().await;
    runner::setup_failed(ctx.scoped(&state.store), &ctx.branch_id, e.clone()).await;
    let part = calls.first().map(|c| c.part.clone()).unwrap_or_default();
    Err(ForkError::Refused(crate::restore::Refused {
        part,
        reason: e,
    }))
}

/// Starts the Code connection `conn_id`'s driver again for the new branch `branch_id` of a fork
/// of `(run, parent, task)`: `relaunched`, or `failed` (the branch ended `failed`, saying why).
async fn relaunch(
    state: &Arc<AppState>,
    scope: &Caller,
    conn_id: &str,
    (run_id, parent, task_id): (&str, &str, &str),
    branch_id: &str,
) -> &'static str {
    let ids = crate::driver::RunIds {
        run_id,
        branch_id,
        task_id,
        fork_of: Some(parent),
    };
    match crate::launch::launch_driver(state, scope, conn_id, ids).await {
        Some(_) => "relaunched",
        None => "failed",
    }
}

/// The new branch's team: the one the request gives (a run an external system drives only, and
/// without agent changes), else the parent's with the changes applied.
pub(super) fn new_team(
    parent: &Team,
    events: &[Event],
    req: &ForkRequest,
) -> Result<Team, ForkError> {
    let Some(team) = &req.team else {
        return Ok(apply_changes(parent, &req.changes));
    };
    if recorded::rules(events).runner != Runner::External {
        return Err(ForkError::TeamChange(TEAM_NOT_EXTERNAL));
    }
    if !req.changes.is_empty() {
        return Err(ForkError::TeamChange(TEAM_AND_CHANGES));
    }
    Ok(team.clone())
}

/// Makes the new branch of an external run live, for its system to resume: the response gives
/// each agent's history before the fork point and its endpoints.
async fn live_child(
    state: &AppState,
    ctx: BranchCtx,
    plan: &ForkPlan,
    events: &[Event],
) -> ForkResponse {
    let (branch_id, base) = (ctx.branch_id.clone(), state.config.public_base());
    let mut agents =
        external::resumables(base, &branch_id, &ctx.roster.team, events, plan.start_seq);
    for a in &mut agents {
        a.endpoints = external::agent_endpoints(state, &ctx, &a.spec.id);
    }
    runner::go_live(state, Arc::new(ctx)).await;
    ForkResponse {
        agents: Some(agents),
        ..ForkResponse::new(branch_id, plan)
    }
}

/// How each part of a fork of `branch_id` at `at_seq` would be restored in `mode` (what the
/// rerun panel shows before forking).
pub async fn restore_preview(
    state: &AppState,
    scope: &Caller,
    branch_id: &str,
    at_seq: i64,
    restore: RestoreMode,
) -> Result<Vec<PartPlan>, ForkError> {
    let records = state.store.at(scope);
    let branch = records
        .find_branch(branch_id)
        .await?
        .ok_or_else(|| ForkError::UnknownBranch(branch_id.to_string()))?;
    let events = records.events(branch_id).await?;
    let req = ForkRequest::at(at_seq, restore);
    let (rerun, _) = prepare(state, records, &branch, &events, &req).await?;
    Ok(part_plans(&rerun, &events))
}

/// Runs the new branch from the plan's start point; the response names where it started.
fn spawn_child(state: &Arc<AppState>, ctx: BranchCtx, plan: ForkPlan) -> ForkResponse {
    let res = ForkResponse::new(ctx.branch_id.clone(), &plan);
    let start = StartPoint {
        agent_index: plan.agent_index,
        resume: plan.resume,
        notes: plan.notes,
    };
    runner::spawn_branch(state, Arc::new(ctx), start);
    res
}

/// The branch to fork: it must exist and have finished.
async fn finished_branch(records: Scoped<'_>, branch_id: &str) -> Result<Branch, ForkError> {
    match records.find_branch(branch_id).await? {
        None => Err(ForkError::UnknownBranch(branch_id.to_string())),
        Some(b) if b.status.goes_on() => Err(ForkError::BranchRunning),
        Some(b) => Ok(b),
    }
}

/// Records the new branch: the parent's run, the fork point, the effective team and rules, the
/// changes, and how its world is restored.
async fn create_child(
    store: Scoped<'_>,
    parent: &Branch,
    rerun: &Rerun,
    (team, rules): (&Team, &Rules),
    req: &ForkRequest,
) -> anyhow::Result<String> {
    let changes_json = serde_json::to_value(&req.changes)?;
    let plan = &rerun.plan;
    let from = Some((parent.id.as_str(), plan.start_seq));
    let swapped = (req.team.as_ref()).map(|t| format!("the team changed to {}", t.name));
    let note = join_notes([plan.reason.clone().or(swapped), widened(&parent.team, req)]);
    let id = store
        .create_branch(&parent.run_id, from, team, &changes_json, note)
        .await?;
    store
        .set_restore(&id, req.restore, &rerun.restored())
        .await?;
    store.set_rules(&id, rules).await?;
    Ok(id)
}

/// The fork note's word on tools the fork gives agents beyond their setup's list, if any.
fn widened(parent: &Team, req: &ForkRequest) -> Option<String> {
    let added = super::tools_added(parent, &req.changes);
    let each = added
        .iter()
        .map(|(agent, tools)| format!("{agent}: {}", tools.join(", ")));
    let each: Vec<String> = each.collect();
    (!each.is_empty()).then(|| format!("tools added beyond the setup ({})", each.join("; ")))
}

/// The notes given, joined; None when there is none.
fn join_notes(notes: [Option<String>; 2]) -> Option<String> {
    let given: Vec<String> = notes.into_iter().flatten().collect();
    (!given.is_empty()).then(|| given.join("; "))
}

/// The task of the run: from `RunStart`, else from the run row.
async fn task_of(records: Scoped<'_>, events: &[Event], parent: &Branch) -> anyhow::Result<String> {
    if let Some(t) = RunStartPayload::of(events).and_then(|s| s.task_id) {
        return Ok(t);
    }
    let run = records.run(&parent.run_id).await?;
    run.map(|r| r.task_id)
        .ok_or_else(|| anyhow::anyhow!("no run {} for branch {}", parent.run_id, parent.id))
}

/// Copies the parent's events before the fork point to the new branch (`(parent, new_id)`) and
/// starts its world from `planned` as the rerun plans it, with the run's benchmark and seed: the
/// world, and how long restoring it took. A failure ends the new branch `infra_error` with its
/// message.
async fn start_child_world(
    state: &AppState,
    records: Scoped<'_>,
    events: &[Event],
    (parent, new_id): (&str, &str),
    rerun: &Rerun,
    planned: Plan,
) -> Result<(World, f64), ForkError> {
    let started = async {
        let start = rerun.plan.start_seq;
        records.copy_prefix(parent, new_id, start).await?;
        let since = std::time::Instant::now();
        let world = rerun::start_world(state, events, new_id, rerun, planned).await?;
        Ok((world, overhead::ms_since(since)))
    }
    .await;
    if let Err(e) = &started {
        let error = match e {
            ForkError::Internal(e) => format!("{e:#}"),
            e => e.to_string(),
        };
        runner::setup_failed(records, new_id, error).await;
    }
    started
}
