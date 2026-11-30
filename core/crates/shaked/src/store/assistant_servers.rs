//! The MCP servers a person connected for the assistant: reached at a URL or started as a
//! program. The secret (an HTTP header's value, or a program's environment) is sealed to its row
//! and never listed. A change of the URL or the command line clears it in the same statement, so
//! a secret never goes to a new address or another program. Personal use only, like the assistant's other tables.

use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use tokio_postgres::{error::SqlState, Row};
use uuid::Uuid;

use super::Scoped;
use crate::vault::{Vault, Zeroed};

/// A server as lists show it: never its secret.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ServerRow {
    pub id: Uuid,
    pub name: String,
    /// `http` or `stdio`.
    pub transport: String,
    pub url: Option<String>,
    /// The header an HTTP server's secret is sent as.
    pub header: Option<String>,
    pub command: Option<String>,
    pub args: Vec<String>,
    /// The names of a program's environment variables; their values are the secret.
    pub env: Vec<String>,
    pub has_secret: bool,
    /// Goes up with each change.
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// A server's settings, as added or changed.
pub struct PutServer<'a> {
    pub name: &'a str,
    pub transport: &'a str,
    pub url: Option<&'a str>,
    pub header: Option<&'a str>,
    pub command: Option<&'a str>,
    pub args: &'a [String],
    pub secret: SecretChange<'a>,
}

/// What a change does to the secret.
pub enum SecretChange<'a> {
    /// Keeps it, unless the URL or the command line changes.
    Keep,
    Clear,
    /// The plain secret, and the names of the variables it holds (none for a header).
    Set {
        plain: &'a [u8],
        env: &'a [String],
    },
}

/// Another server already has the name.
#[derive(Debug, thiserror::Error)]
#[error("a tool server named \"{0}\" already exists: choose another name")]
pub struct ServerNameTaken(pub String);

/// The vault context of server `id`'s secret.
fn context(id: Uuid) -> String {
    format!("assistant_server:{id}:secret")
}

const COLS: &str = "id, name, transport, url, header, command, args, env_names, \
    sealed_secret IS NOT NULL AS has_secret, version, created_at, updated_at";
const INSERT: &str = "INSERT INTO assistant_servers
    (id, name, transport, url, header, command, args, env_names, sealed_secret)
    VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)";
/// `$8` and `$9` are the secret when `$10` says to set it; otherwise it stays only while the
/// address does: the URL, or the command line (`npx` runs whatever its arguments name). Only the
/// version `$11` is changed.
const UPDATE: &str = "UPDATE assistant_servers SET name = $2, transport = $3, url = $4,
    header = $5, command = $6, args = $7,
    env_names = CASE WHEN $10 THEN $8
        WHEN url IS DISTINCT FROM $4 OR command IS DISTINCT FROM $6 OR args <> $7 THEN '[]'
        ELSE env_names END,
    sealed_secret = CASE WHEN $10 THEN $9
        WHEN url IS DISTINCT FROM $4 OR command IS DISTINCT FROM $6 OR args <> $7 THEN NULL
        ELSE sealed_secret END,
    version = version + 1, updated_at = now()
    WHERE id = $1 AND version = $11";

fn server_row(r: &Row) -> ServerRow {
    let strings = |v: Value| serde_json::from_value(v).unwrap_or_default();
    ServerRow {
        id: r.get("id"),
        name: r.get("name"),
        transport: r.get("transport"),
        url: r.get("url"),
        header: r.get("header"),
        command: r.get("command"),
        args: strings(r.get("args")),
        env: strings(r.get("env_names")),
        has_secret: r.get("has_secret"),
        version: r.get("version"),
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
    }
}

/// `e` as [`ServerNameTaken`] when it is the name's unique key.
fn named(e: anyhow::Error, name: &str) -> anyhow::Error {
    let pg = e.downcast_ref::<tokio_postgres::Error>();
    match pg.and_then(|p| p.code()) == Some(&SqlState::UNIQUE_VIOLATION) {
        true => ServerNameTaken(name.to_string()).into(),
        false => e,
    }
}

impl SecretChange<'_> {
    /// Whether it sets the secret, the sealed value and the variable names it then holds.
    fn sealed(&self, v: &Vault, id: Uuid) -> (bool, Option<Vec<u8>>, Value) {
        match self {
            SecretChange::Keep => (false, None, Value::Array(vec![])),
            SecretChange::Clear => (true, None, Value::Array(vec![])),
            SecretChange::Set { plain, env } => (
                true,
                Some(v.seal(&context(id), plain)),
                serde_json::json!(env),
            ),
        }
    }
}

impl Scoped<'_> {
    /// Every server, by name.
    pub async fn assistant_servers(&self) -> Result<Vec<ServerRow>> {
        let sql = format!("SELECT {COLS} FROM assistant_servers ORDER BY name");
        Ok(self
            .query(&sql, &[])
            .await?
            .iter()
            .map(server_row)
            .collect())
    }

    /// The server `id`.
    pub async fn assistant_server(&self, id: Uuid) -> Result<Option<ServerRow>> {
        let sql = format!("SELECT {COLS} FROM assistant_servers WHERE id = $1");
        Ok(self.query_opt(&sql, &[&id]).await?.as_ref().map(server_row))
    }

    /// The server named `name` with its secret opened, to connect to it.
    pub async fn open_assistant_server(
        &self,
        v: &Vault,
        name: &str,
    ) -> Result<Option<(ServerRow, Option<Zeroed>)>> {
        let sql = format!("SELECT {COLS}, sealed_secret FROM assistant_servers WHERE name = $1");
        let Some(r) = self.query_opt(&sql, &[&name]).await? else {
            return Ok(None);
        };
        let row = server_row(&r);
        let sealed: Option<Vec<u8>> = r.get("sealed_secret");
        let secret = sealed.map(|s| v.open(&context(row.id), &s));
        let secret = secret.transpose().map_err(anyhow::Error::msg)?;
        Ok(Some((row, secret)))
    }

    /// Adds a server; [`ServerNameTaken`] when the name is used.
    pub async fn add_assistant_server(&self, v: &Vault, s: &PutServer<'_>) -> Result<ServerRow> {
        let id = Uuid::new_v4();
        let (_, sealed, env) = s.secret.sealed(v, id);
        let args = serde_json::json!(s.args);
        let tx = self.store.tx(self.caller).await?;
        let params: [&(dyn tokio_postgres::types::ToSql + Sync); 9] = [
            &id,
            &s.name,
            &s.transport,
            &s.url,
            &s.header,
            &s.command,
            &args,
            &env,
            &sealed,
        ];
        tx.execute(INSERT, &params)
            .await
            .map_err(|e| named(e, s.name))?;
        tx.commit().await?;
        let added = self.assistant_server(id).await?;
        Ok(added.expect("the server just added"))
    }

    /// Changes server `id`, if it is still at version `seen`: `None` when there is no such
    /// server or it changed meanwhile.
    pub async fn change_assistant_server(
        &self,
        v: &Vault,
        id: Uuid,
        seen: i64,
        s: &PutServer<'_>,
    ) -> Result<Option<ServerRow>> {
        let (set, sealed, env) = s.secret.sealed(v, id);
        let args = serde_json::json!(s.args);
        let params: [&(dyn tokio_postgres::types::ToSql + Sync); 11] = [
            &id,
            &s.name,
            &s.transport,
            &s.url,
            &s.header,
            &s.command,
            &args,
            &env,
            &sealed,
            &set,
            &seen,
        ];
        let tx = self.store.tx(self.caller).await?;
        let changed = tx.execute(UPDATE, &params).await;
        let changed = changed.map_err(|e| named(e, s.name))?;
        tx.commit().await?;
        match changed {
            0 => Ok(None),
            _ => self.assistant_server(id).await,
        }
    }

    /// Deletes server `id`: false when there is none.
    pub async fn delete_assistant_server(&self, id: Uuid) -> Result<bool> {
        let sql = "DELETE FROM assistant_servers WHERE id = $1";
        Ok(self.execute(sql, &[&id]).await? > 0)
    }
}
