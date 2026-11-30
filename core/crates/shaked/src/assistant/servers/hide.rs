//! The values of a server's secrets, hidden in all that comes from the server before anyone
//! reads it: errors, results, the list of its tools and a program's error output. A server may
//! echo what it was sent, such as `invalid token "Bearer sk-…"`, and that text would go to the
//! model's provider, into the saved conversation and onto the page.
//!
//! A value is hidden whole, word by word (`Bearer <token>` is two words), percent-encoded, as
//! JSON text, and in base64 when it is small; a word that is base64 is also hidden decoded, and
//! so are the parts of it around a `:` (a `Basic` header's user and password). shaked's own
//! tokens are hidden too.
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

use crate::auth::tokens::redact_tokens;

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

    /// `v` with its texts hidden, keys included.
    pub fn value(&self, v: Value) -> Value {
        match v {
            Value::String(s) => Value::String(self.text(&s)),
            Value::Array(all) => Value::Array(all.into_iter().map(|v| self.value(v)).collect()),
            Value::Object(map) => {
                let hidden = map.into_iter().map(|(k, v)| (self.text(&k), self.value(v)));
                Value::Object(hidden.collect())
            }
            other => other,
        }
    }
}

/// The forms of `value` a server may send back: whole and word by word, each as it is,
/// percent-encoded, as JSON text and in base64, and what a base64 word holds.
fn forms(value: &str) -> Vec<String> {
    let words = value.split_whitespace().filter(|w| *w != value);
    let parts: Vec<&str> = std::iter::once(value).chain(words).collect();
    let mut out = vec![];
    for part in parts {
        out.extend(encoded(part));
        out.extend(decoded(part).iter().flat_map(|d| encoded(d)));
    }
    out
}

/// `part` as it is, percent-encoded (both cases of hex), as JSON text, and in base64 if small.
fn encoded(part: &str) -> Vec<String> {
    let json = serde_json::to_string(part).unwrap_or_default();
    let mut out = vec![
        part.to_string(),
        percent(part, true),
        percent(part, false),
        json.trim_matches('"').to_string(),
    ];
    if part.len() <= MAX_ENCODED {
        let engines = [&STANDARD, &STANDARD_NO_PAD, &URL_SAFE, &URL_SAFE_NO_PAD];
        out.extend(engines.iter().map(|e| e.encode(part)));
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
mod tests {
    use serde_json::json;

    use super::*;

    const TOKEN: &str = "sk-live-4f9a2b7c";

    fn bearer() -> Hider {
        Hider::of([format!("Bearer {TOKEN}").as_str()])
    }

    #[test]
    fn a_value_is_hidden_whole_and_word_by_word() {
        let said = bearer().text(&format!("invalid token \"Bearer {TOKEN}\"; got {TOKEN}"));
        assert_eq!(said, "invalid token \"[hidden]\"; got [hidden]");
    }

    #[test]
    fn easy_encodings_are_hidden_too() {
        let h = Hider::of(["p@ss word+1/x?"]);
        let encoded = [
            "p%40ss%20word%2B1%2Fx%3F",
            "p%40ss%20word%2b1%2fx%3f",
            &STANDARD.encode("p@ss word+1/x?"),
            &URL_SAFE_NO_PAD.encode("p@ss word+1/x?"),
        ];
        for e in encoded {
            assert_eq!(h.text(&format!("got {e}.")), "got [hidden].", "{e}");
        }
        let quoted = Hider::of(["say \"hello\" now"]);
        assert_eq!(
            quoted.text(r#"{"v":"say \"hello\" now"}"#),
            r#"{"v":"[hidden]"}"#
        );
    }

    /// A server that echoes the user and password of a `Basic` header gives neither away.
    #[test]
    fn what_a_basic_header_holds_is_hidden() {
        let basic = format!("Basic {}", STANDARD.encode("alice:hunter2-pw"));
        let h = Hider::of([basic.as_str()]);
        assert_eq!(
            h.text("wrong password hunter2-pw"),
            "wrong password [hidden]"
        );
        assert_eq!(h.text("user alice:hunter2-pw"), "user [hidden]");
    }

    /// Short values and parts would mangle normal text: they stay.
    #[test]
    fn short_values_leave_text_as_it_is() {
        let h = Hider::of(["1", "true", "Bear x7"]);
        let text = "1 is true for Bear x7, and x7 too";
        assert_eq!(h.text(text), text);
    }

    #[test]
    fn values_are_hidden_in_keys_and_nested_texts_and_tokens_with_them() {
        let h = bearer();
        let own = format!("sd_{}", "ab12".repeat(16));
        let v = json!({TOKEN: [{"text": format!("t={TOKEN}")}], "n": 3, "own": own});
        let hidden = h.value(v).to_string();
        assert!(
            !hidden.contains(TOKEN) && hidden.contains("t=[hidden]"),
            "{hidden}"
        );
        assert!(!hidden.contains(&own), "shaked's own token: {hidden}");
        assert!(hidden.contains("\"n\":3"));
    }
}
