//! A diagnosis: where a run went wrong, and the evidence for it.
//!
//! What can be checked is checked in code: the steps exist, and each quote is in the step it
//! names. Whether the steps really are the cause can't be, and nothing here claims it. A
//! diagnosis with evidence that isn't there goes back to the model, which can read the steps
//! again; it is never shown.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::spec as tool;
use crate::{model::Event, ops::OpCtx, trace::Trace};

pub const DIAGNOSIS: &str = "report_diagnosis";

/// Shorter quotes are found nearly anywhere, so they prove nothing.
const MIN_QUOTE: usize = 8;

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
    }
    Ok(out)
}

fn problems(d: &Diagnosis, trace: &Trace) -> Vec<String> {
    let mut out = vec![];
    if trace.step(d.step).is_none() {
        out.push(format!("there is no step {}", d.step));
    }
    if d.evidence.is_empty() {
        out.push("there is no evidence".into());
    }
    let wrong = d.evidence.iter();
    out.extend(wrong.filter_map(|e| quote_problem(trace, e.step, &e.quote)));
    out
}

/// What is wrong with `quote` as evidence from step `step` of `trace`, if anything: the step
/// must exist and record the quote, which must be long enough to prove something.
pub(super) fn quote_problem(trace: &Trace, step: i64, quote: &str) -> Option<String> {
    let plain_quote = plain(quote);
    match trace.step(step) {
        None => Some(format!("there is no step {step}")),
        Some(_) if plain_quote.chars().count() < MIN_QUOTE => {
            Some(format!("the quote from step {step} is too short"))
        }
        Some(event) if !holds(event, &plain_quote) => {
            Some(format!("step {step} doesn't contain {quote:?}"))
        }
        Some(_) => None,
    }
}

/// True when `quote` (plain) is in something the step recorded: a text, or a value as JSON, as
/// the steps show it. Words that only the display adds, such as who called, prove nothing.
fn holds(step: &Event, quote: &str) -> bool {
    in_a_value(&step.payload, quote)
}

fn in_a_value(v: &Value, quote: &str) -> bool {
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
fn plain(text: &str) -> String {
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

    #[test]
    fn a_quote_must_be_in_the_step_it_names() {
        assert!(
            found(17, "{\"order\":\"#W1\"}").is_empty(),
            "as it is shown"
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

    #[test]
    fn what_a_call_was_sent_is_not_what_the_step_says() {
        assert_eq!(found(17, "hidden words here").len(), 1);
    }
}
