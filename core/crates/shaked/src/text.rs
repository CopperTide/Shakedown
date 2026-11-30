//! Small text helpers: cutting long text and JSON to a bound, from the front or the back, always
//! on a char boundary.

use serde_json::Value;

/// `s` cut to at most `max` bytes (on a char boundary), with `…` and the bytes left out when cut.
pub fn cut(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut i = max;
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    format!("{}… [{} more bytes]", &s[..i], s.len() - i)
}

/// `v` as compact JSON, cut to `max` bytes; a string is shown as itself, not quoted.
pub fn cut_json(v: &Value, max: usize) -> String {
    match v {
        Value::String(s) => cut(s, max),
        other => cut(&other.to_string(), max),
    }
}

/// `s` with runs of whitespace (newlines included) made one space, then cut to `max` bytes.
pub fn one_line(s: &str, max: usize) -> String {
    let joined = s.split_whitespace().collect::<Vec<_>>().join(" ");
    cut(&joined, max)
}

/// The first `max` characters of `s`, with `… (cut)` when there were more.
pub fn cut_chars(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}… (cut)", &s[..i]),
        None => s.to_string(),
    }
}

/// The last `max` bytes of `s` at most, starting on a char boundary.
pub fn last_bytes(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut i = s.len() - max;
    while !s.is_char_boundary(i) {
        i += 1;
    }
    &s[i..]
}

/// About `max` bytes of `s` around the first place `query` is found (any case), on one line;
/// `None` when it isn't there.
pub fn around(s: &str, query: &str, max: usize) -> Option<String> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return None;
    }
    if !s.to_lowercase().contains(&query) {
        return None;
    }
    // Lower case can change a character's length, so the place is found on the characters.
    let lower: Vec<(usize, char)> = (s.char_indices())
        .flat_map(|(i, c)| c.to_lowercase().map(move |l| (i, l)))
        .collect();
    let wanted: Vec<char> = query.chars().collect();
    let found =
        (lower.windows(wanted.len())).find(|w| w.iter().map(|x| x.1).eq(wanted.iter().copied()));
    let at = found?.first()?.0;
    let start = (0..=at.saturating_sub(max / 2))
        .rev()
        .find(|i| s.is_char_boundary(*i))?;
    let before = if start > 0 { "…" } else { "" };
    Some(format!("{before}{}", one_line(&s[start..], max)))
}

/// The last `n` characters of `s`.
pub fn last_chars(s: &str, n: usize) -> &str {
    let count = s.chars().count();
    match count.checked_sub(n) {
        Some(skip) if skip > 0 => &s[s.char_indices().nth(skip).map_or(0, |(i, _)| i)..],
        _ => s,
    }
}

/// `text` percent-encoded: every byte as `%XX` (in upper or lower case hex) but letters,
/// digits, `-._~` and the bytes of `keep`.
pub fn percent_encoded(text: &str, keep: &[u8], upper: bool) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-._~".contains(&b) || keep.contains(&b);
    let mut out = String::with_capacity(text.len() * 3);
    for b in text.bytes() {
        match (plain(b), upper) {
            (true, _) => out.push(b as char),
            (false, true) => out.push_str(&format!("%{b:02X}")),
            (false, false) => out.push_str(&format!("%{b:02x}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn percent_encodes_all_but_unreserved_bytes_and_those_kept() {
        assert_eq!(percent_encoded("a b/ü~", b"", true), "a%20b%2F%C3%BC~");
        assert_eq!(percent_encoded("a b/ü~", b"", false), "a%20b%2f%c3%bc~");
        assert_eq!(percent_encoded("docs/a b.md", b"/", true), "docs/a%20b.md");
    }

    #[test]
    fn cuts_on_char_boundaries_and_says_how_much_was_left_out() {
        assert_eq!(cut("short", 10), "short");
        assert_eq!(cut("abcdef", 3), "abc… [3 more bytes]");
        // "é" is two bytes: a cut inside it moves back.
        assert_eq!(cut("aé", 2), "a… [2 more bytes]");
        assert_eq!(cut_json(&json!("text"), 10), "text");
        assert_eq!(cut_json(&json!({"k": 1}), 100), "{\"k\":1}");
        assert_eq!(one_line("a\n\n  b\tc", 100), "a b c");
    }

    #[test]
    fn cut_chars_counts_characters_and_says_it_cut() {
        assert_eq!(cut_chars("héllo", 2), "hé… (cut)");
        assert_eq!(cut_chars("hé", 2), "hé");
    }

    #[test]
    fn last_bytes_starts_on_a_char_boundary() {
        assert_eq!(last_bytes("abc", 5), "abc");
        assert_eq!(last_bytes("abcdef", 2), "ef");
        // "é" is two bytes: a cut inside it moves on.
        assert_eq!(last_bytes("aé", 1), "");
        assert_eq!(last_bytes("aéb", 3), "éb");
    }

    #[test]
    fn last_chars_cuts_on_a_char_boundary() {
        assert_eq!(last_chars("héllo", 3), "llo");
        assert_eq!(last_chars("hi", 5), "hi");
        assert_eq!(last_chars("ééé", 2), "éé");
    }
}
