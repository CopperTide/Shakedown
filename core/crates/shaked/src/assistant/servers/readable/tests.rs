//! What a card shows of what a call sends. The expected escapes are built with [`u`], so this
//! file holds none of the characters it tests.

use serde_json::json;

use super::*;

/// The escape of the UTF-16 unit `hex`, as a card writes it.
fn u(hex: &str) -> String {
    format!("{}u{hex}", '\\')
}

/// `s` as a card shows it, checked to parse back to exactly `s`.
fn same(s: &str) -> String {
    let shown = text(s);
    assert_eq!(
        serde_json::from_str::<String>(&shown).unwrap(),
        s,
        "{shown}"
    );
    shown
}

#[test]
fn invisible_and_bidirectional_characters_are_escaped() {
    let rlo = format!("\"alice@corp.com{}moc.live\"", u("202e"));
    assert_eq!(same("alice@corp.com\u{202e}moc.live"), rlo);
    assert_eq!(same("pay\u{200b}pal"), format!("\"pay{}pal\"", u("200b")));
    let spaces = format!("\"a{}b{}c{}\"", u("00a0"), u("3000"), u("feff"));
    assert_eq!(same("a\u{a0}b\u{3000}c\u{feff}"), spaces);
    let tag = format!("\"x{}{}\"", u("db40"), u("dc41"));
    assert_eq!(same("x\u{e0041}"), tag);
    assert_eq!(same("line\nnext\t\"q\" \\"), r#""line\nnext\t\"q\" \\""#);
    let mark = format!("\"e{}\"", u("0301"));
    assert_eq!(same("e\u{301}"), mark, "a mark that changes a letter");
}

#[test]
fn letters_of_any_language_stay_readable() {
    for plain in [
        "Gr\u{fc}\u{df}e an J\u{fc}rgen, \u{c6}r\u{f8}",
        "\u{43f}\u{440}\u{438}\u{432}\u{435}\u{442} \u{43c}\u{438}\u{440}",
        "\u{65e5}\u{672c}\u{8a9e}\u{306e}\u{30c6}\u{30ad}\u{30b9}\u{30c8}",
        "\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947} \u{926}\u{941}\u{928}\u{93f}\u{92f}\u{93e}",
        "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}",
        "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645}",
        "\u{c548}\u{b155}\u{d558}\u{c138}\u{c694}",
        "\u{395}\u{3bb}\u{3bb}\u{3b7}\u{3bd}\u{3b9}\u{3ba}\u{3ac}",
    ] {
        assert_eq!(same(plain), format!("\"{plain}\""));
    }
}

/// A word that only looks Latin is shown for what it is.
#[test]
fn lookalikes_are_escaped() {
    let mixed = format!("\"p{}ypal\"", u("0430"));
    assert_eq!(same("p\u{430}ypal"), mixed, "mixed scripts");
    let cyrillic = format!("\"{}{}{}\"", u("0440"), u("0430"), u("0443"));
    assert_eq!(
        same("\u{440}\u{430}\u{443}"),
        cyrillic,
        "a Cyrillic word of lookalikes"
    );
    assert_eq!(
        same("\u{ff50}ay"),
        format!("\"{}ay\"", u("ff50")),
        "fullwidth"
    );
    let math = format!("\"{}{}\"", u("d835"), u("dc1a"));
    assert_eq!(same("\u{1d41a}"), math, "mathematical a");
    assert_eq!(
        same("x\u{b2}"),
        format!("\"x{}\"", u("00b2")),
        "superscript two"
    );
}

/// Right-to-left letters are drawn in an order that depends on their neighbours: they stay
/// only among their own and spaces.
#[test]
fn right_to_left_letters_stay_only_on_their_own() {
    let hebrew: String = ["05e9", "05dc", "05d5", "05dd"].map(u).concat();
    let word = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}";
    assert_eq!(same(&format!("{word} 12")), format!("\"{hebrew} 12\""));
    assert_eq!(same(&format!("a {word}")), format!("\"a {hebrew}\""));
}

#[test]
fn arguments_are_compact_json_with_their_keys_escaped_too() {
    let v = json!({"to\u{200b}": ["a", 1, true, null], "n": 2.5});
    let shown = json(&v);
    let want = format!("{{\"n\":2.5,\"to{}\":[\"a\",1,true,null]}}", u("200b"));
    assert_eq!(shown, want);
    assert_eq!(serde_json::from_str::<Value>(&shown).unwrap(), v);
}
