//! What a helper made of a run, kept in the database so a later question needn't pay for it
//! again: notes on long runs, and a decision model's answers. It is kept under a hash of
//! everything it was made from, and nothing in it is about a question. It is only a cache:
//! failing to keep something costs only a later call.

use serde::{de::DeserializeOwned, Serialize};
use sha2::{Digest, Sha256};

use crate::{app::AppState, auth::Caller};

pub struct Kept<'a> {
    pub state: &'a AppState,
    pub caller: &'a Caller,
    /// True where this may be used (not where shaked serves others: the table names no owner).
    pub on: bool,
}

impl Kept<'_> {
    pub async fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        if !self.on {
            return None;
        }
        let doc = self.state.store.at(self.caller).assistant_note(key).await;
        serde_json::from_str(&doc.ok()??).ok()
    }

    pub async fn put(&self, key: &str, made: &impl Serialize) {
        if let (true, Ok(doc)) = (self.on, serde_json::to_string(made)) {
            let records = self.state.store.at(self.caller);
            if let Err(e) = records.keep_assistant_note(key, &doc).await {
                eprintln!("shaked: the assistant's notes were not kept: {e:#}");
            }
        }
    }
}

/// The hash of `parts`, to keep what was made from them under.
pub fn key(parts: &[&str]) -> String {
    let mut hash = Sha256::new();
    for part in parts {
        // Each part's length first, so no two lists of parts read the same.
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part.as_bytes());
    }
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}
