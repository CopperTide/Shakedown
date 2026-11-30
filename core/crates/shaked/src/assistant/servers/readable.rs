//! What a call sends, as the person reads it on its card. Text from a run could make the model
//! send something that reads as something else: a right-to-left override, a zero-width space,
//! `paypal` written with a Cyrillic a. So every string is written as JSON, and what isn't
//! plainly readable is escaped as `\uXXXX`. The text parses back to exactly what is sent, so two
//! different inputs never read the same.
//!
//! Two kinds of text are told apart. An identifier, an address, a path or a command (a key, the
//! server's address and command, and each word of a value that has `/ \ @ : = ? & # % $ < > |
//! { } [ ] ` ^ * _`, or a `.` before a letter) is [`text`]: strict. Every other word of a value
//! is free text, which people of any language write: it stays as written.
//!
//! Strict: a character is shown as it is when it is printable ASCII, or a letter or digit of a
//! word in one script (ASCII digits count for none). It is escaped when it is:
//! - invisible, a control, a format or bidirectional control, a space other than ` `, a
//!   variation selector, a tag, private or a non-character ([`ESCAPED`]);
//! - a combining mark of the Latin, Greek or Cyrillic kind, which changes the letter before it;
//! - a compatibility form that looks like a plain letter or digit: fullwidth, mathematical,
//!   circled, superscript, small capitals, modifier letters, letterlike symbols;
//! - a letter of another script in a word with Latin letters (that Cyrillic a);
//! - a letter in a word made only of Cyrillic, Greek or Armenian letters that look Latin
//!   ([`LOOKALIKE`], the common ones: a table, not every lookalike there is);
//! - a letter of a script whose letters mostly look Latin or like other common letters
//!   ([`LOOKALIKE_SCRIPTS`]: Lisu, Cherokee, Coptic, Canadian syllabics, Tifinagh, Runic, Old
//!   Italic, Gothic, Deseret, Osage and others);
//! - a right-to-left letter in a string that has anything but right-to-left letters and
//!   spaces, since the order it is drawn in would then depend on its neighbours;
//! - any other symbol, emoji or punctuation outside ASCII.
//!
//! Free text keeps its letters, punctuation, digits, currency signs and emoji. Only these are
//! escaped: what [`ESCAPED`] lists (except fullwidth punctuation, flags, and an emoji's joiner
//! and variation selector), a letter of [`LOOKALIKE_SCRIPTS`], and a Cyrillic, Greek or
//! Armenian letter in a word with Latin letters. Right-to-left letters stay too, though they may
//! change the order of what is around them, and so does a word made only of letters that look
//! Latin (Greek `ΑΜΑΖΟΝ`), since ordinary Greek and Russian words must stay readable. Then the
//! card also shows the arguments beneath with every string strict and every right-to-left
//! letter escaped, keys too ([`turns`], [`strict_json`]).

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
    (0x110BD, 0x110BD),  // Kaithi number sign (format)
    (0x110CD, 0x110CD),  // Kaithi number sign above (format)
    (0x13430, 0x1345F),  // Egyptian hieroglyph format controls
    (0x1BCA0, 0x1BCA3),  // shorthand format controls
    (0x1D173, 0x1D17A),  // musical format controls
    (0x1D400, 0x1D7FF),  // mathematical alphanumerics
    (0x1F100, 0x1F1FF),  // enclosed alphanumerics, supplement
    (0xE0000, 0xE0FFF),  // tags, variation selectors supplement
    (0xF0000, 0x10FFFF), // private use
];

/// Letters of Cyrillic, Greek and Armenian that look like Latin ones.
const LOOKALIKE: &str = "АВЕЅІЈКМНОРСТХУЁЇԚԜаеѕіјорсухһԁԛԝӏёїΑΒΕΖΗΙΚΜΝΟΡΤΥΧϹϲϳοαινυօսհոզ";

/// Scripts whose letters mostly look like Latin ones, or like other common letters.
const LOOKALIKE_SCRIPTS: &[(u32, u32)] = &[
    (0x13A0, 0x13FF),   // Cherokee
    (0x1400, 0x167F),   // Unified Canadian Aboriginal Syllabics
    (0x16A0, 0x16FF),   // Runic
    (0x2C80, 0x2CFF),   // Coptic
    (0x2D30, 0x2D7F),   // Tifinagh
    (0xA4D0, 0xA4FF),   // Lisu
    (0xAB70, 0xABBF),   // Cherokee supplement
    (0x10280, 0x102DF), // Lycian, Carian
    (0x10300, 0x1034F), // Old Italic, Gothic
    (0x10400, 0x1044F), // Deseret
    (0x104B0, 0x104FF), // Osage
    (0x118A0, 0x118FF), // Warang Citi
    (0x11FB0, 0x11FBF), // Lisu supplement
];

/// Scripts with letters that pass for Latin ones in a word with Latin letters.
const NEAR_LATIN: &[(u32, u32)] = &[
    (0x0370, 0x03FF), // Greek
    (0x0400, 0x052F), // Cyrillic
    (0x0530, 0x058F), // Armenian
    (0x1F00, 0x1FFF), // Greek extended
];

/// Right-to-left scripts: Hebrew, Arabic and their neighbours, and their presentation forms.
const RTL: &[(u32, u32)] = &[
    (0x0590, 0x08FF),
    (0xFB1D, 0xFDFF),
    (0xFE70, 0xFEFC),
    (0x10800, 0x10FFF),
    (0x1E800, 0x1EFFF),
];

/// `s` as a JSON string, quoted, strict: for an identifier, an address, a path or a command.
pub fn text(s: &str) -> String {
    format!("\"{}\"", escaped(s))
}

/// `s` as the inside of a JSON string, strict.
pub fn escaped(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let keep = kept_strict(&chars, true);
    written(&chars, &keep)
}

/// `s` as a JSON string, quoted, strict and with every right-to-left letter escaped too.
fn left_to_right(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    format!("\"{}\"", written(&chars, &kept_strict(&chars, false)))
}

/// `s` as a JSON string, quoted, as a value: free text stays as written, and each word that is
/// an identifier, an address or a path is strict.
fn value_text(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    format!("\"{}\"", written(&chars, &kept_value(&chars)))
}

/// `v` as compact JSON for the card: keys strict, values as [`value_text`] writes them.
pub fn json(v: &Value) -> String {
    json_with(v, (&text, &value_text))
}

/// `v` as compact JSON with every string strict and every right-to-left letter escaped, keys
/// too: shown beneath when [`turns`].
pub fn strict_json(v: &Value) -> String {
    json_with(v, (&left_to_right, &left_to_right))
}

/// True when [`json`] shows what may read as something else: a right-to-left letter of `v`'s,
/// which may change the order in which what is around it is drawn, or a word of a value made
/// only of letters that look Latin (Greek `ΑΜΑΖΟΝ`), kept there since ordinary Greek and
/// Russian words must stay readable. The card then shows [`strict_json`] too.
pub fn turns(v: &Value) -> bool {
    match v {
        Value::String(s) => {
            let chars: Vec<char> = s.chars().collect();
            let keep = kept_value(&chars);
            chars.iter().zip(keep).any(|(c, k)| k && rtl(*c)) || lookalike_word(&chars)
        }
        Value::Array(all) => all.iter().any(turns),
        Value::Object(map) => map
            .iter()
            .any(|(k, v)| text(k).chars().any(rtl) || turns(v)),
        _ => false,
    }
}

/// True when a word of `chars` (between spaces and punctuation) is made only of letters that
/// look Latin.
fn lookalike_word(chars: &[char]) -> bool {
    let mut words = chars.split(|c| !c.is_alphanumeric());
    words.any(|w| !w.is_empty() && w.iter().all(|c| LOOKALIKE.contains(*c)))
}

/// How a string is written as JSON, quoted.
type Writes<'a> = &'a dyn Fn(&str) -> String;

/// `v` as compact JSON, its keys and its string values written as `strings` says.
fn json_with(v: &Value, strings: (Writes, Writes)) -> String {
    let (key, value) = strings;
    match v {
        Value::String(s) => value(s),
        Value::Array(all) => format!("[{}]", joined(all.iter().map(|v| json_with(v, strings)))),
        Value::Object(map) => {
            let pairs = map
                .iter()
                .map(|(k, v)| format!("{}:{}", key(k), json_with(v, strings)));
            format!("{{{}}}", joined(pairs))
        }
        other => other.to_string(),
    }
}

fn joined(parts: impl Iterator<Item = String>) -> String {
    parts.collect::<Vec<_>>().join(",")
}

/// `chars` as the inside of a JSON string, each shown as it is where `keep` says so.
fn written(chars: &[char], keep: &[bool]) -> String {
    let mut out = String::with_capacity(chars.len());
    for (c, keep) in chars.iter().zip(keep) {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            ' '..='~' => out.push(*c),
            _ if *keep => out.push(*c),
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

/// For each character of a value, whether it is shown as it is: each word (between spaces) is
/// strict when it is technical, else free.
fn kept_value(chars: &[char]) -> Vec<bool> {
    let mut keep = vec![false; chars.len()];
    let mut start = 0;
    while start < chars.len() {
        let len = chars[start..]
            .iter()
            .take_while(|c| !c.is_whitespace())
            .count();
        let word = &chars[start..start + len];
        let kept = match technical(word) {
            true => kept_strict(word, true),
            false => kept_free(word),
        };
        keep[start..start + len].copy_from_slice(&kept);
        start += len + 1;
    }
    keep
}

/// True for a word that is an identifier, an address, a path or a command.
fn technical(word: &[char]) -> bool {
    let marks = |c: &char| "/\\@:=?&#%$<>|{}[]`^*_".contains(*c);
    let dotted = word.windows(2).any(|w| w[0] == '.' && w[1].is_alphabetic());
    word.iter().any(marks) || dotted
}

/// Free text: shown as written, but for what can't be seen or reverses the order, letters of
/// lookalike scripts, and a near-Latin letter in a run of letters with Latin ones (`pаypal`,
/// not `iPhone-ом`).
fn kept_free(chars: &[char]) -> Vec<bool> {
    let mut keep = vec![true; chars.len()];
    let mut start = 0;
    while start < chars.len() {
        let run = chars[start..]
            .iter()
            .take_while(|c| c.is_alphanumeric())
            .count();
        let end = start + run.max(1);
        let latin_run = chars[start..end].iter().any(|c| latin(*c));
        for at in start..end {
            let c = chars[at];
            let hidden = in_ranges(ESCAPED, c) && !shown_in_free_text(chars, at);
            let passes = latin_run && in_ranges(NEAR_LATIN, c) && c.is_alphabetic();
            keep[at] = !hidden && !in_ranges(LOOKALIKE_SCRIPTS, c) && !passes;
        }
        start = end;
    }
    keep
}

/// What [`ESCAPED`] lists that free text shows: fullwidth punctuation (`，` `！`), flags, and an
/// emoji's variation selector or the joiner between two emoji.
fn shown_in_free_text(chars: &[char], at: usize) -> bool {
    let c = chars[at] as u32;
    let emoji = |i: Option<usize>| i.and_then(|i| chars.get(i)).is_some_and(|c| is_emoji(*c));
    let before = at.checked_sub(1);
    match c {
        0xFF01..=0xFF0F | 0xFF1A..=0xFF20 | 0xFF3B..=0xFF40 | 0xFF5B..=0xFF65 => true,
        0x1F1E6..=0x1F1FF => true,
        0xFE0E | 0xFE0F => emoji(before),
        0x200D => emoji(before) && emoji(Some(at + 1)),
        _ => false,
    }
}

fn is_emoji(c: char) -> bool {
    matches!(c as u32, 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x1F300..=0x1FAFF)
}

/// Strict: for each character of `chars`, whether it is shown as it is (ASCII aside). Right-to-
/// left letters are kept in a string of nothing else but spaces, when `rtl_alone` allows.
fn kept_strict(chars: &[char], rtl_alone: bool) -> Vec<bool> {
    let rtl_alone = rtl_alone
        && chars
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
        let letters = || word.iter().filter(|c| !c.is_ascii_digit());
        let mixed = letters().any(|c| latin(*c)) && letters().any(|c| !latin(*c));
        let alike = letters().all(|c| LOOKALIKE.contains(*c));
        for at in start..end {
            let (c, before) = (chars[at], at.checked_sub(1).filter(|b| *b >= start));
            let mark_of = |b: usize| keep[b] && block(chars[b]) == block(c);
            let letter = c.is_alphanumeric() || before.is_some_and(mark_of);
            let other = !mixed && !alike && !in_ranges(LOOKALIKE_SCRIPTS, c);
            let plain = latin(c) || c.is_ascii_digit() || (other && (!rtl(c) || rtl_alone));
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

/// A Latin letter: ASCII, or of Latin-1, Latin Extended and Latin Extended Additional
/// (Vietnamese), whose marks are visible.
fn latin(c: char) -> bool {
    let extended = matches!(c as u32, 0x00C0..=0x024F | 0x1E00..=0x1EFF);
    c.is_ascii_alphabetic() || (extended && c.is_alphabetic())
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
