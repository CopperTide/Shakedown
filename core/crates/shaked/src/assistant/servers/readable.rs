//! What a call sends, as the person reads it on its card. Text from a run could make the model
//! send something that reads as something else: a right-to-left override, a zero-width space,
//! `paypal` written with a Cyrillic a. So every string is written as JSON, and each character that isn't
//! plainly readable is escaped as `\uXXXX`. The text parses back to exactly what is sent, so two
//! different inputs never read the same, and letters of any language stay readable.
//!
//! A character is shown as it is when it is printable ASCII, or a letter or digit of a word in
//! one script. It is escaped when it is:
//! - invisible, a control, a format or bidirectional control, a space other than ` `, a
//!   variation selector, a tag, private or a non-character ([`ESCAPED`]);
//! - a combining mark of the Latin, Greek or Cyrillic kind, which changes the letter before it;
//! - a compatibility form that looks like a plain letter or digit: fullwidth, mathematical,
//!   circled, superscript, small capitals, modifier letters, letterlike symbols;
//! - a letter of another script in a word with Latin letters or digits (that Cyrillic a);
//! - a letter in a word made only of Cyrillic, Greek or Armenian letters that look Latin
//!   ([`LOOKALIKE`], the common ones: a table, not every lookalike there is);
//! - a right-to-left letter in a string that has anything but right-to-left letters and
//!   spaces, since the order it is drawn in would then depend on its neighbours;
//! - any other symbol, emoji or punctuation outside ASCII.
//!
//! A mark that isn't a letter (a virama, a vowel sign, Arabic and Hebrew points) is shown after
//! a letter of its own block that is shown.

use serde_json::Value;

/// Ranges of characters that are always escaped.
const ESCAPED: &[(u32, u32)] = &[
    (0x0000, 0x001F),    // controls
    (0x007F, 0x00A0),    // delete, controls, no-break space
    (0x00AA, 0x00AA),    // feminine ordinal, a small a
    (0x00AD, 0x00AD),    // soft hyphen
    (0x00B2, 0x00B3),    // superscript two and three
    (0x00B5, 0x00B5),    // micro sign, a Greek mu
    (0x00B9, 0x00BA),    // superscript one, masculine ordinal
    (0x00BC, 0x00BE),    // vulgar fractions
    (0x01C0, 0x01C3),    // click letters that look like | and !
    (0x02B0, 0x036F),    // modifier letters, combining diacritics
    (0x0600, 0x0605),    // Arabic number signs (format)
    (0x061C, 0x061C),    // Arabic letter mark (bidi)
    (0x06DD, 0x06DD),    // Arabic end of ayah (format)
    (0x070F, 0x070F),    // Syriac abbreviation mark (format)
    (0x08E2, 0x08E2),    // Arabic disputed end of ayah (format)
    (0x115F, 0x1160),    // Hangul fillers (invisible)
    (0x1680, 0x1680),    // Ogham space
    (0x17B4, 0x17B5),    // Khmer invisible vowels
    (0x180B, 0x180F),    // Mongolian variation selectors and vowel separator
    (0x1AB0, 0x1AFF),    // combining diacritics, extended
    (0x1D00, 0x1DFF),    // phonetic small capitals, combining supplement
    (0x2000, 0x200F),    // spaces, zero-width characters, LRM, RLM
    (0x2028, 0x202F),    // line and paragraph separators, bidi embeddings, narrow space
    (0x205F, 0x206F),    // math space, word joiner, invisible operators, bidi isolates
    (0x2070, 0x209F),    // superscripts and subscripts
    (0x20D0, 0x20FF),    // combining marks for symbols
    (0x2100, 0x218F),    // letterlike symbols, number forms
    (0x2460, 0x24FF),    // enclosed alphanumerics
    (0x2800, 0x2800),    // blank braille pattern
    (0x3000, 0x3000),    // ideographic space
    (0x3164, 0x3164),    // Hangul filler
    (0xE000, 0xF8FF),    // private use
    (0xFE00, 0xFE0F),    // variation selectors
    (0xFE20, 0xFE2F),    // combining half marks
    (0xFE50, 0xFE6F),    // small form variants
    (0xFEFF, 0xFEFF),    // zero-width no-break space
    (0xFF00, 0xFFEF),    // fullwidth and halfwidth forms
    (0xFFF0, 0xFFFF),    // specials, annotations, replacement
    (0x1BCA0, 0x1BCA3),  // shorthand format controls
    (0x1D173, 0x1D17A),  // musical format controls
    (0x1D400, 0x1D7FF),  // mathematical alphanumerics
    (0x1F100, 0x1F1FF),  // enclosed alphanumerics, supplement
    (0xE0000, 0xE0FFF),  // tags, variation selectors supplement
    (0xF0000, 0x10FFFF), // private use
];

/// Letters of Cyrillic, Greek and Armenian that look like Latin ones.
const LOOKALIKE: &str = "АВЕЅІЈКМНОРСТХУЁЇԚԜаеѕіјорсухһԁԛԝӏёїΑΒΕΖΗΙΚΜΝΟΡΤΥΧϹϲϳοαινυօսհոզ";

/// Right-to-left scripts: Hebrew, Arabic and their neighbours, and their presentation forms.
const RTL: &[(u32, u32)] = &[
    (0x0590, 0x08FF),
    (0xFB1D, 0xFDFF),
    (0xFE70, 0xFEFC),
    (0x10800, 0x10FFF),
    (0x1E800, 0x1EFFF),
];

/// `s` as a JSON string, quoted, with what isn't plainly readable escaped.
pub fn text(s: &str) -> String {
    format!("\"{}\"", escaped(s))
}

/// `v` as compact JSON, its strings (keys too) as [`text`] writes them.
pub fn json(v: &Value) -> String {
    match v {
        Value::String(s) => text(s),
        Value::Array(all) => format!("[{}]", joined(all.iter().map(json))),
        Value::Object(map) => {
            let pairs = map.iter().map(|(k, v)| format!("{}:{}", text(k), json(v)));
            format!("{{{}}}", joined(pairs))
        }
        other => other.to_string(),
    }
}

fn joined(parts: impl Iterator<Item = String>) -> String {
    parts.collect::<Vec<_>>().join(",")
}

/// `s` as the inside of a JSON string, with what isn't plainly readable escaped.
pub fn escaped(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    for (c, keep) in chars.iter().zip(kept(&chars)) {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            ' '..='~' => out.push(*c),
            _ if keep => out.push(*c),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            _ => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
        }
    }
    out
}

/// For each character of `chars`, whether it is shown as it is (ASCII aside).
fn kept(chars: &[char]) -> Vec<bool> {
    let rtl_alone = chars
        .iter()
        .all(|&c| c == ' ' || (rtl(c) && !c.is_numeric()));
    let mut keep = vec![false; chars.len()];
    let mut start = 0;
    while start < chars.len() {
        let end = start + chars[start..].iter().take_while(|c| in_word(**c)).count();
        if end == start {
            start += 1;
            continue;
        }
        let word = &chars[start..end];
        let mixed = word.iter().any(|c| latin(*c)) && word.iter().any(|c| !latin(*c));
        let alike = word.iter().all(|c| LOOKALIKE.contains(*c));
        for at in start..end {
            let (c, before) = (chars[at], at.checked_sub(1).filter(|b| *b >= start));
            let mark_of = |b: usize| keep[b] && block(chars[b]) == block(c);
            let letter = c.is_alphanumeric() || before.is_some_and(mark_of);
            let plain = latin(c) || (!mixed && !alike && (!rtl(c) || rtl_alone));
            keep[at] = letter && plain;
        }
        start = end;
    }
    keep
}

/// True for a character of a word: a letter or digit that isn't always escaped, or a mark of a
/// script whose marks aren't letters.
fn in_word(c: char) -> bool {
    !always_escaped(c) && (c.is_alphanumeric() || (0x0590..=0x0FFF).contains(&(c as u32)))
}

/// A Latin letter or digit: ASCII, or of Latin-1 and Latin Extended, whose marks are visible.
fn latin(c: char) -> bool {
    c.is_ascii_alphanumeric() || ((0x00C0..=0x024F).contains(&(c as u32)) && c.is_alphabetic())
}

fn always_escaped(c: char) -> bool {
    in_ranges(ESCAPED, c) || c == '\u{0131}' || c == '\u{0237}' // dotless i and j
}

fn rtl(c: char) -> bool {
    in_ranges(RTL, c)
}

/// The block of 128 characters `c` is in: a mark is shown after a letter of its own.
fn block(c: char) -> u32 {
    c as u32 / 0x80
}

fn in_ranges(ranges: &[(u32, u32)], c: char) -> bool {
    let c = c as u32;
    ranges.iter().any(|(from, to)| (*from..=*to).contains(&c))
}

#[cfg(test)]
mod tests;
