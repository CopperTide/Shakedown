//! A server's settings as a person sends them from Settings › Assistant, checked before they
//! are kept. The secret is an HTTP server's header value, or a program's variables; leaving it
//! out keeps the one there is, unless the URL or the command line changes.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::{
    layer::Policy,
    providers::reach,
    store::{PutServer, SecretChange},
};

/// The header a secret goes in when none is named.
pub const DEFAULT_HEADER: &str = "Authorization";
/// The longest secret or variable value, in bytes.
pub const MAX_VALUE: usize = 4_096;
/// The most arguments and the most variables a program may have.
pub const MAX_ARGS: usize = 50;
/// The longest command and URL.
const MAX_COMMAND: usize = 1_024;
const MAX_URL: usize = 2_048;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Transport {
    Http,
    Stdio,
}

/// What a person sends to add or change a server.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub name: String,
    pub transport: Transport,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub header: Option<String>,
    /// Left out: keep it; empty: remove it.
    #[serde(default)]
    pub secret: Option<String>,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    /// Left out: keep them; empty: remove them.
    #[serde(default)]
    pub env: Option<BTreeMap<String, String>>,
    /// For a change: the version it is based on.
    #[serde(default)]
    pub version: Option<i64>,
}

/// Settings that passed their checks, ready to keep.
pub struct Checked<'a> {
    settings: &'a Settings,
    header: Option<&'a str>,
    /// A program's variables as the JSON object that is sealed.
    env: Option<(Vec<u8>, Vec<String>)>,
}

impl Settings {
    /// The settings once they pass; `Err` says what to change.
    pub fn checked(&self, policy: &Policy) -> Result<Checked<'_>, String> {
        if !valid_name(&self.name) {
            return Err(format!(
                "a server's name is 1 to 40 lowercase letters, digits and dashes, starting with a \
                 letter or digit; {:?} isn't",
                self.name
            ));
        }
        match self.transport {
            Transport::Http => self.http(policy),
            Transport::Stdio => self.stdio(),
        }
    }

    fn http(&self, policy: &Policy) -> Result<Checked<'_>, String> {
        if self.command.is_some() || !self.args.is_empty() || self.env.is_some() {
            return Err("an HTTP server has a URL, not a command, arguments or variables".into());
        }
        let url = self.url.as_deref().unwrap_or_default().trim();
        if url.is_empty() || url.len() > MAX_URL {
            return Err(format!(
                "an HTTP server needs its URL, at most {MAX_URL} characters"
            ));
        }
        let parsed = reqwest::Url::parse(url).map_err(|e| format!("{url:?} isn't a URL: {e}"))?;
        reach::reachable_as(&parsed, policy, "a tool server")?;
        Ok(Checked {
            settings: self,
            header: Some(self.secret_header()?),
            env: None,
        })
    }

    /// The header the secret goes in, once it and the secret fit in a request.
    fn secret_header(&self) -> Result<&str, String> {
        let named = self.header.as_deref().map(str::trim);
        let header = named.filter(|h| !h.is_empty()).unwrap_or(DEFAULT_HEADER);
        if reqwest::header::HeaderName::try_from(header).is_err() {
            return Err(format!("{header:?} can't be the name of a header"));
        }
        let secret = self.secret.as_deref().unwrap_or_default();
        if secret.len() > MAX_VALUE || reqwest::header::HeaderValue::try_from(secret).is_err() {
            return Err(format!(
                "the secret must fit in a header: one line, at most {MAX_VALUE} bytes"
            ));
        }
        Ok(header)
    }

    fn stdio(&self) -> Result<Checked<'_>, String> {
        if self.url.is_some() || self.header.is_some() || self.secret.is_some() {
            return Err(
                "a program has a command, not a URL, a header or a secret; put \
                        what it needs in its variables"
                    .into(),
            );
        }
        let command = self.command.as_deref().unwrap_or_default();
        if command.trim().is_empty() || command.len() > MAX_COMMAND || command.contains('\0') {
            return Err(format!(
                "a program needs its command, such as `npx`, at most {MAX_COMMAND} characters"
            ));
        }
        if self.args.len() > MAX_ARGS || self.args.iter().any(|a| bad_value(a)) {
            return Err(format!(
                "a program may have {MAX_ARGS} arguments, each at most {MAX_VALUE} bytes"
            ));
        }
        let env = self.env.as_ref().map(variables).transpose()?;
        Ok(Checked {
            settings: self,
            header: None,
            env,
        })
    }
}

/// The variables as the sealed JSON object, and their names.
fn variables(env: &BTreeMap<String, String>) -> Result<(Vec<u8>, Vec<String>), String> {
    let named = |n: &String| {
        let mut chars = n.chars();
        let first = chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
        first && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    if env.len() > MAX_ARGS {
        return Err(format!("a program may have {MAX_ARGS} variables"));
    }
    if let Some(name) = env.keys().find(|n| !named(n)) {
        return Err(format!(
            "{name:?} can't be a variable's name: letters, digits and '_'"
        ));
    }
    if env.values().any(|v| bad_value(v)) {
        return Err(format!("a variable's value is at most {MAX_VALUE} bytes"));
    }
    let sealed = serde_json::to_vec(env).expect("a map of strings is JSON");
    Ok((sealed, env.keys().cloned().collect()))
}

fn bad_value(v: &str) -> bool {
    v.len() > MAX_VALUE || v.contains('\0')
}

/// True for a server's name: what the migration's check allows.
fn valid_name(name: &str) -> bool {
    let fits = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    let first = name.chars().next().is_some_and(|c| c != '-');
    (1..=40).contains(&name.len()) && first && name.chars().all(fits)
}

impl Checked<'_> {
    /// What the store keeps.
    pub fn put(&self) -> PutServer<'_> {
        let s = self.settings;
        // A program's settings never hold `secret`, and an HTTP server's never `env`.
        let secret = match (&self.env, s.secret.as_deref()) {
            (Some((_, names)), _) if names.is_empty() => SecretChange::Clear,
            (Some((plain, env)), _) => SecretChange::Set { plain, env },
            (None, Some("")) => SecretChange::Clear,
            (None, Some(secret)) => SecretChange::Set {
                plain: secret.as_bytes(),
                env: &[],
            },
            (None, None) => SecretChange::Keep,
        };
        let (transport, url, command) = match s.transport {
            Transport::Http => ("http", s.url.as_deref().map(str::trim), None),
            Transport::Stdio => ("stdio", None, s.command.as_deref()),
        };
        PutServer {
            name: &s.name,
            transport,
            url,
            header: self.header,
            command,
            args: &s.args,
            secret,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn settings(v: serde_json::Value) -> Settings {
        serde_json::from_value(v).unwrap()
    }

    fn why(v: serde_json::Value) -> String {
        settings(v).checked(&Policy::LOCAL).err().unwrap()
    }

    #[test]
    fn what_doesnt_fit_a_server_is_refused_with_what_to_change() {
        let http = |more: serde_json::Value| {
            let mut v = json!({"name": "gh", "transport": "http", "url": "http://127.0.0.1:1/mcp"});
            v.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            v
        };
        assert!(why(http(json!({"name": "GitHub"}))).contains("lowercase"));
        assert!(why(http(json!({"url": "ftp://x"}))).contains("http or https"));
        assert!(why(http(json!({"url": "http://u:p@h/"}))).contains("not in its URL"));
        assert!(why(http(json!({"command": "x"}))).contains("not a command"));
        assert!(why(http(json!({"secret": "a\nb"}))).contains("one line"));
        assert!(why(http(json!({"header": "bad header"}))).contains("name of a header"));
        let stdio = json!({"name": "fs", "transport": "stdio", "command": "npx", "secret": "x"});
        assert!(why(stdio).contains("variables"));
        let env =
            json!({"name": "fs", "transport": "stdio", "command": "npx", "env": {"A B": "1"}});
        assert!(why(env).contains("variable's name"));
        let none = json!({"name": "fs", "transport": "stdio", "command": " "});
        assert!(why(none).contains("needs its command"));
    }

    /// Left out, a secret is kept; empty, it goes; given, it is set, with a header to go in.
    #[test]
    fn a_secret_is_kept_removed_or_set() {
        let base = json!({"name": "gh", "transport": "http", "url": "https://h.example/mcp"});
        let s = settings(base.clone());
        let checked = s.checked(&Policy::LOCAL).unwrap();
        let put = checked.put();
        assert!(matches!(put.secret, SecretChange::Keep));
        assert_eq!(put.header, Some(DEFAULT_HEADER));
        let mut with = base.clone();
        with["secret"] = json!("");
        let s = settings(with.clone());
        assert!(matches!(
            s.checked(&Policy::LOCAL).unwrap().put().secret,
            SecretChange::Clear
        ));
        with["secret"] = json!("Bearer t");
        let s = settings(with);
        let checked = s.checked(&Policy::LOCAL).unwrap();
        let SecretChange::Set { plain, env } = checked.put().secret else {
            panic!("a secret is set");
        };
        assert_eq!((plain, env.len()), (&b"Bearer t"[..], 0));
        let program = json!({"name": "fs", "transport": "stdio", "command": "npx",
            "env": {"TOKEN": "t", "B": "2"}});
        let s = settings(program);
        let checked = s.checked(&Policy::LOCAL).unwrap();
        let SecretChange::Set { plain, env } = checked.put().secret else {
            panic!("variables are set");
        };
        assert_eq!(env, ["B", "TOKEN"]);
        assert_eq!(plain, br#"{"B":"2","TOKEN":"t"}"#);
    }
}
