//! One step of a record as text: `#<seq> [<agent>] <what happened>`.
//!
//! Calls are read field by field, not as their typed payloads: those read a payload that lacks
//! one field as all defaults, and a call shown as `called (null) -> null` would be believed.

use serde_json::Value;

use crate::{
    model::*,
    text::{cut, cut_json},
};

/// How much of a step to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    /// A line or two: long texts and values cut short.
    Brief,
    /// What a careful reader needs: only very long values cut.
    Full,
    /// Everything but the request of a model call, which repeats the conversation so far.
    Whole,
}

impl Detail {
    /// The bytes of a value (arguments, a result) and of a text (reasoning, a note) it keeps.
    fn caps(self) -> (usize, usize) {
        match self {
            Detail::Brief => (240, 400),
            Detail::Full => (2_500, 4_000),
            Detail::Whole => (usize::MAX, usize::MAX),
        }
    }
}

/// The step as text.
pub fn render(e: &Event, detail: Detail) -> String {
    let who = e.agent.as_deref().unwrap_or("world");
    format!("#{} [{who}] {}", e.seq, what(e, detail, str::to_string))
}

/// The whole step as [`render`] shows it, without its number and who did it: each character,
/// and whether the step recorded it. The others are ours: labels, the kind's name, the model a
/// call went to, and what is written for something that wasn't recorded (`the next agent`).
pub fn shown(e: &Event) -> Vec<(char, bool)> {
    let mut recorded = false;
    let mut out = vec![];
    for c in what(e, Detail::Whole, marked).chars() {
        match c {
            START => recorded = true,
            END => recorded = false,
            c => out.push((c, recorded)),
        }
    }
    out
}

/// Around what a step recorded, in [`shown`].
const START: char = '\u{1}';
const END: char = '\u{2}';

fn marked(recorded: &str) -> String {
    format!("{START}{}{END}", recorded.replace([START, END], ""))
}

/// Writes a part of the text that the step recorded: as it is, or [`marked`].
type Recorded = fn(&str) -> String;

fn what(e: &Event, detail: Detail, rec: Recorded) -> String {
    let (value, text) = detail.caps();
    let long = |key: &str| rec(&cut(e.payload[key].as_str().unwrap_or_default(), text));
    let to = match e.payload["to"].as_str() {
        Some(to) => rec(to),
        None => "the next agent".into(),
    };
    match e.kind {
        EventKind::ToolCall => tool_call(e, value, rec),
        EventKind::ModelCall => model_call(e, value, text, rec),
        EventKind::Reasoning => format!("thought: {}", long("text")),
        EventKind::Handoff => format!("handed off to {to}: {}", long("note")),
        EventKind::Message => format!("message to {to}: {}", long("text")),
        EventKind::Delegation => format!("delegated to {to}: {}", long("task")),
        EventKind::Report => format!("reported to {to}: {}", long("text")),
        EventKind::Finish => format!("finished the run: {}", long("summary")),
        EventKind::RunStart => run_start(e, value, rec),
        other => format!("{}: {}", other.as_str(), json(&e.payload, value, rec)),
    }
}

/// A value the step recorded; `null` is ours, also for one it doesn't have.
fn json(v: &Value, max: usize, rec: Recorded) -> String {
    match v {
        Value::Null => "null".into(),
        v => rec(&cut_json(v, max)),
    }
}

fn named(name: &Value, rec: Recorded) -> String {
    name.as_str().map_or("?".into(), rec)
}

/// A call's arguments and what came back: its result, or why it was refused or failed.
fn tool_call(e: &Event, max: usize, rec: Recorded) -> String {
    let call = &e.payload;
    let outcome = match &call["error"] {
        Value::Null => json(&call["result"], max, rec),
        why => format!("ERROR: {}", json(why, max, rec)),
    };
    let args = json(&call["args"], max, rec);
    format!("called {}({args}) -> {outcome}", named(&call["name"], rec))
}

/// What the model said in a call, and the tools it asked for. Its request is left out: it
/// repeats the conversation, whose parts are steps of their own.
fn model_call(e: &Event, value: usize, text: usize, rec: Recorded) -> String {
    let (request, response) = (&e.payload["request"], &e.payload["response"]);
    let message = &response["choices"][0]["message"];
    // Ours, though it comes from the request: without marks, which could begin a recorded part.
    let model = request["model"].as_str().unwrap_or("?");
    let mut out = format!("model {}", model.replace([START, END], ""));
    let thought = message["reasoning"]
        .as_str()
        .or(message["reasoning_content"].as_str());
    for (label, said) in [("thought", thought), ("said", message["content"].as_str())] {
        if let Some(said) = said.filter(|s| !s.trim().is_empty()) {
            out.push_str(&format!("\n  {label}: {}", rec(&cut(said, text))));
        }
    }
    for call in message["tool_calls"].as_array().into_iter().flatten() {
        let f = &call["function"];
        let (name, args) = (named(&f["name"], rec), json(&f["arguments"], value, rec));
        out.push_str(&format!("\n  asks for {name}({args})"));
    }
    if let Some(error) = response.get("error").filter(|e| !e.is_null()) {
        out.push_str(&format!("\n  ERROR: {}", json(error, value, rec)));
    }
    out
}

/// What the run is of; the team's prompts and the world's tool list are left to the overview.
fn run_start(e: &Event, max: usize, rec: Recorded) -> String {
    let start: RunStartPayload = e.decode().unwrap_or_default();
    let team = rec(&start.team.map(|t| t.name).unwrap_or_default());
    let scenario = start.scenario.unwrap_or(Value::Null);
    format!(
        "run of task {} by {team}, seed {}, scenario {}",
        rec(&start.task_id.unwrap_or_default()),
        start.seed,
        json(&scenario, max, rec)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::event;
    use serde_json::json;

    #[test]
    fn a_failed_call_shows_its_error_not_its_result() {
        let payload = json!({"name": "ship", "args": {"id": 1}, "error": "not allowed"});
        let e = event(17, Some("resolver"), EventKind::ToolCall, payload);
        assert_eq!(
            render(&e, Detail::Brief),
            "#17 [resolver] called ship({\"id\":1}) -> ERROR: not allowed"
        );
    }

    /// The recorded and our own parts of a step's text, with `|` between them.
    fn parts(kind: EventKind, payload: Value) -> (String, String) {
        let all = shown(&event(1, Some("a"), kind, payload));
        let only = |recorded: bool| -> String {
            all.iter()
                .map(|(c, r)| if *r == recorded { *c } else { '|' })
                .collect()
        };
        (only(true), only(false))
    }

    /// Every kind of step: what it recorded is marked, all the rest isn't. The text is the one
    /// that the steps show.
    #[test]
    fn what_a_step_recorded_is_marked_and_nothing_else() {
        let full = json!({"name": "NNN", "args": "NNN", "result": "NNN", "to": "NNN", "note": "NNN",
            "text": "NNN", "task": "NNN", "summary": "NNN"});
        for kind in EventKind::ALL {
            let e = event(1, Some("a"), *kind, full.clone());
            let text: String = shown(&e).into_iter().map(|(c, _)| c).collect();
            assert_eq!(format!("#1 [a] {text}"), render(&e, Detail::Whole));
            let (recorded, ours) = parts(*kind, full.clone());
            assert!(!ours.contains("NNN"), "{ours}");
            assert!(
                *kind == EventKind::ModelCall
                    || *kind == EventKind::RunStart
                    || recorded.contains("NNN"),
                "{kind:?}"
            );
            let (recorded, _) = parts(*kind, json!({}));
            let words = recorded.trim_matches(['|', '{', '}']);
            assert_eq!(words, "", "{kind:?} recorded nothing");
        }
    }

    #[test]
    fn a_model_calls_model_is_ours_and_its_words_are_recorded() {
        let message = json!({"reasoning": "RRR", "content": "CCC",
            "tool_calls": [{"function": {"name": "TTT", "arguments": "AAA"}}]});
        let call = json!({"request": {"model": "MMM"},
            "response": {"choices": [{"message": message}], "error": "EEE"}});
        let (recorded, ours) = parts(EventKind::ModelCall, call);
        for said in ["RRR", "CCC", "TTT", "AAA", "EEE"] {
            assert!(recorded.contains(said) && !ours.contains(said), "{said}");
        }
        assert!(ours.contains("MMM") && !recorded.contains("MMM"));
        // Nor can a mark in the model's name, which comes from the request.
        let call = json!({"request": {"model": "M\u{1}MM"}});
        assert_eq!(parts(EventKind::ModelCall, call).1, "model MMM");
        // A mark in a recorded text can't end its part, or start one in ours.
        let (recorded, ours) = parts(EventKind::Reasoning, json!({"text": "a\u{2}b\u{1}c"}));
        assert!(recorded.ends_with("abc") && ours.ends_with("|||"));
    }

    /// A cut value says how much is missing; the whole step has it all.
    #[test]
    fn long_values_are_cut_and_say_so() {
        let payload = json!({"name": "read", "args": {}, "result": "x".repeat(9_000)});
        let e = event(2, Some("a"), EventKind::ToolCall, payload);
        assert!(render(&e, Detail::Brief).contains("more bytes]"));
        assert!(render(&e, Detail::Brief).len() < render(&e, Detail::Full).len());
        assert!(render(&e, Detail::Whole).ends_with(&"x".repeat(9_000)));
    }

    #[test]
    fn a_model_call_shows_its_reasoning_not_its_request() {
        let payload = json!({
            "request": {"model": "m", "messages": [{"role": "user", "content": "SECRET HISTORY"}]},
            "response": {"choices": [{"message": {"reasoning": "Refund first.", "content": "Ok.",
                "tool_calls": [{"function": {"name": "refund", "arguments": "{}"}}]}}]}});
        let text = render(
            &event(4, Some("a"), EventKind::ModelCall, payload),
            Detail::Whole,
        );
        assert!(text.contains("thought: Refund first."), "{text}");
        assert!(text.contains("said: Ok.") && text.contains("asks for refund({})"));
        assert!(!text.contains("SECRET HISTORY"));
    }
}
