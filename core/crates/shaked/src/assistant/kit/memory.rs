//! The assistant's memory of a project folder: what the person asked it to keep, such as their
//! preferences. It is kept in the database and never in a project file, so a project from git
//! can't give the assistant its own preferences. Each change names the version it was based on,
//! so one change never overwrites another.

use serde::Serialize;

use crate::{app::AppState, auth::Caller, ops::OpError};

/// The most memory one project folder has, in bytes.
pub const MAX_MEMORY: usize = 4096;

/// The memory of the open project folder.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Memory {
    /// The folder it is kept for; `None` when no project folder is open.
    pub folder: Option<String>,
    pub text: String,
    /// 0 while nothing was kept.
    pub version: i64,
}

/// The folder of the caller's project, which the memory is kept for: the folder itself,
/// however its path was written. A new project at the same path has the same memory.
async fn folder(state: &AppState, caller: &Caller) -> Option<String> {
    let root = state.project_for(caller).root()?.to_path_buf();
    let resolved = tokio::task::spawn_blocking(move || super::canonical(&root));
    resolved.await.ok()
}

/// The memory of the caller's project folder.
pub async fn read(state: &AppState, caller: &Caller) -> Result<Memory, OpError> {
    let Some(folder) = folder(state, caller).await else {
        return Ok(Memory {
            folder: None,
            text: String::new(),
            version: 0,
        });
    };
    let kept = state.store.at(caller).assistant_memory(&folder).await?;
    let (text, version) = kept.unwrap_or_default();
    Ok(Memory {
        folder: Some(folder),
        text,
        version,
    })
}

/// Why `text` can't be the memory, if it can't.
pub fn refused(text: &str) -> Option<String> {
    (text.len() > MAX_MEMORY).then(|| {
        format!(
            "The memory holds at most {MAX_MEMORY} bytes, and this is {}. Keep only what \
             matters for later conversations.",
            text.len()
        )
    })
}

/// Replaces the memory with `text`, if it is still at version `seen`.
pub async fn write(
    state: &AppState,
    caller: &Caller,
    text: &str,
    seen: i64,
) -> Result<Memory, OpError> {
    if let Some(why) = refused(text) {
        return Err(OpError::bad_request(why));
    }
    let Some(folder) = folder(state, caller).await else {
        let why = "The memory is kept for a project folder, and none is open. Start shaked with \
                   SHAKEDOWN_PROJECT set to one.";
        return Err(OpError::conflict(why));
    };
    let records = state.store.at(caller);
    let Some(version) = records.put_assistant_memory(&folder, text, seen).await? else {
        let why = "The memory changed since it was read, so nothing was saved. Read it again \
                   and make the change on what it says now.";
        return Err(OpError::conflict(why));
    };
    Ok(Memory {
        folder: Some(folder),
        text: text.to_string(),
        version,
    })
}
