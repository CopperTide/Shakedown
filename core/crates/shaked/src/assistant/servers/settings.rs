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
/// The longest name of a header, as the database keeps it.
const MAX_HEADER: usize = 100;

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
    /// Left out: keep them all. Given: a value for each name, or `null` to keep the saved one;
    /// a name left out is removed, and an empty map removes them all.
    #[serde(default)]
    pub env: Option<Env>,
    /// For a change: the version it is based on.
    #[serde(default)]
    pub version: Option<i64>,
}

/// A program's variables as a person sends them: a value, or `None` to keep the saved one.
pub type Env = BTreeMap<String, Option<String>>;

/// Settings that passed their checks, ready to keep.
pub struct Checked<'a> {
    settings: &'a Settings,
    header: Option<&'a str>,
    /// A program's variables as the JSON object that is sealed, and their names; `None` when
    /// some are to be kept, which only the store can do.
    env: Option<(Option<Vec<u8>>, Vec<String>)>,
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
        if header.len() > MAX_HEADER {
            return Err(format!(
                "a header's name has at most {MAX_HEADER} characters"
            ));
        }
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
        // A relative path would be found in whatever folder the program starts in.
        if command.contains('/') && !command.starts_with('/') {
            return Err(format!(
                "{command:?} is a relative path. A command is the name of a program found in \
                 PATH, such as `npx`, or an absolute path such as /usr/local/bin/server"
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

impl Settings {
    /// What may not work as the person means it, though it is kept: each argument that looks
    /// like a path relative to a folder. The program starts in an empty folder of its own, so
    /// such a path finds nothing there. It may be no path at all, so it is only said.
    pub fn warnings(&self) -> Vec<String> {
        let relative = self.args.iter().filter(|a| relative_path(a));
        relative
            .map(|arg| {
                format!(
                    "The argument {arg:?} looks like a path relative to a folder. The program \
                     starts in an empty folder of its own, where it finds nothing: use an \
                     absolute path, such as /path/to/project/{}",
                    arg.trim_start_matches(['.', '/', '~'])
                )
            })
            .collect()
    }
}

/// True for an argument, or the value of `--flag=value`, or a part of either between `:`
/// (`-v ./data:/data`), that starts with `./`, `../` or `~/`, or that names a file by its
/// extension (`server.py`, `build/index.js`) without being absolute. A package (`@x/y`), a
/// module (`-m mod`), an image (`mcp/fetch`, `ghcr.io/x/y:1`) or a URL doesn't.
fn relative_path(arg: &str) -> bool {
    const FILES: [&str; 13] = [
        ".py", ".js", ".mjs", ".cjs", ".ts", ".rb", ".php", ".jar", ".sh", ".json", ".yaml",
        ".yml", ".toml",
    ];
    let value = match arg.starts_with('-') {
        true => arg.split_once('=').map_or("", |(_, v)| v),
        false => arg,
    };
    if value.contains("://") {
        return false;
    }
    value.split(':').any(|part| {
        let dotted = ["./", "../", "~/"].iter().any(|p| part.starts_with(p));
        let named = part != "." && part != ".." && part != "~";
        let file = FILES.iter().any(|e| part.ends_with(e));
        let absolute = part.starts_with('/') || part.starts_with('@');
        dotted || !named || (file && !absolute)
    })
}

/// The variables as the sealed JSON object (`None` when some are to be kept), and their names.
fn variables(env: &Env) -> Result<(Option<Vec<u8>>, Vec<String>), String> {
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
    if env.values().flatten().any(|v| bad_value(v)) {
        return Err(format!("a variable's value is at most {MAX_VALUE} bytes"));
    }
    let given: Option<BTreeMap<&String, &String>> =
        env.iter().map(|(k, v)| Some((k, v.as_ref()?))).collect();
    let sealed = given.map(|all| serde_json::to_vec(&all).expect("a map of strings is JSON"));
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
            (Some((Some(plain), env)), _) => SecretChange::Set { plain, env },
            (Some((None, _)), _) => SecretChange::Merge(s.env.as_ref().expect("checked")),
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

    /// A relative command would be found in whatever folder the program starts in.
    #[test]
    fn a_command_is_a_name_found_in_path_or_an_absolute_path() {
        let program =
            |command: &str| json!({"name": "fs", "transport": "stdio", "command": command});
        for relative in ["bin/server", "./srv", "../x", "srv/"] {
            let why = why(program(relative));
            assert!(
                why.contains("found in PATH") && why.contains("absolute path"),
                "{why}"
            );
        }
        for fine in ["npx", "/usr/local/bin/server", "uvx"] {
            let s = settings(program(fine));
            assert!(s.checked(&Policy::LOCAL).is_ok(), "{fine}");
        }
    }

    fn program(command: &str, args: &[&str]) -> Settings {
        settings(json!({"name": "fs", "transport": "stdio", "command": command, "args": args}))
    }

    /// Real command lines (as far as their arguments go): packages, modules, images, URLs and
    /// absolute paths are kept without a warning.
    #[test]
    fn real_command_lines_get_no_warning() {
        let fine: [(&str, &[&str]); 9] = [
            ("npx", &["-y", "@x/y"]),
            ("uvx", &["z"]),
            ("docker", &["run", "-i", "--rm", "img"]),
            ("docker", &["run", "-i", "mcp/fetch"]),
            ("docker", &["run", "ghcr.io/github/github-mcp-server:1.2"]),
            ("python3", &["-m", "mod", "--local-timezone=Europe/Berlin"]),
            (
                "npx",
                &["-y", "@scope/server-filesystem", "/Users/x/Documents"],
            ),
            ("python3", &["/opt/srv/server.py"]),
            (
                "uvx",
                &["mcp-server-fetch", "--agent=https://x.example/bot.js"],
            ),
        ];
        for (command, args) in fine {
            let s = program(command, args);
            assert!(s.checked(&Policy::LOCAL).is_ok(), "{command} {args:?}");
            assert!(
                s.warnings().is_empty(),
                "{command} {args:?}: {:?}",
                s.warnings()
            );
        }
    }

    /// An argument that names a file by a relative path is warned about, never refused: it may
    /// be no path at all.
    #[test]
    fn a_relative_path_in_the_arguments_is_warned_about_not_refused() {
        let warned: [(&[&str], &str); 5] = [
            (&["server.py"], "server.py"),
            (&["build/index.js"], "build/index.js"),
            (&["run", "-v", "./data:/data", "img"], "./data:/data"),
            (&["--config=./c.json"], "--config=./c.json"),
            (&["~/srv/main.ts"], "~/srv/main.ts"),
        ];
        for (args, arg) in warned {
            let s = program("python3", args);
            assert!(s.checked(&Policy::LOCAL).is_ok(), "never refused: {args:?}");
            let w = s.warnings();
            assert_eq!(w.len(), 1, "{args:?}: {w:?}");
            assert!(
                w[0].contains(arg) && w[0].contains("absolute path"),
                "{w:?}"
            );
        }
        // The example is no one system's home folder.
        let w = program("python3", &["./server.py"]).warnings();
        assert!(
            w[0].ends_with("such as /path/to/project/server.py"),
            "{w:?}"
        );
    }

    /// The database keeps a header's name to 100 characters: a longer one is the person's to
    /// change, not a failure of shaked's.
    #[test]
    fn a_header_name_has_at_most_100_characters() {
        let named = |header: String| json!({"name": "gh", "transport": "http", "url": "https://h.example/mcp", "header": header});
        let why = why(named("X".repeat(MAX_HEADER + 1)));
        assert!(why.contains("100"), "{why}");
        assert!(settings(named("X".repeat(MAX_HEADER)))
            .checked(&Policy::LOCAL)
            .is_ok());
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

    /// `null` keeps a saved value: only the store, which holds it, can merge.
    #[test]
    fn a_variable_sent_as_null_keeps_its_saved_value() {
        let keep = json!({"name": "fs", "transport": "stdio", "command": "npx",
            "env": {"TOKEN": null, "B": "2"}});
        let s = settings(keep);
        let checked = s.checked(&Policy::LOCAL).unwrap();
        let SecretChange::Merge(env) = checked.put().secret else {
            panic!("a merge");
        };
        assert_eq!(env["TOKEN"], None);
    }
}
