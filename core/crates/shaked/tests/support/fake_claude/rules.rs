//! The rules of Claude's Messages API that this repo states, which [`check`] holds a request to.
//! Each error names the rule, and where the repo states it.

use std::collections::HashMap;

use axum::http::HeaderMap;
use serde_json::{json, Value};

use super::Issued;

/// A turn once the turns of one role that follow each other are joined, as the API joins them
/// (`assistant/session/turns.rs`).
struct Turn<'a> {
    role: &'a str,
    blocks: Vec<&'a Value>,
}

/// What a request's thinking is bound to besides the turns before it: its instructions and
/// tools (`providers/anthropic/request.rs`, `Session::use_frame`).
pub(super) fn frame(body: &Value) -> String {
    let system = body["system"].as_array().into_iter().flatten();
    let texts: Vec<&Value> = system.map(|b| &b["text"]).collect();
    json!([texts, body["tools"]]).to_string()
}

/// Why the API would refuse `body`, if it would.
pub(super) fn check(
    headers: &HeaderMap,
    body: &Value,
    issued: &HashMap<String, Issued>,
) -> Result<(), String> {
    keyed(headers)?;
    let turns = joined(body)?;
    alternate(&turns)?;
    for turn in &turns {
        turn.blocks.iter().try_for_each(|b| known(turn.role, b))?;
    }
    thinking_unchanged(body, &turns, issued)?;
    calls_answered(&turns)?;
    loop_starts_thinking(body, &turns)
}

/// Every request has the key and the API version (`providers/anthropic.rs`).
fn keyed(headers: &HeaderMap) -> Result<(), String> {
    for name in ["x-api-key", "anthropic-version"] {
        if !headers.contains_key(name) {
            return Err(format!("header: the request has no {name}"));
        }
    }
    Ok(())
}

/// The turns, joined. A turn left without blocks is refused (`Session::forget_thinking` drops
/// one); content as a plain string is valid, but Shakedown never sends it, so this fake doesn't
/// take it.
fn joined(body: &Value) -> Result<Vec<Turn<'_>>, String> {
    let messages = body["messages"].as_array().filter(|m| !m.is_empty());
    let messages = messages.ok_or("messages: there are none")?;
    let mut turns: Vec<Turn> = vec![];
    for (i, m) in messages.iter().enumerate() {
        let role = m["role"]
            .as_str()
            .filter(|r| ["user", "assistant"].contains(r));
        let role = role.ok_or(format!("roles: turn {i} is neither user nor assistant"))?;
        let blocks = m["content"].as_array().filter(|b| !b.is_empty());
        let blocks = blocks.ok_or(format!("empty turn: turn {i} has no blocks"))?;
        match turns.last_mut().filter(|t| t.role == role) {
            Some(last) => last.blocks.extend(blocks),
            None => turns.push(Turn {
                role,
                blocks: blocks.iter().collect(),
            }),
        }
    }
    Ok(turns)
}

/// Joined, the turns alternate: they start with the person's, and end with it too, since
/// current models refuse a prefilled answer (`assistant/llm/anthropic.rs`).
fn alternate(turns: &[Turn]) -> Result<(), String> {
    if turns[0].role != "user" {
        return Err("roles: the first turn must be the user's".into());
    }
    match turns.last().unwrap().role {
        "user" => Ok(()),
        _ => Err("prefill: the last turn is the assistant's, which current models refuse".into()),
    }
}

/// A block of a type the API knows, in a turn of a role that may hold it; text never empty
/// (`assistant/llm/anthropic.rs`, `providers/anthropic/request.rs`).
fn known(role: &str, block: &Value) -> Result<(), String> {
    let kind = block["type"].as_str().unwrap_or_default();
    match (role, kind) {
        (_, "text") => match block["text"].as_str().is_some_and(|t| !t.trim().is_empty()) {
            true => Ok(()),
            false => Err(format!("empty text: a {role} turn has an empty text block")),
        },
        ("assistant", "tool_use") if block["input"].is_object() && block["id"].is_string() => {
            Ok(())
        }
        ("assistant", "thinking" | "redacted_thinking") | ("user", "tool_result") => Ok(()),
        (_, "tool_use" | "thinking" | "redacted_thinking" | "tool_result") => Err(format!(
            "block: a {kind} block in a {role} turn, or without its fields"
        )),
        _ => Err(format!("block: unknown block type {kind:?}")),
    }
}

/// Each thinking block goes back exactly as it came, to the model that made it, under the
/// instructions and tools it was made under (`Session::use_model`, `Session::use_frame`).
fn thinking_unchanged(
    body: &Value,
    turns: &[Turn],
    issued: &HashMap<String, Issued>,
) -> Result<(), String> {
    let model = body["model"].as_str().unwrap_or_default();
    let thinking =
        |b: &&&Value| matches!(b["type"].as_str(), Some("thinking" | "redacted_thinking"));
    for block in turns.iter().flat_map(|t| t.blocks.iter().filter(thinking)) {
        let signature = block["signature"].as_str().unwrap_or_default();
        let was = issued.get(signature);
        let was = was.ok_or(format!(
            "thinking: a signature this API never gave: {block}"
        ))?;
        if **block != was.block {
            return Err(format!("thinking: a block was changed: {block}"));
        }
        if was.model != model {
            return Err(format!(
                "thinking: {}'s thinking sent to {model}",
                was.model
            ));
        }
        if was.frame != frame(body) {
            return Err("thinking: sent under other instructions or tools than it was made".into());
        }
    }
    Ok(())
}

/// The values at `key` of the blocks of `kind` in `turn`.
fn ids<'a>(turn: Option<&'a Turn>, kind: &str, key: &str) -> Vec<&'a str> {
    let blocks = turn.into_iter().flat_map(|t| t.blocks.iter());
    let of_kind = blocks.filter(|b| b["type"] == kind);
    of_kind.filter_map(|b| b[key].as_str()).collect()
}

/// Each call has its result in the next turn, and each result answers a call of the turn
/// before (`Session::close_open_calls`, `providers/anthropic/request.rs`).
fn calls_answered(turns: &[Turn]) -> Result<(), String> {
    for (i, turn) in turns.iter().enumerate() {
        let (before, after) = (
            i.checked_sub(1).and_then(|b| turns.get(b)),
            turns.get(i + 1),
        );
        for call in ids(Some(turn), "tool_use", "id") {
            if !ids(after, "tool_result", "tool_use_id").contains(&call) {
                return Err(format!(
                    "results: tool_use {call} has no tool_result in the next turn"
                ));
            }
        }
        for result in ids(Some(turn), "tool_result", "tool_use_id") {
            if !ids(before, "tool_use", "id").contains(&result) {
                return Err(format!(
                    "results: tool_result {result} answers no call of the turn before"
                ));
            }
        }
    }
    Ok(())
}

/// With thinking on, a tool loop that is still open (the last turn holds results) goes on
/// with the thinking that started it: the loop's first assistant turn, after the last user turn
/// without results, starts with a thinking block (`assistant/session/turns.rs`).
fn loop_starts_thinking(body: &Value, turns: &[Turn]) -> Result<(), String> {
    let on = !body["thinking"].is_null() && body["thinking"]["type"] != "disabled";
    if !on || ids(turns.last(), "tool_result", "tool_use_id").is_empty() {
        return Ok(());
    }
    let plain =
        |t: &Turn| t.role == "user" && ids(Some(t), "tool_result", "tool_use_id").is_empty();
    let start = turns.iter().rposition(plain).map_or(0, |at| at + 1);
    let first = turns.get(start).and_then(|t| t.blocks.first());
    match first.and_then(|b| b["type"].as_str()) {
        Some("thinking" | "redacted_thinking") => Ok(()),
        _ => Err("thinking: an open tool loop must start with its thinking".into()),
    }
}
