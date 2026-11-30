//! Making one result fit its share of what is sent, by its fields: its JSON is never cut.

use serde_json::Value;

use crate::text::cut;

/// The shortest a string is cut to, in bytes.
const KEPT: usize = 200;
/// Room for the note a cut adds, in bytes.
const NOTE: usize = 40;

/// `entry` in at most `max` bytes of JSON: its longest strings are cut first, then its last
/// claims and open questions are left out, and it says how many.
pub fn fit(mut entry: Value, max: usize) -> Value {
    loop {
        let size = entry.to_string().len();
        if size <= max || !(cut_longest(&mut entry, size - max) || leave_out_one(&mut entry)) {
            return entry;
        }
    }
}

/// Cuts the longest string of `v` by `excess` bytes, keeping at least [`KEPT`], and says so;
/// false when no string is long enough to get shorter.
fn cut_longest(v: &mut Value, excess: usize) -> bool {
    let mut best = (KEPT + NOTE, None);
    longest(v, String::new(), &mut best);
    let Some(at) = best.1 else {
        return false;
    };
    let Some(Value::String(s)) = v.pointer_mut(&at) else {
        return false;
    };
    *s = cut(s, s.len().saturating_sub(excess + NOTE).max(KEPT));
    mark_shortened(v, &at);
    true
}

/// Marks `shortened: true` on the object that holds the string at `at`, and on the claim that
/// holds it: a claim checked whole and then cut must not read as verified whole.
fn mark_shortened(v: &mut Value, at: &str) {
    let holder = at.rsplit_once('/').map_or("", |(holder, _)| holder);
    let claim: String = at.split('/').take(4).collect::<Vec<_>>().join("/");
    let in_claim = claim.starts_with("/report/claims/") && claim.len() < at.len();
    for pointer in [Some(holder), in_claim.then_some(claim.as_str())]
        .into_iter()
        .flatten()
    {
        if let Some(Value::Object(object)) = v.pointer_mut(pointer) {
            object.insert("shortened".into(), Value::Bool(true));
        }
    }
}

/// Finds the longest string in `v`, at JSON pointer `at`, if longer than `best`'s.
fn longest(v: &Value, at: String, best: &mut (usize, Option<String>)) {
    match v {
        Value::String(s) if s.len() > best.0 => *best = (s.len(), Some(at)),
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                longest(item, format!("{at}/{i}"), best);
            }
        }
        Value::Object(map) => {
            for (key, item) in map {
                let key = key.replace('~', "~0").replace('/', "~1");
                longest(item, format!("{at}/{key}"), best);
            }
        }
        _ => {}
    }
}

/// Leaves out the report's last claim, or else its last open question, and counts it; false
/// when it has neither.
fn leave_out_one(entry: &mut Value) -> bool {
    let Some(report) = entry.get_mut("report") else {
        return false;
    };
    for (list, count) in [
        ("claims", "claims_left_out"),
        ("open_questions", "open_questions_left_out"),
    ] {
        let items = report.get_mut(list).and_then(Value::as_array_mut);
        if items.and_then(Vec::pop).is_some() {
            report[count] = (report[count].as_u64().unwrap_or(0) + 1).into();
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A long field is cut, with a note of how much, and the rest stays as it was.
    #[test]
    fn the_longest_fields_are_cut_first() {
        let entry = json!({"agent": "a", "report": {"answer": "x".repeat(5_000),
            "claims": [{"claim": "short"}], "open_questions": []}});
        let fit = fit(entry, 1_000);
        assert!(fit.to_string().len() <= 1_000, "{fit}");
        assert!(fit["report"]["answer"]
            .as_str()
            .unwrap()
            .contains("more bytes"));
        assert_eq!(fit["report"]["claims"][0]["claim"], "short");
    }

    /// A verified claim whose words or quote were cut says so, on the quote and on the claim.
    #[test]
    fn a_shortened_claim_or_quote_says_it_was_shortened() {
        let quote = json!({"branch": "b", "step": 1, "quote": "q".repeat(3_000)});
        let entry = json!({"report": {"answer": "a", "open_questions": [], "claims": [
            {"claim": "c".repeat(3_000), "verified": true, "evidence": [quote]},
            {"claim": "whole", "verified": true, "evidence": []}]}});
        let fit = fit(entry, 1_500);
        let claims = &fit["report"]["claims"];
        assert_eq!(claims[0]["shortened"], true, "{fit}");
        assert_eq!(claims[0]["evidence"][0]["shortened"], true, "{fit}");
        assert!(claims[1].get("shortened").is_none(), "{fit}");
    }

    /// When cutting strings isn't enough, the last claims are left out, and counted.
    #[test]
    fn then_the_last_claims_are_left_out() {
        let claims: Vec<Value> = (0..50).map(|i| json!({"claim": format!("c{i}")})).collect();
        let entry = json!({"report": {"answer": "a", "claims": claims, "open_questions": ["q"]}});
        let fit = fit(entry, 600);
        assert!(fit.to_string().len() <= 600, "{fit}");
        let left = fit["report"]["claims_left_out"].as_u64().unwrap();
        assert_eq!(
            fit["report"]["claims"].as_array().unwrap().len() as u64 + left,
            50
        );
        assert_eq!(
            fit["report"]["claims"][0]["claim"], "c0",
            "the first are kept"
        );
    }

    /// What can't be made smaller is given as it is, never cut in the middle of its JSON.
    #[test]
    fn what_cannot_shrink_stays_whole() {
        let entry = json!({"agent": "a", "error": "e"});
        assert_eq!(fit(entry.clone(), 5), entry);
    }
}
