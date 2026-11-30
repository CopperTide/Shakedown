//! The assistant: an agent in the app, on the user's own model keys, that sets things up, starts
//! and compares runs, reads them step by step to find out why they failed, and tests fixes.
//!
//! - [`turn`]: the loop that works on a question.
//! - [`hands`]: using the app the person has open, through the page that asked.
//! - [`session`], [`transcript`]: the conversation, as the model is sent it and as it is shown.
//! - [`screen`]: what the person is looking at, so their question can leave it out.
//! - [`router`], [`models`]: how strong a model a question needs, what to read first, and
//!   which skill fits.
//! - [`decide`]: decision models, which answer fixed questions with probabilities: hints on
//!   where to look first in a failed run, and which skill fits. Both are off by default.
//! - [`brief`]: what the project holds, sent with a question when it changed.
//! - [`kit`]: skills, subagents, plugins and the memory: built in, and the project's own.
//! - [`tools`]: what it can do. Operations of the registry, a few tools of its own, subagents
//!   that only read, and the tools of MCP servers a person connected.
//! - [`servers`]: the MCP client for those servers, over HTTP or a program's stdio.
//! - [`spending`]: what a question has spent, subagents included, against its limit.
//! - [`notes`], [`compact`]: making a long run, and a long conversation, short enough to read.
//! - [`kept`]: what was made of a run, kept for later questions.
//! - [`llm`]: streaming model calls laid out for the provider's prompt cache.
//!
//! Reads run right away. Whatever changes files, starts runs, spends money or deletes waits for
//! the person's decision inside the answer, then runs exactly as shown, and the model sees what
//! came of it.
//!
//! Conversations are kept in the database for the person at this machine. Their table names no
//! owner, so a shaked that serves others has no assistant yet ([`available`]).

mod brief;
mod compact;
mod decide;
pub mod hands;
mod kept;
pub mod kit;
mod listed;
pub mod llm;
mod models;
mod notes;
pub mod options;
mod prompt;
mod router;
pub mod screen;
pub mod servers;
pub mod session;
mod spending;
mod tools;
mod transcript;
mod turn;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard},
};

use crate::{
    app::AppState,
    auth::{Caller, CallerKind},
    ops::OpError,
};

use hands::{Limits, Refusal, Report, Work};
pub use models::{Models, NO_MODEL};
use options::Options;
use session::{Decision, Refused, Session};
pub use turn::Question;

/// The longest question, in bytes.
pub const MAX_QUESTION: usize = 100_000;

/// The conversations that are open, by id. Others are in the database.
#[derive(Default)]
pub struct Sessions {
    open: Mutex<HashMap<String, Arc<Session>>>,
    /// Held while a conversation is read, saved or deleted, so saves are made in order and a
    /// deleted conversation never comes back.
    records: tokio::sync::Mutex<()>,
    /// How long a page may take over a request.
    app_limits: Mutex<Limits>,
    /// The MCP servers in use.
    pub servers: servers::Pool,
}

impl Sessions {
    fn open(&self) -> MutexGuard<'_, HashMap<String, Arc<Session>>> {
        self.open.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// How long a page may take over a request.
    pub fn app_limits(&self) -> Limits {
        *self.app_limits.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Changes how long a page may take over a request, so tests need not wait.
    pub fn set_app_limits(&self, limits: Limits) {
        *self.app_limits.lock().unwrap_or_else(|e| e.into_inner()) = limits;
    }
}

/// 403 unless the caller is a person on a shaked of their own. An agent with a token has the
/// same operations over MCP; here it could agree to its own calls.
pub fn available(state: &AppState, caller: &Caller) -> Result<(), OpError> {
    if caller.kind != CallerKind::Person {
        return Err(OpError::forbidden(
            "the assistant is for people; agents use /mcp",
        ));
    }
    match state.store.layer().policy().serves_others {
        true => Err(OpError::conflict(
            "The assistant isn't available on hosted Shakedown yet",
        )),
        false => Ok(()),
    }
}

/// A new, empty conversation. It is saved with its first question.
pub fn create(state: &AppState, options: Options) -> Arc<Session> {
    let id = uuid::Uuid::new_v4().simple().to_string();
    let session = Arc::new(Session::new(id.clone(), options));
    state.assistant.open().insert(id, session.clone());
    session
}

/// The conversation `id`; 404 when there is none.
pub async fn find(state: &AppState, caller: &Caller, id: &str) -> Result<Arc<Session>, OpError> {
    if let Some(session) = state.assistant.open().get(id) {
        return Ok(session.clone());
    }
    let _records = state.assistant.records.lock().await;
    let saved = state.store.at(caller).assistant_session(id).await?;
    let mut open = state.assistant.open();
    // Another request may have opened it meanwhile: everyone uses the first.
    if let Some(session) = open.get(id) {
        return Ok(session.clone());
    }
    let (title, doc) = saved.ok_or_else(|| OpError::missing("conversation", id))?;
    let session = Arc::new(Session::open(id, &title, &doc)?);
    open.insert(id.to_string(), session.clone());
    Ok(session)
}

/// Deletes a conversation, stopping what it is working on first; 404 when there is none.
pub async fn delete(state: &AppState, caller: &Caller, id: &str) -> Result<(), OpError> {
    let _records = state.assistant.records.lock().await;
    let open = state.assistant.open().remove(id);
    if let Some(session) = &open {
        session.forget();
        session.stop();
    }
    let saved = state.store.at(caller).delete_assistant_session(id).await?;
    match saved || open.is_some() {
        true => Ok(()),
        false => Err(OpError::missing("conversation", id)),
    }
}

/// Starts working on a question. It goes on whether or not anyone follows it.
pub fn ask(
    state: &Arc<AppState>,
    caller: &Arc<Caller>,
    session: &Arc<Session>,
    question: Question,
) -> Result<(), OpError> {
    if question.text.trim().is_empty() {
        return Err(OpError::bad_request("the question is empty"));
    }
    if question.text.len() > MAX_QUESTION {
        return Err(OpError::bad_request("the question is too long"));
    }
    if let Some(why) = question.tab.refused() {
        return Err(OpError::bad_request(why));
    }
    let stopped = session.begin(&question.text).map_err(refused)?;
    let turn = turn::run(
        state.clone(),
        caller.clone(),
        session.clone(),
        question,
        stopped,
    );
    // What a request may read of its caller's secrets, the work it starts may read too.
    let scope = crate::layer::secret_scope(state.store.layer().as_ref(), caller);
    tokio::spawn(crate::secrets::scoped(scope, turn));
    Ok(())
}

/// Passes on the person's decision on a call that waits.
pub fn decide(session: &Session, item: u64, decision: Decision) -> Result<(), OpError> {
    session.decide(item, decision).map_err(refused)
}

/// What tab `page` is to do for `call`: once, and only for the tab that asked.
pub fn take(session: &Session, call: &str, page: &str) -> Result<Work, OpError> {
    session.ui_take(call, page).map_err(not_now)
}

/// How `call` went, from the tab that took it. Only the first result counts.
pub fn report(session: &Session, call: &str, page: &str, report: Report) -> Result<(), OpError> {
    session
        .ui_answer(call, page, report.bounded())
        .map_err(not_now)
}

fn not_now(why: Refusal) -> OpError {
    OpError::conflict(match why {
        Refusal::Gone => {
            "This request no longer waits: it was done, or the answer ended. Do nothing more for it."
        }
        Refusal::NotYours => "Another tab asked for this, so only that tab can do it.",
        Refusal::Taken => "This request was already taken. Do it at most once.",
        Refusal::NotTaken => "Take this request before you send how it went.",
    })
}

fn refused(why: Refused) -> OpError {
    OpError::conflict(match why {
        Refused::Deleted => "This conversation was deleted.",
        Refused::Busy => "Still working on your last question. Wait for it or stop it first.",
        Refused::NotWaiting => "This was already decided, or the answer was stopped.",
    })
}

/// Saves a conversation. A failure is logged, and the next save has everything.
async fn save(state: &AppState, caller: &Caller, session: &Session) {
    let _records = state.assistant.records.lock().await;
    if session.is_forgotten() {
        return;
    }
    let (title, doc) = session.document();
    let records = state.store.at(caller);
    if let Err(e) = records
        .save_assistant_session(&session.id, &title, &doc)
        .await
    {
        eprintln!("shaked: a conversation was not saved: {e:#}");
    }
}
