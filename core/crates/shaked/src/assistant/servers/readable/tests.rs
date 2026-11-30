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

/// A sentence that has right-to-left letters stays readable, and the card shows it strict too,
/// so its order can't hide anything; one without them needs no second form.
#[test]
fn right_to_left_free_text_is_also_shown_strict() {
    for (sentence, turns_it) in [
        (SENTENCES[7], true),
        (SENTENCES[8], true),
        (SENTENCES[0], false),
    ] {
        let v = json!({ "note": sentence });
        assert_eq!(turns(&v), turns_it, "{sentence}");
        let strict = strict_json(&v);
        assert_eq!(serde_json::from_str::<Value>(&strict).unwrap(), v);
        if turns_it {
            assert!(strict.is_ascii() || !strict.chars().any(rtl), "{strict}");
        }
    }
}

/// A brand glued to a word of another script stays readable; a lookalike inside one doesn't.
#[test]
fn a_latin_word_beside_another_script_stays_readable() {
    let said = "Купил iPhone-ом 2 шт.";
    assert_eq!(json(&json!({ "n": said })), format!("{{\"n\":\"{said}\"}}"));
}

/// Ordinary sentences, each with digits, a currency and a product name, as people write them.
const SENTENCES: [&str; 15] = [
    "Bitte bestelle 3 Stück iPhone 15 für 999,99 € bis Freitag – danke!",
    "J’ai commandé 2 MacBook Air à 1 299 € — livraison le 3 mai…",
    "Tôi đã mua 2 chiếc iPhone 15 với giá 25.990.000 ₫ hôm qua.",
    "Zamówiłem 2 sztuki Galaxy S24 za 3 999 zł, dostawa jutro.",
    "Dün 2 adet iPhone 15 aldım, toplam 45.999 ₺ ödedim; kırmızı olanı.",
    "Я купил 2 iPhone 15 за 89 990 ₽ — доставка завтра.",
    "Αγόρασα 2 iPhone 15 για 999 € χθες.",
    "קניתי 2 מכשירי iPhone 15 ב־3,999 ₪ אתמול.",
    "اشتريت 2 من iPhone 15 بسعر 3,999 ريال أمس.",
    "मैंने कल 2 iPhone 15 ₹79,900 में खरीदे।",
    "ฉันซื้อ iPhone 15 จำนวน 2 เครื่อง ราคา 32,900 บาท เมื่อวาน",
    "我昨天买了2台iPhone 15手机，一共花了11998元。",
    "昨日iPhone 15を2台買いました。合計は249,800円です。",
    "어제 iPhone 15를 2대 샀어요. 총 2,500,000원입니다.",
    "Great job 🎉👍 on the 2nd release of Shakedown 2.0!",
];

/// Free text of any language stays as it is written: its letters, punctuation, digits,
/// currency signs, emoji and the Latin words mixed in.
#[test]
fn ordinary_sentences_of_any_language_stay_readable() {
    for sentence in SENTENCES {
        let v = json!({ "note": sentence });
        assert_eq!(json(&v), format!("{{\"note\":\"{sentence}\"}}"));
    }
}

/// A letter of Lisu or Cherokee looks Latin: in an address, an identifier or a key it is
/// escaped, and in free text too, since those scripts are mostly lookalikes.
#[test]
fn lookalike_scripts_are_escaped() {
    let lisu: String = [0xA4EE, 0xA4D1, 0xA4D1, 0xA4E1, 0xA4F0]
        .map(|c| char::from_u32(c).unwrap())
        .iter()
        .collect();
    let escaped: String = ["a4ee", "a4d1", "a4d1", "a4e1", "a4f0"].map(u).concat();
    let to = json(&json!({ "to": format!("{lisu}.com") }));
    assert_eq!(to, format!("{{\"to\":\"{escaped}.com\"}}"));
    let key = json(&json!({ lisu.clone(): 1 }));
    assert_eq!(key, format!("{{\"{escaped}\":1}}"));
    let said = json(&json!({ "note": format!("Buy {lisu} shares") }));
    assert_eq!(said, format!("{{\"note\":\"Buy {escaped} shares\"}}"));
    let cherokee: String = [0x13DA, 0x13A2, 0x13B5, 0x13AC]
        .map(|c| char::from_u32(c).unwrap())
        .iter()
        .collect();
    let shown = text(&format!("{cherokee}.example"));
    assert!(!shown.contains(&cherokee), "{shown}");
}

/// In free text, what can't be seen or reverses the order is still escaped, and so is a
/// lookalike in a word with Latin letters.
#[test]
fn free_text_still_shows_what_hides() {
    let zwsp = char::from_u32(0x200B).unwrap();
    let rlo = char::from_u32(0x202E).unwrap();
    let said = json(&json!({ "note": format!("hello{zwsp} world {rlo}today") }));
    assert_eq!(
        said,
        format!(
            "{{\"note\":\"hello{} world {}today\"}}",
            u("200b"),
            u("202e")
        )
    );
    let mixed = json(&json!({ "note": "Log in to p\u{430}ypal now" }));
    assert_eq!(
        mixed,
        format!("{{\"note\":\"Log in to p{}ypal now\"}}", u("0430"))
    );
}

#[test]
fn arguments_are_compact_json_with_their_keys_escaped_too() {
    let v = json!({"to\u{200b}": ["a", 1, true, null], "n": 2.5});
    let shown = json(&v);
    let want = format!("{{\"n\":2.5,\"to{}\":[\"a\",1,true,null]}}", u("200b"));
    assert_eq!(shown, want);
    assert_eq!(serde_json::from_str::<Value>(&shown).unwrap(), v);
}

/// The strict line escapes every right-to-left letter, also in a string, or a key, of nothing
/// else; the readable line keeps them.
#[test]
fn the_strict_line_escapes_every_right_to_left_letter() {
    let (david, moshe) = ("\u{5d3}\u{5d5}\u{5d3}", "\u{5de}\u{5e9}\u{5d4}");
    for v in [
        json!({ "to": [david, moshe] }),
        json!({ david: 1 }),
        json!({ "note": format!("{david} {moshe}") }),
    ] {
        assert!(turns(&v), "{v}");
        let strict = strict_json(&v);
        assert!(!strict.chars().any(rtl), "{strict}");
        assert_eq!(serde_json::from_str::<Value>(&strict).unwrap(), v);
        assert!(json(&v).contains(david), "{}", json(&v));
    }
    let hebrew: String = ["05d3", "05d5", "05d3"].map(u).concat();
    let strict = strict_json(&json!({ "to": [david] }));
    assert_eq!(strict, format!("{{\"to\":[\"{hebrew}\"]}}"));
}

/// A word made only of letters that look Latin stays as written on the readable line, where an
/// ordinary Greek or Russian word must stay readable; the strict line beneath shows it escaped.
#[test]
fn a_word_of_lookalikes_is_also_shown_strict() {
    let amazon = "\u{391}\u{39c}\u{391}\u{396}\u{39f}\u{39d}";
    let v = json!({ "vendor": amazon, "n": 1 });
    assert_eq!(json(&v), format!("{{\"n\":1,\"vendor\":\"{amazon}\"}}"));
    assert!(turns(&v));
    let escaped: String = ["0391", "039c", "0391", "0396", "039f", "039d"]
        .map(u)
        .concat();
    assert_eq!(
        strict_json(&v),
        format!("{{\"n\":1,\"vendor\":\"{escaped}\"}}")
    );
    let said = json!({ "note": format!("Pay {amazon} today") });
    assert!(turns(&said));
    for (i, sentence) in SENTENCES.iter().enumerate() {
        let v = json!({ "note": sentence });
        assert_eq!(turns(&v), i == 7 || i == 8, "{sentence}");
        assert_eq!(json(&v), format!("{{\"note\":\"{sentence}\"}}"));
    }
}
