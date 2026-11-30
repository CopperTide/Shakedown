//! The values of a server's secrets, hidden in all that comes from the server before anyone
//! reads it: errors, results, the list of its tools and a program's error output. A server may
//! echo what it was sent, such as `invalid token "Bearer sk-…"`, and that text would go to the
//! model's provider, into the saved conversation and onto the page.
//!
//! Hiding comes first, and only then is any text cut, so a cut never shows the start of a value.
//! Text that was cut before it could be hidden (a window of a longer output) is hidden as a
//! [`Hider::window`]: the part of a value at a cut edge is hidden too.
//!
//! A value is hidden whole, word by word (`Bearer <token>` is two words), percent-encoded, as
//! JSON text (also with PHP's `\/` and Go's `&`), and in base64 when it is small; a word that is base64 is also hidden decoded, and
//! so are the parts of it around a `:` (a `Basic` header's user and password), and a URL's
//! sign-in. shaked's own tokens are hidden too. A key of a JSON object is never changed: an
//! entry whose key holds a value is left out, and counted.
//!
//! Which of a program's variables are secret is [`secret_variable`]'s rule; an HTTP server's
//! secret always is.
//!
//! What it can't catch: values shorter than [`MIN_HIDDEN`] bytes (hiding them would mangle
//! normal text), a value split across messages, changed in case, hashed, or in another encoding
//! (hex, base64 of a part of it, or of more than it), and a URL's query, which isn't a secret
//! field.

use std::sync::Arc;

use base64::{
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD},
    Engine,
};
use serde_json::Value;

use crate::{auth::tokens::redact_tokens, text::one_line};

/// What a hidden value reads as.
pub const HIDDEN: &str = "[hidden]";
/// Shorter values are left as they are: hiding `1` would hide every digit, and `true` every
/// truth.
pub const MIN_HIDDEN: usize = 8;
/// The longest value also hidden in base64: a longer one is rarely sent encoded whole.
const MAX_ENCODED: usize = 512;

/// The forms of a server's secret values to hide, longest first.
#[derive(Clone, Default)]
pub struct Hider {
    needles: Arc<Vec<String>>,
}

/// Where a window of a longer text was cut before it could be hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cut {
    /// Its start is gone, as with the end of a program's output.
    Start,
    /// Its end is gone, as with the start of a long body.
    End,
}

impl Hider {
    /// Hides each of `values` in all its forms.
    pub fn of<'a>(values: impl IntoIterator<Item = &'a str>) -> Hider {
        let mut needles: Vec<String> = values.into_iter().flat_map(forms).collect();
        needles.retain(|n| n.len() >= MIN_HIDDEN);
        needles.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
        needles.dedup();
        Hider {
            needles: Arc::new(needles),
        }
    }

    /// `text` with every form of a value hidden, and shaked's tokens.
    pub fn text(&self, text: &str) -> String {
        let mut out = text.to_string();
        for needle in self.needles.iter().filter(|n| text.contains(n.as_str())) {
            out = out.replace(needle.as_str(), HIDDEN);
        }
        redact_tokens(&out)
    }

    /// `text` hidden, then on one line and cut to `max` bytes.
    pub fn said(&self, text: &str, max: usize) -> String {
        one_line(&self.text(text), max)
    }

    /// A window of a longer text, cut where `cut` says before it could be hidden: hidden, and
    /// the part of a value at the cut edge too.
    pub fn window(&self, text: &str, cut: Cut) -> String {
        let hidden = self.text(text);
        let edge = self.needles.iter().filter_map(|n| match cut {
            Cut::End => longest_part(n, |p| hidden.ends_with(p), true),
            Cut::Start => longest_part(n, |p| hidden.starts_with(p), false),
        });
        let Some(part) = edge.max() else {
            return hidden;
        };
        match cut {
            Cut::End => format!("{}{HIDDEN}", &hidden[..hidden.len() - part]),
            Cut::Start => format!("{HIDDEN}{}", &hidden[part..]),
        }
    }

    /// True when `text` holds a value in any form.
    pub fn holds(&self, text: &str) -> bool {
        self.needles.iter().any(|n| text.contains(n.as_str()))
    }

    /// `v` with its texts hidden. A key is never changed: an entry whose key holds a value is
    /// left out.
    pub fn value(&self, v: Value) -> Value {
        self.value_counted(v).0
    }

    /// [`Hider::value`], and how many entries were left out.
    pub fn value_counted(&self, v: Value) -> (Value, usize) {
        let mut left_out = 0;
        let hidden = self.hide_in(v, &mut left_out);
        (hidden, left_out)
    }

    fn hide_in(&self, v: Value, left_out: &mut usize) -> Value {
        match v {
            Value::String(s) => Value::String(self.text(&s)),
            Value::Array(all) => {
                Value::Array(all.into_iter().map(|v| self.hide_in(v, left_out)).collect())
            }
            Value::Object(map) => {
                let before = map.len();
                let kept: serde_json::Map<String, Value> = (map.into_iter())
                    .filter(|(k, _)| !self.holds(k) && redact_tokens(k) == *k)
                    .map(|(k, v)| (k, self.hide_in(v, left_out)))
                    .collect();
                *left_out += before - kept.len();
                Value::Object(kept)
            }
            other => other,
        }
    }
}

/// The length in bytes of the longest proper part of `needle` (its start when `prefix`, else
/// its end) that `at_edge` finds at the text's edge.
fn longest_part(needle: &str, at_edge: impl Fn(&str) -> bool, prefix: bool) -> Option<usize> {
    let cuts = (1..needle.len())
        .rev()
        .filter(|i| needle.is_char_boundary(*i));
    let mut parts = cuts.map(|i| match prefix {
        true => &needle[..i],
        false => &needle[i..],
    });
    parts.find(|p| at_edge(p)).map(str::len)
}

/// True for a program's variable that holds a secret: its name says so, it is a URL with a
/// sign-in, or its value looks random ([`looks_random`]). A path, a URL without a sign-in, a
/// zone or a mode isn't.
///
/// A name says so, in any case, when it has `TOKEN`, `KEY`, `SECRET`, `PASSWORD`, `PASSWD`,
/// `PASSPHRASE`, `AUTH`, `COOKIE` or `CREDENTIAL` in it. A name with one of those is secret
/// whatever its value. A name may also say so by a part (between `_`, `-` or `.`): `PASS`,
/// `PWD`, `PIN`, `PRIVATE`, `SESSION` or `DSN`. `DB_PASS` is secret, `COMPASS` and `SPIN_MODE`
/// aren't. Such a part also names ordinary things (`PWD` is the shell's folder), so it isn't
/// enough for a value that is a path, or a host or URL without a sign-in; for `PASS` and `PWD`,
/// only for an absolute path (`/…/…`), since a password can be any word.
pub fn secret_variable(name: &str, value: &str) -> bool {
    const IN: [&str; 9] = [
        "TOKEN",
        "KEY",
        "SECRET",
        "PASSWORD",
        "PASSWD",
        "PASSPHRASE",
        "AUTH",
        "COOKIE",
        "CREDENTIAL",
    ];
    let name = name.to_ascii_uppercase();
    let named = IN.iter().any(|n| name.contains(n)) || secret_by_part(&name, value);
    named || signs_in(value) || random_part(value)
}

/// True when a part of `name` (upper case) says its `value` is secret.
fn secret_by_part(name: &str, value: &str) -> bool {
    const PASSWORDS: [&str; 2] = ["PASS", "PWD"];
    const OTHERS: [&str; 4] = ["PIN", "PRIVATE", "SESSION", "DSN"];
    let parts: Vec<&str> = name.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    let has = |of: &[&str]| parts.iter().any(|p| of.contains(p));
    let url = reqwest::Url::parse(value).is_ok_and(|u| u.host().is_some());
    let place = path(value) || host(value) || url;
    (has(&PASSWORDS) && !absolute_path(value)) || (has(&OTHERS) && !place)
}

/// True for a path, or a list of them (`PATH`'s form).
fn path(value: &str) -> bool {
    value.split([':', ';']).all(|p| p.starts_with('/'))
}

/// True for an absolute path of two parts or more, such as `/Users/x/project`.
fn absolute_path(value: &str) -> bool {
    let Some(rest) = value.strip_prefix('/') else {
        return false;
    };
    let named = |p: &str| !p.is_empty() && !p.contains(char::is_whitespace);
    rest.split('/').count() >= 2 && rest.split('/').all(named)
}

/// True for an address, or a name with a dot that ends in letters, with or without a port:
/// `10.0.0.5`, `db.internal:5432`.
fn host(value: &str) -> bool {
    let name = match value.rsplit_once(':') {
        Some((name, port)) if port.parse::<u16>().is_ok() => name,
        _ => value,
    };
    let label = |l: &str| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let last = name.rsplit('.').next().unwrap_or_default();
    let named = name.contains('.') && name.split('.').all(label);
    name.parse::<std::net::IpAddr>().is_ok() || (named && last.chars().all(char::is_alphabetic))
}

/// True for a URL that carries a user or a password.
fn signs_in(value: &str) -> bool {
    reqwest::Url::parse(value).is_ok_and(|u| !u.username().is_empty() || u.password().is_some())
}

/// True when `value`, or a value in a URL's query, looks random; a path or a list of paths
/// never does.
fn random_part(value: &str) -> bool {
    if let Ok(url) = reqwest::Url::parse(value) {
        return url.query_pairs().any(|(_, v)| looks_random(&v));
    }
    !path(value) && looks_random(value)
}

/// True for a value that looks random: at least 16 characters with no space, and either
/// letters and digits mixed with at least 3 bits of entropy a character (`q7Zp2Lx9Rk4mWv8T`, a
/// UUID, a hex digest), or at least 32 characters of base64's alphabet with at least 3.5 bits
/// (a key without digits). Words, names and versions don't.
pub fn looks_random(value: &str) -> bool {
    let n = value.chars().count();
    if n < 16 || value.contains(char::is_whitespace) {
        return false;
    }
    let digits = value.chars().any(|c| c.is_ascii_digit());
    let letters = value.chars().any(|c| c.is_alphabetic());
    let base64 = value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "+/=_-".contains(c));
    let bits = entropy(value);
    (digits && letters && bits >= 3.0) || (n >= 32 && base64 && bits >= 3.5)
}

/// Shannon entropy of `value`'s characters, in bits a character.
fn entropy(value: &str) -> f64 {
    let mut counts = std::collections::HashMap::new();
    for c in value.chars() {
        *counts.entry(c).or_insert(0usize) += 1;
    }
    let n = value.chars().count() as f64;
    let p = counts.values().map(|c| *c as f64 / n);
    -p.map(|p| p * p.log2()).sum::<f64>()
}

/// The forms of `value` a server may send back: whole and word by word, each as it is,
/// percent-encoded, as JSON text and in base64, what a base64 word holds, and a URL's sign-in.
fn forms(value: &str) -> Vec<String> {
    let words = value.split_whitespace().filter(|w| *w != value);
    let parts: Vec<&str> = std::iter::once(value).chain(words).collect();
    let mut out = vec![];
    for part in parts {
        out.extend(encoded(part));
        out.extend(decoded(part).iter().flat_map(|d| encoded(d)));
        out.extend(sign_in(part).iter().flat_map(|d| encoded(d)));
    }
    out
}

/// A URL's `user:password` and its password, if it has them.
fn sign_in(part: &str) -> Vec<String> {
    let Ok(url) = reqwest::Url::parse(part) else {
        return vec![];
    };
    let Some(password) = url.password() else {
        return vec![];
    };
    vec![
        format!("{}:{password}", url.username()),
        password.to_string(),
    ]
}

/// `part` as it is, percent-encoded (both cases of hex), as JSON text as serde, PHP and Go
/// write it, and in base64 if small.
fn encoded(part: &str) -> Vec<String> {
    let json = serde_json::to_string(part).unwrap_or_default();
    let json = json.trim_matches('"');
    let mut out = vec![
        part.to_string(),
        percent(part, true),
        percent(part, false),
        json.to_string(),
        json_escaped(json, |c| c == '/' || !c.is_ascii()),
        json_escaped(json, |c| "<>&\u{2028}\u{2029}".contains(c)),
    ];
    if part.len() <= MAX_ENCODED {
        let engines = [&STANDARD, &STANDARD_NO_PAD, &URL_SAFE, &URL_SAFE_NO_PAD];
        out.extend(engines.iter().map(|e| e.encode(part)));
    }
    out
}

/// JSON text `json` (serde's) with each character `escapes` names escaped as another writer
/// does: `/` as `\/` (PHP), any other as `\u` and four lowercase hex digits (PHP for what isn't
/// ASCII, Go for `<`, `>`, `&` and the line separators).
fn json_escaped(json: &str, escapes: impl Fn(char) -> bool) -> String {
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        match c {
            '/' if escapes(c) => out.push_str("\\/"),
            _ if escapes(c) => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// What a base64 word holds, if it is text: whole, and the parts around a `:`.
fn decoded(word: &str) -> Vec<String> {
    let bytes = STANDARD.decode(word).or_else(|_| URL_SAFE.decode(word));
    let Some(text) = bytes.ok().and_then(|b| String::from_utf8(b).ok()) else {
        return vec![];
    };
    let parts = text.split(':').filter(|p| *p != text).map(str::to_string);
    std::iter::once(text.clone()).chain(parts).collect()
}

/// `text` percent-encoded: every byte but letters, digits and `-._~`.
fn percent(text: &str, upper: bool) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            _ if upper => out.push_str(&format!("%{b:02X}")),
            _ => out.push_str(&format!("%{b:02x}")),
        }
    }
    out
}

#[cfg(test)]
mod tests;
