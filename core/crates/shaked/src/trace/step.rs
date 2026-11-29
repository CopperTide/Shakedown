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
    format!("#{} [{who}] {}", e.seq, what(e, detail))
}

fn what(e: &Event, detail: Detail) -> String {
    let (value, text) = detail.caps();
    let long = |key: &str| cut(e.payload[key].as_str().unwrap_or_default(), text);
    let to = e.payload["to"].as_str().unwrap_or("the next agent");
    match e.kind {
        EventKind::ToolCall => tool_call(e, value),
        EventKind::ModelCall => model_call(e, value, text),
        EventKind::Reasoning => format!("thought: {}", long("text")),
        EventKind::Handoff => format!("handed off to {to}: {}", long("note")),
        EventKind::Message => format!("message to {to}: {}", long("text")),
        EventKind::Delegation => format!("delegated to {to}: {}", long("task")),
        EventKind::Report => format!("reported to {to}: {}", long("text")),
        EventKind::Finish => format!("finished the run: {}", long("summary")),
        EventKind::RunStart => run_start(e, value),
        other => format!("{}: {}", other.as_str(), cut_json(&e.payload, value)),
    }
}

/// A call's arguments and what came back: its result, or why it was refused or failed.
fn tool_call(e: &Event, max: usize) -> String {
    let call = &e.payload;
    let outcome = match &call["error"] {
        Value::Null => cut_json(&call["result"], max),
        why => format!("ERROR: {}", cut_json(why, max)),
    };
    let (name, args) = (call["name"].as_str(), cut_json(&call["args"], max));
    format!("called {}({args}) -> {outcome}", name.unwrap_or("?"))
}

/// What the model said in a call, and the tools it asked for. Its request is left out: it
/// repeats the conversation, whose parts are steps of their own.
fn model_call(e: &Event, value: usize, text: usize) -> String {
    let (request, response) = (&e.payload["request"], &e.payload["response"]);
    let message = &response["choices"][0]["message"];
    let mut out = format!("model {}", request["model"].as_str().unwrap_or("?"));
    let thought = message["reasoning"]
        .as_str()
        .or(message["reasoning_content"].as_str());
    for (label, said) in [("thought", thought), ("said", message["content"].as_str())] {
        if let Some(said) = said.filter(|s| !s.trim().is_empty()) {
            out.push_str(&format!("\n  {label}: {}", cut(said, text)));
        }
    }
    for call in message["tool_calls"].as_array().into_iter().flatten() {
        let f = &call["function"];
        let (name, args) = (f["name"].as_str().unwrap_or("?"), &f["arguments"]);
        out.push_str(&format!("\n  asks for {name}({})", cut_json(args, value)));
    }
    if let Some(error) = response.get("error").filter(|e| !e.is_null()) {
        out.push_str(&format!("\n  ERROR: {}", cut_json(error, value)));
    }
    out
}

/// What the run is of; the team's prompts and the world's tool list are left to the overview.
fn run_start(e: &Event, max: usize) -> String {
    let start: RunStartPayload = e.decode().unwrap_or_default();
    let team = start.team.map(|t| t.name).unwrap_or_default();
    let scenario = start.scenario.unwrap_or(Value::Null);
    format!(
        "run of task {} by {team}, seed {}, scenario {}",
        start.task_id.unwrap_or_default(),
        start.seed,
        cut_json(&scenario, max)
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
