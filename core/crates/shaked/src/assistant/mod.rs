//! The assistant: an agent in the app, on the user's own model keys, that sets things up, starts
//! and compares runs, reads them step by step to find out why they failed, and tests fixes.
//!
//! - [`turn`]: the loop that works on a question.
//! - [`session`], [`transcript`]: the conversation, as the model is sent it and as it is shown.
//! - [`screen`]: what the person is looking at, so their question can leave it out.
//! - [`router`], [`models`]: how strong a model a question needs, and what to read first.
//! - [`tools`]: what it can do. Operations of the registry, and a few tools of its own.
//! - [`notes`], [`compact`]: making a long run, and a long conversation, short enough to read.
//! - [`llm`]: streaming model calls laid out for the provider's prompt cache.
//!
//! Reads run right away. Whatever changes files, starts runs, spends money or deletes waits for
//! the person's decision inside the answer, then runs exactly as shown, and the model sees what
//! came of it.
//!
//! Conversations are kept in the database for the person at this machine. Their table names no
//! owner, so a shaked that serves others has no assistant yet ([`available`]).

mod compact;
pub mod llm;
mod models;
mod notes;
pub mod options;
mod prompt;
mod router;
pub mod screen;
pub mod session;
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
}

impl Sessions {
    fn open(&self) -> MutexGuard<'_, HashMap<String, Arc<Session>>> {
        self.open.lock().unwrap_or_else(|e| e.into_inner())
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
