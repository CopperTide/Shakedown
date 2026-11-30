//! Other tools: the MCP servers a person connected in Settings › Assistant, as a client speaks
//! to them (MCP 2025-06-18). They are kept in the database, never in a project file: a project
//! from git must not be able to start programs or send data away.
//!
//! - [`client`]: the protocol, the same over any transport: initialize, list tools page by page,
//!   call one, answer the server's `ping`, and what may be tried again.
//! - [`http`]: streamable HTTP, with JSON or an event stream for an answer.
//! - [`stdio`]: a program shaked starts, one message per line.
//! - [`pool`]: the servers in use, started when first used and stopped when idle.
//! - [`settings`]: what a person sends to add or change a server, checked.
//! - [`tool`]: a server's tool, its name, description and schema checked and bounded.
//!
//! Names, descriptions and results come from the server, so they are data for the model, never
//! instructions.

pub mod client;
pub mod hide;
mod http;
pub mod pool;
pub mod readable;
pub mod settings;
mod stdio;
mod tool;

use std::{sync::Arc, time::Duration};

use crate::{app::AppState, auth::Caller, store::ServerRow, vault::Zeroed};
use hide::Hider;

pub use client::Failure;
pub use pool::Pool;
pub use tool::{valid_name, Listed, Tool};

/// The MCP version this client speaks.
pub const PROTOCOL: &str = "2025-06-18";
/// The versions a server may answer with: this one, and the one before, which differs only in
/// what this client doesn't use.
const SPOKEN: [&str; 2] = [PROTOCOL, "2025-03-26"];
/// The longest a request may take, a tool's call included.
pub const MAX_CALL: Duration = Duration::from_secs(60);
/// The most a server may send in answer to one request, in bytes; also the longest line of a
/// program's output.
pub const MAX_RESPONSE: usize = 5 * 1024 * 1024;
/// How long a server's list of tools is kept.
pub const TOOLS_KEPT: Duration = Duration::from_secs(10 * 60);
/// How long a server may go unused before it is stopped.
pub const IDLE: Duration = Duration::from_secs(5 * 60);
/// The most of a program's error output kept for an error message, in bytes.
pub const MAX_STDERR: usize = 2_000;

/// Where a person adds a server; said when none is connected.
pub const WHERE_TO_ADD: &str = "No tool server is connected. The person can add one under \
Settings › Assistant › Tool servers (/settings/assistant).";

/// How to reach a server.
pub enum Reach {
    /// Streamable HTTP at `url`, with the secret sent as `header`.
    Http { url: String, header: Option<String> },
    /// A program, started without a shell, with these variables besides `PATH` and `HOME`.
    Stdio {
        command: String,
        args: Vec<String>,
        env: Vec<(String, String)>,
    },
}

/// A server as it is to be reached now: its settings with the secret opened.
pub struct Spec {
    pub id: uuid::Uuid,
    pub name: String,
    /// Its settings' version: a client of another version is stopped.
    pub version: i64,
    pub reach: Reach,
    /// An HTTP server's secret: its header's value.
    pub secret: Option<Arc<Zeroed>>,
}

impl Spec {
    /// The spec of `row` with its opened `secret`: a header's value, or a program's variables
    /// as a JSON object.
    pub fn of(row: &ServerRow, secret: Option<Zeroed>) -> Result<Spec, String> {
        let reach = match (&row.url, &row.command) {
            (Some(url), _) => Reach::Http {
                url: url.clone(),
                header: row.header.clone(),
            },
            (None, Some(command)) => Reach::Stdio {
                command: command.clone(),
                args: row.args.clone(),
                env: env_of(secret.as_deref())?,
            },
            (None, None) => return Err(format!("{} has no URL and no command", row.name)),
        };
        let secret = match reach {
            Reach::Http { .. } => secret.map(Arc::new),
            Reach::Stdio { .. } => None,
        };
        Ok(Spec {
            id: row.id,
            name: row.name.clone(),
            version: row.version,
            reach,
            secret,
        })
    }

    /// Hides the server's secret values: an HTTP server's header value, or those of a program's
    /// variables that are secret ([`hide::secret_variable`]). Its ordinary variables stay, so
    /// paths, zones and modes in what it says stay right.
    pub fn hider(&self) -> Hider {
        match &self.reach {
            Reach::Http { .. } => {
                let secret = self.secret.as_deref().map(|s| String::from_utf8_lossy(s));
                Hider::of(secret.as_deref())
            }
            Reach::Stdio { env, .. } => {
                let secret = env.iter().filter(|(k, v)| hide::secret_variable(k, v));
                Hider::of(secret.map(|(_, v)| v.as_str()))
            }
        }
    }

    /// Where it is, for a person deciding on a call: the URL without its query, or the command
    /// and each argument quoted, so that `["a b"]` and `["a", "b"]` read apart. What isn't
    /// plainly readable is escaped ([`readable`]). Never the secret.
    pub fn address(&self) -> String {
        match &self.reach {
            Reach::Http { url, .. } => {
                readable::escaped(url.split(['?', '#']).next().unwrap_or(url))
            }
            Reach::Stdio { command, args, .. } => {
                let line = std::iter::once(command).chain(args);
                line.map(|part| readable::text(part))
                    .collect::<Vec<_>>()
                    .join(" ")
            }
        }
    }
}

/// A program's variables from their sealed JSON object.
fn env_of(secret: Option<&[u8]>) -> Result<Vec<(String, String)>, String> {
    let Some(plain) = secret else {
        return Ok(vec![]);
    };
    let map: std::collections::BTreeMap<String, String> = serde_json::from_slice(plain)
        .map_err(|_| "the server's saved variables can't be read: set them again".to_string())?;
    Ok(map.into_iter().collect())
}

/// The server named `name`, ready to reach; `Ok(None)` when there is none.
pub async fn spec(state: &AppState, caller: &Caller, name: &str) -> Result<Option<Spec>, String> {
    let vault = state.vault()?;
    let records = state.store.at(caller);
    let found = records.open_assistant_server(&vault, name).await;
    let found = found.map_err(|e| format!("{e:#}"))?;
    found
        .map(|(row, secret)| Spec::of(&row, secret))
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(url: Option<&str>, command: Option<&str>) -> ServerRow {
        ServerRow {
            id: uuid::Uuid::nil(),
            name: "s".into(),
            transport: "http".into(),
            url: url.map(Into::into),
            header: None,
            command: command.map(Into::into),
            args: vec!["-m".into(), "srv".into()],
            env: vec![],
            has_secret: false,
            version: 1,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        }
    }

    /// A person deciding on a call sees where it goes, never a token in the URL's query.
    #[test]
    fn an_address_shows_where_a_call_goes_without_its_query() {
        let http = Spec::of(&row(Some("https://h.example/mcp?key=s3cret"), None), None);
        assert_eq!(http.unwrap().address(), "https://h.example/mcp");
        let stdio = Spec::of(&row(None, Some("python3")), None).unwrap();
        assert_eq!(stdio.address(), r#""python3" "-m" "srv""#);
        let mut spaced = row(None, Some("npx"));
        spaced.args = vec!["a b".into(), "c\u{202e}d".into()];
        let spaced = Spec::of(&spaced, None).unwrap();
        let rlo = format!("{}u202e", '\\');
        assert_eq!(spaced.address(), format!(r#""npx" "a b" "c{rlo}d""#));
    }

    fn program(env: &[(&str, &str)]) -> Spec {
        let env = env.iter().map(|(k, v)| (k.to_string(), v.to_string()));
        Spec {
            id: uuid::Uuid::nil(),
            name: "s".into(),
            version: 1,
            reach: Reach::Stdio {
                command: "npx".into(),
                args: vec![],
                env: env.collect(),
            },
            secret: None,
        }
    }

    /// A program's ordinary variables stay in what it says: hiding them would change paths,
    /// zones and modes the model acts on. Those named like a secret, or whose value looks
    /// random, are hidden.
    #[test]
    fn only_a_programs_secret_variables_are_hidden() {
        let spec = program(&[
            ("NODE_ENV", "production"),
            ("TZ", "Europe/Berlin"),
            ("ROOT", "/Users/x/Documents"),
            ("API", "https://api.example.com/v1"),
            ("GITHUB_TOKEN", "plainword-token"),
            ("DB", "postgres://app:hunter22@db.example.com/app"),
            ("SEED", "q7Zp2Lx9Rk4mWv8T"),
        ]);
        let said = "production in Europe/Berlin at /Users/x/Documents via \
                    https://api.example.com/v1 with plainword-token, hunter22 and q7Zp2Lx9Rk4mWv8T";
        let hidden = spec.hider().text(said);
        assert_eq!(
            hidden,
            "production in Europe/Berlin at /Users/x/Documents via \
             https://api.example.com/v1 with [hidden], [hidden] and [hidden]"
        );
    }

    #[test]
    fn variables_that_cant_be_read_say_what_to_do() {
        let why = env_of(Some(b"not json")).unwrap_err();
        assert!(why.contains("set them again"), "{why}");
        let env = env_of(Some(br#"{"B": "2", "A": "1"}"#)).unwrap();
        assert_eq!(env, [("A".into(), "1".into()), ("B".into(), "2".into())]);
    }
}
