//! The assistant over HTTP: its conversations, asking in one, following the answer as it is
//! worked on, deciding on a call that waits, stopping, the page taking and answering what the
//! assistant asks of it, its kit and its memory. For people only ([`assistant::available`]).

use std::{convert::Infallible, sync::Arc, time::Duration};

use axum::{
    extract::{Path, State},
    response::sse::{Event as SseEvent, KeepAlive, Sse},
    routing::{get, post},
    Json, Router,
};
use futures_util::{stream, Stream};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::{broadcast, broadcast::error::RecvError, watch};

use super::{ApiResult, JsonBody, OptionalJson};
use crate::{
    app::AppState,
    assistant::{
        self,
        hands::{Report, Tab},
        kit::memory::{self as kit_memory, Memory},
        options::{Options, Tier},
        screen::Screen,
        session::{Decision, Session},
        Models, Question, NO_MODEL,
    },
    auth::Who,
    store::SessionRow,
};

/// How long a stream stays quiet before it says that it is alive.
const PING_EVERY: Duration = Duration::from_secs(10);

pub(super) fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/assistant", get(status))
        .route("/api/assistant/sessions", get(list).post(create))
        .route(
            "/api/assistant/sessions/{id}",
            get(get_one).delete(delete_one),
        )
        .route("/api/assistant/sessions/{id}/events", get(events))
        .route("/api/assistant/sessions/{id}/messages", post(ask))
        .route("/api/assistant/sessions/{id}/decisions", post(decide))
        .route("/api/assistant/sessions/{id}/stop", post(stop))
        .route("/api/assistant/sessions/{id}/ui/{call}/take", post(take))
        .route("/api/assistant/sessions/{id}/ui/{call}", post(report))
        .route("/api/assistant/kit", get(kit))
        .route("/api/assistant/memory", get(memory).put(remember))
}

/// `{folder, skills, agents, problems}`: the skills and subagents there are, built in and the
/// project's, and the files that were left out.
async fn kit(State(state): State<Arc<AppState>>, Who(caller): Who) -> ApiResult<Value> {
    assistant::available(&state, &caller)?;
    let kit = assistant::kit::Kit::of(&state.project_for(&caller)).await;
    Ok(Json(kit.view()))
}

/// `{folder, text, version}`: what the assistant keeps for the open project folder.
async fn memory(State(state): State<Arc<AppState>>, Who(caller): Who) -> ApiResult<Memory> {
    assistant::available(&state, &caller)?;
    Ok(Json(kit_memory::read(&state, &caller).await?))
}

/// A new memory, and the version it was based on (0 while there is none).
#[derive(Deserialize)]
struct Remembered {
    text: String,
    version: i64,
}

/// Replaces the memory; 409 when it changed since `version`.
async fn remember(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    JsonBody(req): JsonBody<Remembered>,
) -> ApiResult<Memory> {
    assistant::available(&state, &caller)?;
    let kept = kit_memory::write(&state, &caller, &req.text, req.version).await;
    Ok(Json(kept?))
}

/// `{ready, why?, models?}`: whether it can answer, and with which models.
async fn status(State(state): State<Arc<AppState>>, Who(caller): Who) -> ApiResult<Value> {
    if let Err(e) = assistant::available(&state, &caller) {
        return Ok(Json(json!({"ready": false, "why": e.message()})));
    }
    let Some(models) = Models::of(&state, &caller).await else {
        return Ok(Json(json!({"ready": false, "why": NO_MODEL})));
    };
    let at = |t: Tier| models.at(t).label();
    Ok(Json(json!({"ready": true, "models": {
        "fast": at(Tier::Fast), "main": at(Tier::Main), "deep": at(Tier::Deep),
        "router": models.routers.first().map(|m| m.label()),
    }})))
}

async fn list(State(state): State<Arc<AppState>>, Who(caller): Who) -> ApiResult<Vec<SessionRow>> {
    assistant::available(&state, &caller)?;
    Ok(Json(state.store.at(&caller).assistant_sessions().await?))
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct NewSession {
    /// How it is worked on: for the evaluation, which turns one part off at a time.
    options: Options,
}

async fn create(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    OptionalJson(req): OptionalJson<NewSession>,
) -> ApiResult<Value> {
    assistant::available(&state, &caller)?;
    Ok(Json(assistant::create(&state, req.options).view()))
}

async fn get_one(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    assistant::available(&state, &caller)?;
    Ok(Json(assistant::find(&state, &caller, &id).await?.view()))
}

async fn delete_one(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    assistant::available(&state, &caller)?;
    assistant::delete(&state, &caller, &id).await?;
    Ok(Json(json!({ "deleted": id })))
}

#[derive(Deserialize)]
struct Asked {
    text: String,
    #[serde(default)]
    screen: Screen,
    /// The id of the tab that asks, which does what the app tools ask for.
    #[serde(default)]
    page: Option<String>,
    /// Whether the person shares their screen with the assistant.
    #[serde(default)]
    shared: bool,
}

async fn ask(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    Path(id): Path<String>,
    JsonBody(req): JsonBody<Asked>,
) -> ApiResult<Value> {
    assistant::available(&state, &caller)?;
    let session = assistant::find(&state, &caller, &id).await?;
    let question = Question {
        text: req.text,
        screen: req.screen,
        tab: Tab {
            id: req.page,
            shared: req.shared,
        },
    };
    assistant::ask(&state, &caller, &session, question)?;
    Ok(Json(json!({ "running": true })))
}

#[derive(Deserialize)]
struct Decided {
    /// The item that shows the call.
    item: u64,
    #[serde(flatten)]
    decision: Decision,
}

async fn decide(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    Path(id): Path<String>,
    JsonBody(req): JsonBody<Decided>,
) -> ApiResult<Value> {
    assistant::available(&state, &caller)?;
    let session = assistant::find(&state, &caller, &id).await?;
    assistant::decide(&session, req.item, req.decision)?;
    Ok(Json(json!({ "decided": true })))
}

async fn stop(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    assistant::available(&state, &caller)?;
    assistant::find(&state, &caller, &id).await?.stop();
    Ok(Json(json!({ "stopped": true })))
}

/// A tab that takes a request it asked for.
#[derive(Deserialize)]
struct Taking {
    page: String,
}

/// `{do, agreed, warned}`: what the tab is to do. Once; 409 ever after.
async fn take(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    Path((id, call)): Path<(String, String)>,
    JsonBody(req): JsonBody<Taking>,
) -> ApiResult<Value> {
    assistant::available(&state, &caller)?;
    let session = assistant::find(&state, &caller, &id).await?;
    let work = assistant::take(&session, &call, &req.page)?;
    Ok(Json(json!(work)))
}

/// How a request went, from the tab that took it.
#[derive(Deserialize)]
struct Reported {
    page: String,
    result: Report,
}

async fn report(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    Path((id, call)): Path<(String, String)>,
    JsonBody(req): JsonBody<Reported>,
) -> ApiResult<Value> {
    assistant::available(&state, &caller)?;
    let session = assistant::find(&state, &caller, &id).await?;
    assistant::report(&session, &call, &req.page, req.result)?;
    Ok(Json(json!({ "received": true })))
}

/// The conversation as it is, then each change to it, as server-sent events. The first event is
/// always the whole conversation, so a page that reconnects is up to date at once. A quiet stream
/// pings: pages can't see comments, and a proxy may keep a connection open after shaked ended it.
async fn events(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    Path(id): Path<String>,
) -> Result<Sse<impl Stream<Item = Result<SseEvent, Infallible>>>, super::ApiError> {
    assistant::available(&state, &caller)?;
    let session = assistant::find(&state, &caller, &id).await?;
    let (view, changes) = session.follow();
    let follower = Follower {
        session,
        first: Some(view),
        changes,
        shutdown: state.shutdown.subscribe(),
    };
    let events = stream::unfold(follower, |mut f| async move {
        let change = f.next().await?;
        Some((Ok(SseEvent::default().data(change.to_string())), f))
    });
    let ping = SseEvent::default().data(r#"{"type":"ping"}"#);
    Ok(Sse::new(events).keep_alive(KeepAlive::new().interval(PING_EVERY).event(ping)))
}

struct Follower {
    session: Arc<Session>,
    first: Option<Value>,
    changes: broadcast::Receiver<Value>,
    shutdown: watch::Receiver<bool>,
}

impl Follower {
    /// The next thing to send; `None` once shaked shuts down. A page that fell too far behind
    /// is sent the whole conversation again.
    async fn next(&mut self) -> Option<Value> {
        if let Some(view) = self.first.take() {
            return Some(view);
        }
        let change = tokio::select! {
            change = self.changes.recv() => change,
            _ = self.shutdown.wait_for(|down| *down) => return None,
        };
        match change {
            Ok(change) => Some(change),
            Err(RecvError::Closed) => None,
            Err(RecvError::Lagged(_)) => {
                let (view, changes) = self.session.follow();
                self.changes = changes;
                Some(view)
            }
        }
    }
}
