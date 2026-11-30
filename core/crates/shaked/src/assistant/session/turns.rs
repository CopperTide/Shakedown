//! Changes to the answer under way, in what the model is sent: closing its tool loop when
//! another model takes over, and leaving out results its last call can't pay to read.
//!
//! With thinking on, Claude's API wants a tool loop to go on with the thinking that started it
//! (the assistant turns since the last plain user turn). Only the model that made that
//! thinking can be sent it, so a model that takes over in the middle of a loop gets the loop's
//! calls and results as words: then no `tool_use` is open, and it starts a turn of its own.
//! The words, ids, inputs and results all stay.

use std::collections::HashMap;

use serde_json::{json, Value};

/// Writes the calls and results of the open turn (after the last user turn that is only
/// words) as words.
pub(super) fn close_open_turn(messages: &mut [Value]) {
    let start = open_turn(messages);
    let mut names = HashMap::new();
    for message in &mut messages[start..] {
        let Some(blocks) = message["content"].as_array_mut() else {
            continue;
        };
        for block in blocks.iter_mut() {
            if let Some(words) = as_words(block, &mut names) {
                *block = json!({"type": "text", "text": words});
            }
        }
    }
}

/// Where the open turn starts: after the last user turn that holds no result and doesn't
/// follow another user turn (the API joins those into one).
fn open_turn(messages: &[Value]) -> usize {
    let plain = |i: usize| {
        let m = &messages[i];
        let blocks = m["content"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        let results = blocks.iter().any(|b| b["type"] == "tool_result");
        let joined = i > 0 && messages[i - 1]["role"] == "user";
        m["role"] == "user" && !results && !joined
    };
    (0..messages.len())
        .rev()
        .find(|i| plain(*i))
        .map_or(0, |i| i + 1)
}

/// A call or a result as words; `None` for any other block.
fn as_words(block: &Value, names: &mut HashMap<String, String>) -> Option<String> {
    let id = |key: &str| block[key].as_str().unwrap_or_default().to_string();
    match block["type"].as_str()? {
        "tool_use" => {
            let name = block["name"].as_str().unwrap_or_default().to_string();
            names.insert(id("id"), name.clone());
            Some(format!(
                "[I called {name} ({}) with {}]",
                id("id"),
                block["input"]
            ))
        }
        "tool_result" => {
            let name = names.get(&id("tool_use_id")).cloned().unwrap_or_default();
            let content = match &block["content"] {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            let how = match block["is_error"] == true {
                true => "failed",
                false => "answered",
            };
            Some(format!("[{name} ({}) {how}: {content}]", id("tool_use_id")))
        }
        _ => None,
    }
}

/// Puts `text` in place of each result of the last turn, if it is the results of a step; true
/// when it changed any.
pub(super) fn leave_out_results(messages: &mut [Value], text: &str) -> bool {
    let last = messages.last_mut().filter(|m| m["role"] == "user");
    let blocks = last.and_then(|m| m["content"].as_array_mut());
    let mut changed = false;
    for result in (blocks.into_iter().flatten()).filter(|b| b["type"] == "tool_result") {
        changed |= result["content"] != text;
        result["content"] = json!(text);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(role: &str, blocks: Value) -> Value {
        json!({"role": role, "content": blocks})
    }

    fn words(text: &str) -> Value {
        json!([{"type": "text", "text": text}])
    }

    /// A loop of one call and its result.
    fn a_loop(id: &str, name: &str, result: Value) -> [Value; 2] {
        let call = json!({"type": "tool_use", "id": id, "name": name, "input": {"id": "b1"}});
        let mut result = result;
        result["type"] = json!("tool_result");
        result["tool_use_id"] = json!(id);
        [
            turn("assistant", json!([call])),
            turn("user", json!([result])),
        ]
    }

    /// The question before stays as it is; the loop after it becomes words, ids and all.
    #[test]
    fn an_open_loop_becomes_words() {
        let [old_call, old_result] = a_loop("a", "old", json!({"content": "x"}));
        let failed = json!({"content": "step 3 failed", "is_error": true});
        let [call, result] = a_loop("t1", "runs_steps", failed);
        let mut messages = vec![
            turn("user", words("Earlier")),
            old_call,
            old_result,
            turn("assistant", words("Done before.")),
            turn("user", words("Why?")),
            call,
            result,
            turn("user", words("This is your last call.")),
        ];
        let before = messages[..5].to_vec();
        close_open_turn(&mut messages);
        assert_eq!(messages[..5], before[..], "earlier turns stay");
        let all = json!(messages[5..]).to_string();
        assert!(
            !all.contains("tool_use") && !all.contains("tool_result"),
            "{all}"
        );
        assert_eq!(
            messages[5]["content"][0]["text"],
            r#"[I called runs_steps (t1) with {"id":"b1"}]"#
        );
        assert_eq!(
            messages[6]["content"][0]["text"],
            "[runs_steps (t1) failed: step 3 failed]"
        );
        assert_eq!(messages[7], turn("user", words("This is your last call.")));
    }

    /// Between questions nothing is open, and nothing changes.
    #[test]
    fn a_closed_conversation_stays_as_it_is() {
        let mut messages = vec![
            turn("user", words("Why?")),
            turn("assistant", words("Because.")),
            turn("user", words("And then?")),
        ];
        let before = messages.clone();
        close_open_turn(&mut messages);
        assert_eq!(messages, before);
    }

    #[test]
    fn results_are_left_out_only_in_a_turn_of_results() {
        let mut messages = vec![turn(
            "user",
            json!([{"type": "tool_result", "tool_use_id": "t", "content": "long"}]),
        )];
        assert!(leave_out_results(&mut messages, "left out"));
        assert_eq!(messages[0]["content"][0]["content"], "left out");
        assert!(!leave_out_results(&mut messages, "left out"), "once");
        let mut question = vec![turn("user", words("Why?"))];
        assert!(!leave_out_results(&mut question, "left out"));
    }
}
