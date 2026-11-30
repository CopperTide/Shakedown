//! Pausing, resuming and stopping a run, whatever drives its agents. The routes
//! (`POST /api/branches/{id}/pause`, `/resume`, `/stop`) and the `runs.control` operation both
//! call this. A branch a worker in a sandbox runs is not live here: the control box holds it
//! itself ([`holds`]), whether its worker is connected or not, and tells the worker.

use std::sync::Arc;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    api::ApiError, app::AppState, auth::Caller, exec::BranchCtx, model::Hold, runner, worker::holds,
};

/// What to do with a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Control {
    /// New tool calls and model calls wait, and the world clock stops.
    Pause,
    /// The calls that wait go on, and the world clock runs again.
    Resume,
    /// The run ends `stopped`, unscored.
    Stop,
}

impl Control {
    pub fn as_str(self) -> &'static str {
        match self {
            Control::Pause => "pause",
            Control::Resume => "resume",
            Control::Stop => "stop",
        }
    }
}

/// What a stop pressed by a person says.
const STOPPED_BY_HAND: &str = "stopped";

/// Does `control` to branch `id`. Pausing and resuming answer `{paused, changed}`, stopping
/// `{stopping}`.
pub async fn apply(
    state: &Arc<AppState>,
    caller: &Caller,
    id: &str,
    control: Control,
) -> Result<Value, ApiError> {
    match control {
        Control::Pause => pause(state, caller, id).await,
        Control::Resume => resume(state, caller, id).await,
        Control::Stop => stop(state, caller, id).await,
    }
}

/// The live branch `id`: 409 when it has ended (or never ran here), 404 when there is none.
pub(crate) async fn live(
    state: &AppState,
    caller: &Caller,
    id: &str,
) -> Result<Arc<BranchCtx>, ApiError> {
    if let Some(ctx) = state.live.get(id) {
        return Ok(ctx);
    }
    match state.store.at(caller).find_branch(id).await? {
        Some(_) => Err(ApiError::conflict("the run is not running")),
        None => Err(ApiError::missing("branch", id)),
    }
}

/// Puts branch `id` on `hold` when a sandbox's worker runs it (see [`holds`]): whether the hold
/// changed; None when it runs here, or no longer runs. 404 when the caller can't see it.
async fn relayed(
    state: &Arc<AppState>,
    caller: &Caller,
    id: &str,
    hold: Hold,
) -> Result<Option<bool>, ApiError> {
    if state.live.contains(id) {
        return Ok(None);
    }
    let at = state.store.at(caller);
    if at.find_branch(id).await?.is_none() {
        return Err(ApiError::missing("branch", id));
    }
    if !state.links.has(id) && !at.is_linked(id).await? {
        return Ok(None);
    }
    // The branch records for its link's caller once its worker started.
    let acting = state.links.started(id).and_then(|l| l.caller());
    let acting = acting.unwrap_or_else(|| Arc::new(caller.clone()));
    let changed = holds::put(state, &acting, id, hold, STOPPED_BY_HAND).await?;
    Ok(Some(changed))
}

/// Whether the branch is paused now, and whether the request changed that.
fn paused(ctx: &BranchCtx, changed: bool) -> Value {
    json!({"paused": ctx.flow.is_paused(), "changed": changed})
}

async fn pause(state: &Arc<AppState>, caller: &Caller, id: &str) -> Result<Value, ApiError> {
    if let Some(changed) = relayed(state, caller, id, Hold::Paused).await? {
        return Ok(json!({"paused": true, "changed": changed}));
    }
    let ctx = live(state, caller, id).await?;
    Ok(paused(&ctx, ctx.pause().await?))
}

async fn resume(state: &Arc<AppState>, caller: &Caller, id: &str) -> Result<Value, ApiError> {
    if let Some(changed) = relayed(state, caller, id, Hold::Running).await? {
        return Ok(json!({"paused": false, "changed": changed}));
    }
    let ctx = live(state, caller, id).await?;
    let lasted = ctx.resume_lasting().await?;
    if let Some(by) = lasted {
        // Expiry counts only unpaused time: the branch's proxy tickets and run tokens move too.
        state.proxy.tickets.extend(id, by);
        ctx.scoped(&state.store).extend_run_tokens(id, by).await?;
    }
    Ok(paused(&ctx, lasted.is_some()))
}

/// shaked's own runner ends the branch on its task; the stream says when it has. A queued
/// cloud run ends at once.
async fn stop(state: &Arc<AppState>, caller: &Caller, id: &str) -> Result<Value, ApiError> {
    if crate::hosting::stop_queued(state, caller, id).await? {
        return Ok(json!({"stopping": true}));
    }
    if relayed(state, caller, id, Hold::STOPPED).await?.is_some() {
        return Ok(json!({"stopping": true}));
    }
    let ctx = live(state, caller, id).await?;
    let state = state.clone();
    let stopped = crate::api::detached(async move { Ok(runner::stop(&state, &ctx).await) });
    Ok(json!({"stopping": stopped.await?}))
}
