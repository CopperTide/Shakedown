//! `/api/assistant/servers`: the MCP servers the assistant may use (Settings › Assistant). A
//! secret goes in and never comes back out. Adding or testing a server is the person's yes to
//! contacting it for its tools. For people only, like the rest of the assistant
//! ([`assistant::available`]); never an operation of the registry, so no program can add a
//! server over MCP.

use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post, put},
    Json, Router,
};
use serde_json::{json, Value};
use uuid::Uuid;

use super::{ApiError, ApiResult, JsonBody};
use crate::{
    app::AppState,
    assistant::{
        self,
        servers::{self, settings::Settings, Spec},
    },
    auth::{Caller, Who},
    store::{ServerNameTaken, ServerRow, ValueNotKept},
};

pub(super) fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/assistant/servers", get(list).post(add))
        .route("/api/assistant/servers/{id}", put(change).delete(remove))
        .route("/api/assistant/servers/{id}/test", post(test))
}

/// `{servers: [ServerRow]}`, by name, without their secrets.
async fn list(State(state): State<Arc<AppState>>, Who(caller): Who) -> ApiResult<Value> {
    assistant::available(&state, &caller)?;
    let servers = state.store.at(&caller).assistant_servers().await?;
    Ok(Json(json!({ "servers": servers })))
}

/// Adds a server: the server as kept, with `warnings` (see [`with_warnings`]); 409 when the
/// name is taken.
async fn add(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    JsonBody(settings): JsonBody<Settings>,
) -> ApiResult<Value> {
    assistant::available(&state, &caller)?;
    let checked = settings.checked(state.store.layer().policy());
    let checked = checked.map_err(ApiError::bad)?;
    let (vault, put) = (state.vault().map_err(vault_error)?, checked.put());
    let added = state
        .store
        .at(&caller)
        .add_assistant_server(&vault, &put)
        .await;
    Ok(Json(with_warnings(added.map_err(refused)?, &settings)))
}

/// `row` with `warnings`: what in `settings` may not work as meant, such as an argument that
/// looks like a relative path, for the page to show. Empty when there is nothing.
fn with_warnings(row: ServerRow, settings: &Settings) -> Value {
    let mut out = json!(row);
    out["warnings"] = json!(settings.warnings());
    out
}

/// Changes a server if it is still at `version`; 409 when it changed meanwhile. A new URL or
/// command line clears the secret, unless a new one comes with it. The server is stopped, so the
/// next use has the new settings. The answer is the server with `warnings`, as for [`add`].
async fn change(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    Path(id): Path<Uuid>,
    JsonBody(settings): JsonBody<Settings>,
) -> ApiResult<Value> {
    assistant::available(&state, &caller)?;
    let Some(seen) = settings.version else {
        return Err(ApiError::bad(
            "send the version you changed (the server's `version`)",
        ));
    };
    let checked = settings.checked(state.store.layer().policy());
    let checked = checked.map_err(ApiError::bad)?;
    let (vault, put) = (state.vault().map_err(vault_error)?, checked.put());
    let records = state.store.at(&caller);
    let changed = records
        .change_assistant_server(&vault, id, seen, &put)
        .await;
    let changed = changed.map_err(refused)?;
    state.assistant.servers.forget(id);
    match changed {
        Some(row) => Ok(Json(with_warnings(row, &settings))),
        None => Err(gone_or_changed(&records, id).await),
    }
}

/// 404 when there is no server `id`, else 409: it changed since the version sent.
async fn gone_or_changed(records: &crate::store::Scoped<'_>, id: Uuid) -> ApiError {
    match records.assistant_server(id).await {
        Ok(Some(_)) => ApiError::conflict(
            "this server was changed meanwhile: load it again and make your change on that",
        ),
        Ok(None) => ApiError::missing("tool server", &id.to_string()),
        Err(e) => e.into(),
    }
}

/// Deletes a server, and stops it.
async fn remove(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    Path(id): Path<Uuid>,
) -> ApiResult<Value> {
    assistant::available(&state, &caller)?;
    let deleted = state.store.at(&caller).delete_assistant_server(id).await?;
    state.assistant.servers.forget(id);
    match deleted {
        true => Ok(Json(json!({ "deleted": id }))),
        false => Err(ApiError::missing("tool server", &id.to_string())),
    }
}

/// Connects and lists the tools: `{ok: true, tools: [{name, description}], left_out?}`, or
/// `{ok: false, error}`. The list is kept for the assistant.
async fn test(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    Path(id): Path<Uuid>,
) -> ApiResult<Value> {
    assistant::available(&state, &caller)?;
    let spec = spec_of(&state, &caller, id).await?;
    let policy = state.store.layer().policy();
    // A first start may fetch what the program runs: Settings waits longer than the model.
    let start = servers::client::FIRST_START;
    let listed = state
        .assistant
        .servers
        .tools(policy, spec, (true, start))
        .await;
    Ok(Json(match listed {
        Ok(listed) => {
            let tools = listed.tools.iter();
            let tools: Vec<Value> = tools
                .map(|t| json!({"name": t.name, "description": t.description}))
                .collect();
            json!({"ok": true, "tools": tools, "left_out": listed.left_out})
        }
        Err(failure) => json!({"ok": false, "error": failure.said()}),
    }))
}

/// The server `id`, ready to reach; 404 when there is none.
async fn spec_of(state: &AppState, caller: &Caller, id: Uuid) -> Result<Spec, ApiError> {
    let row = state.store.at(caller).assistant_server(id).await?;
    let row = row.ok_or_else(|| ApiError::missing("tool server", &id.to_string()))?;
    let spec = servers::spec(state, caller, &row.name).await;
    let spec = spec.map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    spec.ok_or_else(|| ApiError::missing("tool server", &id.to_string()))
}

fn vault_error(e: String) -> ApiError {
    ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e)
}

/// 409 for a name another server has; 400 for a saved value that can't be kept.
fn refused(e: anyhow::Error) -> ApiError {
    if let Some(not_kept) = e.downcast_ref::<ValueNotKept>() {
        return ApiError::bad(not_kept.to_string());
    }
    match e.downcast_ref::<ServerNameTaken>() {
        Some(taken) => ApiError::conflict(taken.to_string()),
        None => e.into(),
    }
}
