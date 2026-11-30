//! Pausing, resuming and stopping a live branch (`POST /api/branches/{id}/pause`, `/resume`,
//! `/stop`; the work is in [`run_control`], which the `runs.control` operation shares), asking
//! for a save point (`/save`) and reading its clock.

use crate::auth::Who;
use std::sync::Arc;

use axum::{
    extract::{Path, State},
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};

use super::{ApiError, ApiResult};
use crate::{
    app::AppState,
    exec::ToolExec,
    model::{SavePointPayload, SAVE_ASKED},
    run_control::{self, live, Control},
};

pub(super) fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/branches/{id}/pause", post(pause))
        .route("/api/branches/{id}/resume", post(resume))
        .route("/api/branches/{id}/stop", post(stop))
        .route("/api/branches/{id}/save", post(save))
        .route("/api/branches/{id}/clock", get(clock))
}

/// `POST /api/branches/{id}/pause`: new tool calls and model calls wait, the world clock stops.
async fn pause(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    let done = run_control::apply(&state, &caller, &id, Control::Pause).await;
    Ok(Json(done?))
}

/// `POST /api/branches/{id}/resume`: the calls that wait go on, the world clock runs again.
async fn resume(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    let done = run_control::apply(&state, &caller, &id, Control::Resume).await;
    Ok(Json(done?))
}

/// `POST /api/branches/{id}/stop`: the run ends `stopped`, unscored.
async fn stop(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    let done = run_control::apply(&state, &caller, &id, Control::Stop).await;
    Ok(Json(done?))
}

/// `POST /api/branches/{id}/save`: saves the parts that save at points and changed, as a save
/// point: `{"seq", "saves"}` (`seq` null and `saves` empty when nothing was unsaved).
async fn save(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    let ctx = live(&state, &caller, &id).await?;
    if ctx.lifecycle.is_closed() {
        return Err(ApiError::conflict("the run is not running"));
    }
    let exec = ToolExec::new(state.store.clone());
    let made = exec.save_point(&ctx, SAVE_ASKED).await;
    let made = made.map_err(|e| ApiError::new(axum::http::StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let Some(e) = made else {
        return Ok(Json(json!({"seq": null, "saves": {}})));
    };
    let saves = e.decode::<SavePointPayload>().unwrap_or_default().saves;
    Ok(Json(json!({"seq": e.seq, "saves": saves})))
}

/// `GET /api/branches/{id}/clock`: the branch clock, its speed, whether it stands still, and the
/// world's time (`world_ms = world_epoch_ms + clock_ms`).
async fn clock(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    let ctx = live(&state, &caller, &id).await?;
    let events = ctx.records().events().await?;
    let epoch = crate::recorded::world_epoch_ms(&events);
    let clock_ms = ctx.clock.now_ms();
    Ok(Json(json!({
        "clock_ms": clock_ms, "speed": ctx.clock.speed(), "paused": ctx.clock.is_paused(),
        "world_epoch_ms": epoch, "world_ms": epoch + clock_ms,
        "utc_offset_min": crate::recorded::world_utc_offset_min(&events),
    })))
}

/// True when the live branch `id` is paused (a branch that isn't live never is).
pub(super) fn is_paused(state: &AppState, id: &str) -> bool {
    state.live.get(id).is_some_and(|c| c.flow.is_paused())
}
