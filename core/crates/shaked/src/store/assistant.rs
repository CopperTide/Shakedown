//! The assistant's conversations and its notes on runs, in the metadata database. Both are for
//! personal use only: their tables name no owner, so a shaked that serves others calls none of
//! this (`crate::assistant`).

use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::Serialize;

use super::Scoped;

/// A conversation in the list of conversations.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionRow {
    pub id: String,
    pub title: String,
    pub updated_at: DateTime<Utc>,
}

/// How many conversations the list shows.
const LISTED: i64 = 50;

impl Scoped<'_> {
    /// The latest conversations, newest first.
    pub async fn assistant_sessions(&self) -> Result<Vec<SessionRow>> {
        let sql = "SELECT id, title, updated_at FROM assistant_sessions
                   ORDER BY updated_at DESC, id LIMIT $1";
        let rows = self.query(sql, &[&LISTED]).await?;
        let row = |r: &tokio_postgres::Row| SessionRow {
            id: r.get("id"),
            title: r.get("title"),
            updated_at: r.get("updated_at"),
        };
        Ok(rows.iter().map(row).collect())
    }

    /// The title of the conversation `id` and what was saved of it.
    pub async fn assistant_session(&self, id: &str) -> Result<Option<(String, String)>> {
        let sql = "SELECT title, doc FROM assistant_sessions WHERE id = $1";
        let row = self.query_opt(sql, &[&id]).await?;
        Ok(row.map(|r| (r.get("title"), r.get("doc"))))
    }

    /// Saves the conversation `id`, new or changed.
    pub async fn save_assistant_session(&self, id: &str, title: &str, doc: &str) -> Result<()> {
        self.execute(
            "INSERT INTO assistant_sessions (id, title, doc) VALUES ($1, $2, $3)
             ON CONFLICT (id) DO UPDATE SET title = $2, doc = $3, updated_at = now()",
            &[&id, &title, &doc],
        )
        .await?;
        Ok(())
    }

    /// Deletes the conversation `id`; false when there is none.
    pub async fn delete_assistant_session(&self, id: &str) -> Result<bool> {
        let sql = "DELETE FROM assistant_sessions WHERE id = $1";
        Ok(self.execute(sql, &[&id]).await? > 0)
    }

    /// The notes kept under `key`.
    pub async fn assistant_note(&self, key: &str) -> Result<Option<String>> {
        let sql = "SELECT doc FROM assistant_notes WHERE key = $1";
        let row = self.query_opt(sql, &[&key]).await?;
        Ok(row.map(|r| r.get("doc")))
    }

    /// Keeps notes under `key`. Another call may have kept its own meanwhile: either will do.
    pub async fn keep_assistant_note(&self, key: &str, doc: &str) -> Result<()> {
        self.execute(
            "INSERT INTO assistant_notes (key, doc) VALUES ($1, $2) ON CONFLICT (key) DO NOTHING",
            &[&key, &doc],
        )
        .await?;
        Ok(())
    }
}
