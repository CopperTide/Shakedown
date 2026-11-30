//! A diagnosis: where a run went wrong, and the evidence for it.
//!
//! What can be checked is checked in code: the steps exist, and each quote is in the step it
//! names. Whether the steps really are the cause can't be, and nothing here claims it. A
//! diagnosis with evidence that isn't there goes back to the model, which can read the steps
//! again; it is never shown.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::spec as tool;
use crate::{
    assistant::servers::hide::looks_random,
    model::Event,
    ops::OpCtx,
    trace::{step::shown, Trace},
};

pub const DIAGNOSIS: &str = "report_diagnosis";

/// Shorter quotes, or those of fewer words (runs of letters and digits), are found nearly
/// anywhere, so they prove nothing.
const MIN_QUOTE: usize = 8;
const MIN_WORDS: usize = 2;

pub(super) fn spec() -> Value {
    let about = "Shows the person your diagnosis of a run as a card, once you have read the steps that \
prove it. Every quote is checked against its step; if one isn't there you get an error, so read the step \
(runs_steps, detail whole) and copy its words exactly. Don't repeat the card's content in your reply.";
    let properties = json!({
        "branch": text("The branch."),
        "headline": text("What went wrong, in one short sentence."),
        "cause": text("Why it happened, in two or three sentences."),
        "step": step(FIRST_WRONG),
        "source": {"type": "string", "enum": ["agent", "world"], "description": "`agent`: an agent \
            made a mistake. `world`: a system gave a wrong answer, lost a write or failed."},
        "confidence": {"type": "string", "enum": ["high", "medium", "low"]},
        "evidence": list("One to six quotes.", json!({
            "step": step("The step's number."),
            "quote": text("Words copied exactly from that step, at least 8 characters."),
            "shows": text("In a few words, what this shows.")})),
        "fixes": list("At most four, the best first.", json!({
            "title": text("The change, in a few words."),
            "kind": {"type": "string",
                "enum": ["prompt", "model", "tools", "team", "process", "world"]},
            "detail": text("Exactly what to change, and why it should help.")})),
    });
    strict(DIAGNOSIS, about, properties)
}

/// A tool whose calls the provider holds to its schema, every property required. Its lists are
/// what models get wrong most, and every call that fails costs a step.
pub(super) fn strict(name: &str, about: &str, properties: Value) -> Value {
    let required = names(&properties);
    let required: Vec<&str> = required.iter().map(String::as_str).collect();
    let mut spec = tool(name, about, properties, &required);
    spec["strict"] = json!(true);
    spec
}

const FIRST_WRONG: &str = "The step where it first went wrong: the earliest one that, done differently \
or answered truthfully, would have prevented the failure. If a system gave a wrong answer, the call that \
got it.";

pub(super) fn text(about: &str) -> Value {
    json!({"type": "string", "description": about})
}

pub(super) fn step(about: &str) -> Value {
    json!({"type": "integer", "description": about})
}

/// A list of objects that have all of `properties`.
pub(super) fn list(about: &str, properties: Value) -> Value {
    json!({"type": "array", "description": about, "items": {
        "type": "object", "required": names(&properties), "properties": properties,
        "additionalProperties": false}})
}

pub(super) fn names(properties: &Value) -> Vec<String> {
    let map = properties.as_object();
    map.map_or(vec![], |m| m.keys().cloned().collect())
}

#[derive(Debug, Serialize, Deserialize)]
struct Diagnosis {
    branch: String,
    headline: String,
    cause: String,
    step: i64,
    source: Source,
    confidence: Confidence,
    evidence: Vec<Evidence>,
    #[serde(default)]
    fixes: Vec<Fix>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Source {
    Agent,
    World,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Confidence {
    High,
    Medium,
    Low,
}

#[derive(Debug, Serialize, Deserialize)]
struct Evidence {
    step: i64,
    quote: String,
    #[serde(default)]
    shows: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct Fix {
    title: String,
    kind: String,
    detail: String,
}

/// The diagnosis with the agent of its step and the pages of its steps, or what is wrong with
/// its evidence.
pub(super) async fn check(ctx: &OpCtx<'_>, input: Value) -> Result<Value, String> {
    let d: Diagnosis = serde_json::from_value(input).map_err(|e| e.to_string())?;
    let trace = Trace::load(ctx, &d.branch).await;
    let trace = trace.map_err(|e| e.message().to_string())?;
    let problems = problems(&d, &trace);
    if !problems.is_empty() {
        return Err(format!(
            "not shown, because its evidence doesn't hold:\n- {}",
            problems.join("\n- ")
        ));
    }
    let mut out = json!(d);
    out["agent"] = json!(trace.step(d.step).and_then(|e| e.agent.clone()));
    out["page"] = json!(trace.page(Some(d.step)));
    for e in out["evidence"].as_array_mut().into_iter().flatten() {
        e["page"] = json!(trace.page(e["step"].as_i64()));
        if common(&trace, e["quote"].as_str().unwrap_or_default()).is_some() {
            e["common"] = json!(true);
        }
    }
    Ok(out)
}

fn problems(d: &Diagnosis, trace: &Trace) -> Vec<String> {
    let mut out = vec![];
    if trace.step(d.step).is_none() {
        out.push(format!("there is no step {}", d.step));
    }
    let said = format!("{} {}", d.headline, d.cause);
    if d.evidence.is_empty() {
        out.push("there is no evidence".into());
    } else if d.evidence.iter().all(|e| {
        let parts = recorded(trace, e.step, &e.quote);
        !parts.is_empty() && parts_prove_nothing(&said, &parts)
    }) {
        out.push(ONLY_IDS.into());
    }
    let wrong = d.evidence.iter().filter_map(|e| {
        let common = || common(trace, &e.quote).and_then(|c| not_about(&said, &e.quote, c));
        quote_problem(trace, e.step, &e.quote).or_else(common)
    });
    out.extend(wrong);
    out
}

/// What evidence that proves nothing alone is told.
pub(super) const ONLY_IDS: &str = "its quotes are only ids, or a lone yes, no, type or role: \
quote what the step says too";

/// What is wrong with `quote` as evidence from step `step` of `trace`, if anything: the step
/// must exist and record the quote, which must say something.
pub(super) fn quote_problem(trace: &Trace, step: i64, quote: &str) -> Option<String> {
    let Some(event) = trace.step(step) else {
        return Some(format!("there is no step {step}"));
    };
    if let Some(why) = says_nothing(quote) {
        return Some(format!("the quote from step {step} {why}"));
    }
    (!holds(event, &plain(quote))).then(|| format!("step {step} doesn't contain {quote:?}"))
}

/// Why `quote` says nothing, if it doesn't: shorter quotes, or a single word such as a field's
/// name, are found nearly anywhere. Length and words are counted for any language: in a script
/// written without spaces ([`dense`]) each character counts twice toward the length, and every
/// two characters make a word.
pub(super) fn says_nothing(quote: &str) -> Option<&'static str> {
    let (length, words) = content(&plain(quote));
    match () {
        _ if length < MIN_QUOTE => Some("is too short"),
        _ if words < MIN_WORDS => {
            Some("is a single word: quote at least two words of what it says")
        }
        _ => None,
    }
}

/// The length of `text` and its words, as [`says_nothing`] counts them.
fn content(text: &str) -> (usize, usize) {
    let (mut length, mut words, mut run) = (0, 0, (0, 0));
    let mut end_run = |run: &mut (usize, usize)| {
        words += usize::from(run.0 > 0) + run.1.div_ceil(2);
        *run = (0, 0);
    };
    for c in text.chars() {
        length += 1 + usize::from(dense(c));
        // A dense script's marks (Thai vowels and tones) belong to its words.
        match (dense(c), c.is_alphanumeric()) {
            (true, _) => run.1 += 1,
            (false, true) if run.1 > 0 => {
                end_run(&mut run);
                run.0 = 1;
            }
            (false, true) => run.0 = 1,
            (false, false) => end_run(&mut run),
        }
    }
    end_run(&mut run);
    (length, words)
}

/// A character of a script written without spaces between words: Chinese, Japanese, Thai,
/// Lao, Khmer, Myanmar and Tibetan.
fn dense(c: char) -> bool {
    const DENSE: [(u32, u32); 9] = [
        (0x0E00, 0x0EFF),   // Thai, Lao
        (0x0F00, 0x0FFF),   // Tibetan
        (0x1000, 0x109F),   // Myanmar
        (0x1780, 0x17FF),   // Khmer
        (0x3040, 0x30FF),   // Hiragana, Katakana
        (0x3400, 0x4DBF),   // CJK extension A
        (0x4E00, 0x9FFF),   // CJK
        (0xF900, 0xFAFF),   // CJK compatibility
        (0x20000, 0x3FFFF), // CJK extensions
    ];
    let c = c as u32;
    DENSE.iter().any(|(from, to)| (*from..=*to).contains(&c))
}

/// True when `quote` is only fields each with an id for a value, such as `"id":"toolu_01X"` or
/// `order: #W1`: it proves the step has those ids, not what it says, so it can't verify
/// anything alone. A value is an id when it is one token with a digit or a `#`, or one that
/// looks random; a word (`"status":"failed"`, `false`, `ConnectionRefused`) says something.
pub(super) fn only_an_id(quote: &str) -> bool {
    let inner = plain(quote);
    let inner = inner.trim_matches(|c: char| "{}[] ".contains(c));
    let pairs: Vec<&str> = inner.split(',').map(str::trim).collect();
    let an_id = |pair: &&str| {
        let Some((_, value)) = pair.split_once([':', '=']) else {
            return false;
        };
        let value = value.trim().trim_matches(|c: char| "\"' ".contains(c));
        let marked = value.contains(|c: char| c.is_ascii_digit() || c == '#');
        let one = !value.is_empty() && !value.contains(char::is_whitespace);
        one && (marked || looks_random(value))
    };
    pairs.iter().all(an_id)
}

/// True when `quote` can't verify `claim` alone: it is only ids ([`only_an_id`]), or one field
/// that is in nearly every result. That is a field `type` or `role`, or one whose value is only
/// `true`, `false`, `null`, `ok`, `yes` or `no` and whose key shares no word with the claim:
/// `"ok": true` proves nothing of a refund, `"refunded": false` does.
pub(super) fn proves_nothing(claim: &str, quote: &str) -> bool {
    const BARE: [&str; 6] = ["true", "false", "null", "ok", "yes", "no"];
    if only_an_id(quote) {
        return true;
    }
    let inner = plain(quote);
    let inner = inner.trim_matches(|c: char| "{}[] ".contains(c));
    let Some((key, value)) = inner
        .split_once([':', '='])
        .filter(|_| !inner.contains(','))
    else {
        return false;
    };
    let bare = |s: &str| {
        s.trim()
            .trim_matches(|c: char| "\"' ".contains(c))
            .to_string()
    };
    let (key, value) = (bare(key), bare(value));
    ["type", "role"].contains(&key.as_str())
        || (BARE.contains(&value.as_str()) && !shares_a_word(claim, &key))
}

/// True when a word of `claim` and a word of `key` (of 3 letters or more) are one the start of
/// the other: "refund" and `refunded`, "stock" and `in_stock`.
fn shares_a_word(claim: &str, key: &str) -> bool {
    let words = |s: &str| -> Vec<String> {
        let all = s.to_lowercase();
        let all = all.split(|c: char| !c.is_alphanumeric());
        all.filter(|w| w.chars().count() >= 3)
            .map(str::to_string)
            .collect()
    };
    let claimed = words(claim);
    words(key).iter().any(|k| {
        claimed
            .iter()
            .any(|c| c.starts_with(k.as_str()) || k.starts_with(c.as_str()))
    })
}

/// How often `quote` recurs in the run, when it is in more than a quarter of its steps and in
/// more than two: `(found, steps)`. Such a quote isn't specific to one step, but it may be the
/// point, as with an error that recurs. Counting stops once it is common.
pub(super) fn common(trace: &Trace, quote: &str) -> Option<(usize, usize)> {
    let plain = plain(quote);
    let steps = trace.steps().count();
    let most = (steps / 4).max(2);
    let found = trace
        .steps()
        .filter(|e| holds(e, &plain))
        .take(most + 1)
        .count();
    (found > most).then_some((found, steps))
}

/// Why a common `quote` can't support `claim`, if it can't: only a claim about it may rest on
/// it, one that has most of the words of its values (a field's key says nothing of what
/// happened). Then it is verified and marked common.
pub(super) fn not_about(
    claim: &str,
    quote: &str,
    (found, steps): (usize, usize),
) -> Option<String> {
    let claim = plain(claim);
    let words = said_words(&plain(quote));
    let shared = words.iter().filter(|w| claim.contains(w.as_str())).count();
    let about = shared * 2 > words.len();
    (!about).then(|| {
        format!(
            "{quote:?} is in more than {} of the run's {steps} steps, so it isn't specific; it can \
             support only a claim about it",
            found - 1
        )
    })
}

/// The words of the values in `quote` that say something: of 4 letters or more, or of a script
/// without spaces. A field's key (one token before a `:` or `=`) is left out.
fn said_words(quote: &str) -> Vec<String> {
    let pieces = quote.split(|c: char| "{}[],".contains(c));
    let words = pieces.flat_map(|p| value_of(p).split(|c: char| !c.is_alphanumeric()));
    let says = |w: &&str| w.chars().count() >= 4 || w.chars().any(dense);
    words.filter(says).map(str::to_string).collect()
}

/// True when no recorded part of a quote ([`recorded`]) verifies `claim` alone. Of several parts,
/// only one that says something by itself can.
pub(super) fn parts_prove_nothing(claim: &str, parts: &[String]) -> bool {
    let alone = parts.len() == 1;
    let proves = |p: &String| !proves_nothing(claim, p) && (alone || says_nothing(p).is_none());
    !parts.iter().any(proves)
}

/// The value of a field `piece` (after a key of one token and a `:` or `=`), or all of it.
fn value_of(piece: &str) -> &str {
    match piece.split_once([':', '=']) {
        Some((key, value)) if !key.trim().trim_matches(['"', '\'']).contains(' ') => value,
        _ => piece,
    }
}

/// True when `quote` (plain) is in something the step recorded (a text, or a value as JSON), or
/// in the step's text as the steps show it, if what it has of the record says something. The
/// display's own words, a step's number and who did it prove nothing.
fn holds(step: &Event, quote: &str) -> bool {
    in_a_value(&step.payload, quote) || !as_shown(step, quote).is_empty()
}

/// What `quote` has of the record of step `step`, part by part: all of it when it is in a value,
/// else the recorded parts of it where the step's text shows it. Empty when it doesn't hold.
pub(super) fn recorded(trace: &Trace, step: i64, quote: &str) -> Vec<String> {
    let quote = plain(quote);
    match trace.step(step) {
        Some(step) if in_a_value(&step.payload, &quote) => vec![quote],
        Some(step) => as_shown(step, &quote),
        None => vec![],
    }
}

/// The recorded parts of `quote` (plain) where the step's text has it, if together they say
/// something; else none.
fn as_shown(step: &Event, quote: &str) -> Vec<String> {
    let (text, recorded) = plain_shown(step);
    let parts = text.match_indices(quote).map(|(at, _)| {
        let ours = |i: usize| !recorded[at + i];
        let kept = quote.char_indices();
        let kept: String = kept.map(|(i, c)| if ours(i) { '\0' } else { c }).collect();
        let parts = kept.split('\0').map(str::trim).filter(|p| !p.is_empty());
        parts.map(str::to_string).collect::<Vec<_>>()
    });
    let says = |parts: &Vec<String>| says_nothing(&parts.join(" ")).is_none();
    parts.into_iter().find(says).unwrap_or_default()
}

/// The step's text as [`plain`] makes it, and for each of its bytes whether it was recorded.
fn plain_shown(step: &Event) -> (String, Vec<bool>) {
    let (mut text, mut recorded) = (String::new(), vec![]);
    let mut space = None;
    for (c, r) in shown(step) {
        if c.is_whitespace() {
            space = space.or(Some(r));
            continue;
        }
        if let Some(r) = space.take().filter(|_| !text.is_empty()) {
            text.push(' ');
            recorded.push(r);
        }
        text.push(c);
        let bytes: usize = c.to_lowercase().map(char::len_utf8).sum();
        recorded.resize(recorded.len() + bytes, r);
    }
    // All at once, as `plain` does: a sigma's form depends on its place in the word, its length
    // doesn't.
    (text.to_lowercase(), recorded)
}

/// True when `quote` (plain) is in a text of `v`, or in a part of it as JSON.
pub(super) fn in_a_value(v: &Value, quote: &str) -> bool {
    let inside = match v {
        Value::String(s) => return plain(s).contains(quote),
        Value::Array(all) => all.iter().any(|v| in_a_value(v, quote)),
        // A model call's request repeats the conversation, so it isn't that step's own.
        Value::Object(map) if map.contains_key("request") => {
            return (map.iter().filter(|(k, _)| *k != "request"))
                .any(|(_, v)| in_a_value(v, quote));
        }
        Value::Object(map) => map.values().any(|v| in_a_value(v, quote)),
        _ => false,
    };
    inside || plain(&v.to_string()).contains(quote)
}

/// Lower case, with each run of spaces and line breaks as one space.
pub(super) fn plain(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BranchStatus, EventKind};
    use crate::testkit;

    fn trace() -> Trace {
        let call = json!({"name": "return_items", "args": {"order": "#W1"},
            "result": "{\"status\": \"return requested\"}", "request": "hidden words here"});
        let note = json!({"note": "Customer said:\n  \"exchange only\" if one is possible."});
        Trace {
            branch: testkit::branch(BranchStatus::Failed),
            events: vec![
                testkit::event(10, Some("triage"), EventKind::Handoff, note),
                testkit::event(17, Some("resolver"), EventKind::ToolCall, call),
            ],
            ticket: None,
        }
    }

    fn found(step: i64, quote: &str) -> Vec<String> {
        let d = serde_json::from_value(json!({
            "branch": "b", "headline": "h", "cause": "c", "step": 17, "source": "agent",
            "confidence": "high", "evidence": [{"step": step, "quote": quote}]}));
        problems(&d.unwrap(), &trace())
    }

    /// What is wrong with a quote from step `step` of a run with a model call that failed (18)
    /// and a refused tool call (19) too.
    fn shown_problem(step: i64, quote: &str) -> Option<String> {
        let mut t = trace();
        let call = json!({"name": "cancel_order", "arguments": "{\"id\":\"#W2\"}"});
        let message = json!({"reasoning": "The order can't be cancelled.",
            "tool_calls": [{"function": call}]});
        let reply = json!({"request": {"messages": [{"content": "asks for a hidden refund(now)"}]},
            "response": {"choices": [{"message": message}],
                "error": {"message": "upstream returned 429"}}});
        let refused =
            json!({"name": "ship_order", "args": {"id": "#W2"}, "error": "not allowed here"});
        for (seq, kind, payload) in [
            (18, EventKind::ModelCall, reply),
            (19, EventKind::ToolCall, refused),
        ] {
            t.events.push(testkit::event(seq, Some("a"), kind, payload));
        }
        quote_problem(&t, step, quote)
    }

    /// A quote as the steps show it: our labels (`called`, `->`, `ERROR:`) around what was
    /// recorded.
    #[test]
    fn a_quote_as_the_step_is_shown_holds() {
        for (step, quote) in [
            (17, "called return_items({\"order\":\"#W1\"}) -> "),
            (10, "handed off to the next agent: Customer said:"),
            (18, "thought: The order can't be cancelled."),
            (18, "asks for cancel_order({\"id\":\"#W2\"})"),
            (18, "ERROR: {\"message\":\"upstream returned 429\"}"),
            (
                19,
                "called ship_order({\"id\":\"#W2\"}) -> ERROR: not allowed here",
            ),
            (19, "-> ERROR: not allowed here"),
        ] {
            assert_eq!(shown_problem(step, quote), None, "{quote}");
        }
    }

    /// What is wrong with the diagnosis "Refund" whose only quote is `quote`, from a step of
    /// `kind` with `payload`.
    fn alone(kind: EventKind, payload: Value, quote: &str) -> Vec<String> {
        let mut t = trace();
        t.events.push(testkit::event(20, Some("a"), kind, payload));
        let d = serde_json::from_value(json!({
            "branch": "b", "headline": "Refund", "cause": "c", "step": 20, "source": "agent",
            "confidence": "high", "evidence": [{"step": 20, "quote": quote}]}));
        problems(&d.unwrap(), &t)
    }

    /// No kind's name that the display adds makes a quote say more than its step records.
    #[test]
    fn the_displays_own_words_never_make_a_quote_evidence() {
        use EventKind::*;
        let nothing = json!({});
        for (kind, payload, quote) in [
            (Idle, json!({"ok": true}), "idle: {\"ok\":true}"),
            (Idle, json!({"id": "a1b2"}), "idle: {\"id\":\"a1b2\"}"),
            (
                Check,
                json!({"role": "judge"}),
                "check: {\"role\":\"judge\"}",
            ),
            (Wake, nothing.clone(), "wake: {}"),
            (AgentStart, nothing, "agent_start: {}"),
        ] {
            assert!(!alone(kind, payload, quote).is_empty(), "{quote}");
        }
    }

    /// Nor do parts of its labels, or what it writes for something that wasn't recorded.
    #[test]
    fn parts_of_labels_and_defaults_never_make_a_quote_evidence() {
        use EventKind::*;
        for (kind, payload, quote) in [
            (Finish, json!({"summary": "ok"}), "finished the run"),
            (Finish, json!({"summary": "ok"}), "finished the run: ok"),
            (
                Handoff,
                json!({"note": "ok"}),
                "handed off to the next agent",
            ),
            (Handoff, json!({"note": "ok"}), "to the next agent: ok"),
        ] {
            assert!(!alone(kind, payload, quote).is_empty(), "{quote}");
        }
    }

    /// Nor does a quote that starts or ends in the middle of one of the display's words.
    #[test]
    fn pieces_of_the_displays_words_never_make_a_quote_evidence() {
        use EventKind::*;
        let nothing = json!({});
        for (kind, payload, quote) in [
            (RunStart, nothing.clone(), "by , seed 0, scenario null"),
            (RunStart, nothing.clone(), "run of task  by"),
            (
                RunStart,
                nothing.clone(),
                "un of task  by , seed 0, scenario nul",
            ),
            (Handoff, json!({"note": "ok"}), "anded off to the next agen"),
            (
                ToolCall,
                json!({"name": "x", "args": {"ok": true}, "result": {"ok": true}}),
                "{\"ok\":true}) -> {\"ok\":true}",
            ),
            (ToolCall, nothing.clone(), "called ?(null) -> null"),
            (ModelCall, nothing, "model ?"),
            (ToolCall, json!({"name": "pay", "result": true}), "-> true"),
            (
                ToolCall,
                json!({"name": "x", "error": {"ok": false}}),
                "-> ERROR: {\"ok\":false}",
            ),
        ] {
            assert!(!alone(kind, payload, quote).is_empty(), "{quote}");
        }
    }

    /// A step shown by its kind's name and its record still gives real quotes.
    #[test]
    fn a_quote_with_a_kinds_name_holds_when_its_record_says_something() {
        let failed = json!({"passed": false, "why": "Refund missing for order"});
        let quote = "check: {\"passed\":false,\"why\":\"Refund missing for order\"}";
        assert_eq!(alone(EventKind::Check, failed, quote), Vec::<String>::new());
        let text = json!({"text": "Check the next task for the agent"});
        let quote = "thought: Check the next task for the agent";
        assert_eq!(
            alone(EventKind::Reasoning, text, quote),
            Vec::<String>::new()
        );
        // Lower case depends on the place in the word: a capital sigma at its end. `İ` is
        // longer in lower case, so the marks of what follows it would be off.
        let text = json!({"text": "İİ ΟΔΟΣ ΚΛΕΙΣΤΟΣ"});
        let quote = "thought: İİ ΟΔΟΣ ΚΛΕΙΣΤΟΣ";
        assert_eq!(
            alone(EventKind::Reasoning, text, quote),
            Vec::<String>::new()
        );
        // A whole call says which tool was called, also when all its arguments are ids.
        let call =
            json!({"name": "exchange_order_items", "args": {"order_id": "#W29"}, "result": 1});
        let quote = "called exchange_order_items({\"order_id\":\"#W29\"})";
        assert_eq!(
            alone(EventKind::ToolCall, call, quote),
            Vec::<String>::new()
        );
        let ended = json!({"summary": "Refunded the wrong order"});
        let quote = "finished the run: Refunded the wrong order";
        assert_eq!(alone(EventKind::Finish, ended, quote), Vec::<String>::new());
    }

    /// The labels alone, a step's number and agent, a model call's request and another step's
    /// text still prove nothing.
    #[test]
    fn what_only_the_display_adds_proves_nothing() {
        for (step, quote) in [
            (17, "[resolver] called"),
            (17, "#17 [resolver] called return_items"),
            (19, "called -> ERROR:"),
            (19, ") -> ERROR:"),
            (18, "asks for a hidden refund(now)"),
            (17, "called ship_order({\"id\":\"#W2\"})"),
        ] {
            assert!(shown_problem(step, quote).is_some(), "{quote}");
        }
    }

    #[test]
    fn a_quote_must_be_in_the_step_it_names() {
        assert_eq!(
            found(17, "{\"order\":\"#W1\"}"),
            [ONLY_IDS],
            "there as it is shown, but only an id"
        );
        assert_eq!(found(17, "[resolver] called").len(), 1, "only shown");
        assert!(found(17, "\"status\": \"return requested\"").is_empty());
        assert!(found(10, "customer said: \"exchange only\"").is_empty());
        assert_eq!(found(10, "return requested").len(), 1, "the wrong step");
        assert_eq!(found(17, "exchange requested").len(), 1, "made up");
        assert_eq!(found(99, "return requested").len(), 1, "no such step");
    }

    #[test]
    fn a_short_quote_proves_nothing() {
        assert!(found(17, "#W1")[0].contains("too short"));
    }

    /// A field's name alone is in nearly every step that calls a tool; with an id for a value
    /// it proves only the id, so it can't be the only evidence.
    #[test]
    fn a_single_word_or_an_id_alone_proves_nothing() {
        assert!(found(17, "\"result\"")[0].contains("single word"));
        assert_eq!(found(17, "\"order\":\"#W1\""), [ONLY_IDS]);
        for id in [
            "\"id\":\"toolu_01X\"",
            "order: #W1",
            "{\"a\": 1, \"b\": \"x7\"}",
        ] {
            assert!(only_an_id(id), "{id}");
        }
        for said in [
            "\"status\": \"return requested\"",
            "order SO-1001 ships late",
        ] {
            assert!(!only_an_id(said), "{said}");
        }
    }

    /// In a script written without spaces a few characters say something.
    #[test]
    fn length_and_words_are_counted_for_any_language() {
        assert_eq!(content("已经发货"), (8, 2));
        assert_eq!(content("order so-1001 已经发货"), (22, 5));
        assert_eq!(says_nothing("发货"), Some("is too short"));
        assert_eq!(says_nothing("ส่งของแล้ว"), None);
    }

    /// A quote in many of the run's steps isn't specific to the one it names: it may support
    /// only a claim about it.
    #[test]
    fn a_quote_in_many_steps_supports_only_a_claim_about_it() {
        let mut trace = trace();
        let call = json!({"name": "look", "result": "{\"status\": \"timed out\"}"});
        for seq in 20..24 {
            trace.events.push(testkit::event(
                seq,
                Some("a"),
                EventKind::ToolCall,
                call.clone(),
            ));
        }
        let quote = "\"status\": \"timed out\"";
        let counted = common(&trace, quote).unwrap();
        assert_eq!(counted.1, 6);
        let why = not_about("The order shipped late.", quote, counted).unwrap();
        assert!(
            why.contains("of the run's 6") && why.contains("about it"),
            "{why}"
        );
        assert_eq!(
            not_about("The lookup timed out each time.", quote, counted),
            None
        );
        assert_eq!(common(&trace, "return requested"), None);
    }

    /// Common quotes, each with a claim that only names its key and one about its values.
    const COMMON: [(&str, &str, &str); 7] = [
        (
            "\"error\": \"timed out\"",
            "The error came from a wrong order id.",
            "The lookup timed out each time.",
        ),
        (
            "\"status\": \"payment declined by bank\"",
            "The status of the order was wrong.",
            "The bank declined the payment.",
        ),
        (
            "{\"result\": \"connection refused\"}",
            "The lookup result was empty.",
            "Every connection was refused.",
        ),
        (
            "message: inventory service unavailable",
            "Its message was misleading.",
            "The inventory service was unavailable.",
        ),
        (
            "\"order_total\": \"refund rejected twice\"",
            "The order total was wrong.",
            "The refund was rejected twice.",
        ),
        (
            "request=\"quota exceeded for workspace\"",
            "The request was retried.",
            "The workspace's quota was exceeded.",
        ),
        (
            "\"error\": \"库存不足\"",
            "The error was wrong.",
            "库存不足 again.",
        ),
    ];

    /// A common quote supports a claim only through what its values say, most of their words:
    /// a key the claim happens to name is no link.
    #[test]
    fn a_common_quote_supports_only_a_claim_about_its_values() {
        let counted = (5, 6);
        for (quote, of_its_key, of_its_values) in COMMON {
            assert!(not_about(of_its_key, quote, counted).is_some(), "{quote}");
            assert_eq!(not_about(of_its_values, quote, counted), None, "{quote}");
        }
    }

    /// A value that is a word (a state, a truth, an error's name) says something; one with a
    /// digit or a `#`, or that looks random, is an id.
    #[test]
    fn only_a_value_that_looks_like_an_id_is_one() {
        for said in [
            "\"status\":\"failed\"",
            "\"refunded\":false",
            "\"error\":\"ConnectionRefused\"",
            "state: cancelled",
            "\"ok\": true, \"mode\": \"dry_run\"",
            "\"carrier\":\"DHL\"",
            "\"currency\":\"EUR\", \"paid\":\"no\"",
            "{\"reason\": \"duplicate\"}",
        ] {
            assert!(!only_an_id(said), "{said}");
        }
        for id in [
            "\"id\":\"toolu_01X\"",
            "order: #W1",
            "{\"a\": 1, \"b\": \"x7\"}",
            "\"sku\":\"A-1001\", \"qty\":2",
            "\"session\":\"q7ZpLxRkmWvTyhgfdsa\"",
            "ticket=#4411",
        ] {
            assert!(only_an_id(id), "{id}");
        }
        assert!(found(17, "\"status\": \"return requested\"").is_empty());
    }

    /// The problems of a diagnosis that claims `claim` with only `quote`, from a step that says
    /// it.
    fn claimed(claim: &str, quote: &str) -> Vec<String> {
        let call = json!({"name": "refund", "result": format!("{{{quote}}}")});
        let trace = Trace {
            branch: testkit::branch(BranchStatus::Failed),
            events: vec![testkit::event(17, Some("a"), EventKind::ToolCall, call)],
            ticket: None,
        };
        let d = serde_json::from_value(json!({
            "branch": "b", "headline": claim, "cause": "", "step": 17, "source": "agent",
            "confidence": "high", "evidence": [{"step": 17, "quote": quote}]}));
        problems(&d.unwrap(), &trace)
    }

    /// A lone yes, no, truth or nothing, or a lone `type` or `role`, is in nearly every result:
    /// alone it proves nothing of a claim that shares no word with its key.
    #[test]
    fn a_lone_yes_or_type_proves_nothing_alone() {
        for (claim, quote) in [
            ("Step 17 refunded the order twice.", "\"ok\": true"),
            ("The payment was declined.", "\"success\": false"),
            ("The lookup timed out.", "\"error\": null"),
            ("The ticket was closed too early.", "\"done\": \"yes\""),
            ("The agent called the refund tool.", "\"type\":\"function\""),
            ("The assistant promised a refund.", "\"role\":\"assistant\""),
        ] {
            assert_eq!(claimed(claim, quote), [ONLY_IDS], "{quote}");
        }
    }

    /// A state, a name, more than one field, or a yes or no whose key the claim names, still
    /// says something.
    #[test]
    fn a_word_or_a_named_yes_still_proves_a_claim() {
        for (claim, quote) in [
            ("The order was never refunded.", "\"refunded\": false"),
            ("The refund never happened.", "\"refunded\": false"),
            ("The item was out of stock.", "\"in_stock\": false"),
            ("The lookup broke.", "\"status\":\"failed\""),
            ("It asked for a return.", "\"name\":\"return_items\""),
            (
                "It only pretended to run.",
                "\"ok\": true, \"mode\": \"dry_run\"",
            ),
        ] {
            assert!(claimed(claim, quote).is_empty(), "{quote}");
        }
    }

    #[test]
    fn what_a_call_was_sent_is_not_what_the_step_says() {
        assert_eq!(found(17, "hidden words here").len(), 1);
    }
}
