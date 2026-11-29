//! The Claude API's Messages stream.
//!
//! The request is laid out for its prompt cache, which matches an exact prefix in the order
//! tools, system, messages. One breakpoint after the system prompt covers the tools too; two more
//! follow the conversation, on its last two user turns, so each call reads what the one before it
//! wrote. Nothing that changes between calls may come before them.

use serde_json::{json, Value};

use super::{opened, sse, tool_use, Call, Delta, Failure, Reply, Stop, Usage};

/// How many of the conversation's latest user turns carry a breakpoint. Two, because a lookup
/// only goes back so many blocks and one step can add many tool results.
const TURN_BREAKPOINTS: usize = 2;

pub(super) async fn stream(
    http: &reqwest::Client,
    call: &Call<'_>,
    on: &mut (dyn FnMut(Delta) + Send),
) -> Result<Reply, Failure> {
    let request = call.model.provider.raw_post(http, "messages");
    let response = opened(request.json(&body(call))).await?;
    let mut answer = Answer::default();
    sse::each(response, |event| answer.take(event, on)).await?;
    answer.finish()
}

/// The request. `tool_choice`, `temperature` and prefilled turns are left out: current models
/// refuse them.
fn body(call: &Call<'_>) -> Value {
    let mut system = json!({"type": "text", "text": call.system});
    let mut messages = call.messages.to_vec();
    if call.cache {
        system["cache_control"] = ephemeral();
        mark_turns(&mut messages);
    }
    let mut out = json!({
        "model": call.model.name,
        "max_tokens": call.max_tokens,
        "system": [system],
        "messages": messages,
        "stream": true,
        "thinking": {"type": "adaptive", "display": "summarized"},
        "output_config": {"effort": call.model.effort},
    });
    if !call.tools.is_empty() {
        out["tools"] = json!(call.tools);
    }
    if let Some(schema) = call.schema {
        out["output_config"]["format"] = json!({"type": "json_schema", "schema": schema});
    }
    out
}

fn ephemeral() -> Value {
    json!({"type": "ephemeral"})
}

/// Puts a breakpoint on the last block of each of the latest user turns.
fn mark_turns(messages: &mut [Value]) {
    let users = messages.iter_mut().rev().filter(|m| m["role"] == "user");
    for turn in users.take(TURN_BREAKPOINTS) {
        let blocks = turn["content"].as_array_mut();
        if let Some(Value::Object(last)) = blocks.and_then(|b| b.last_mut()) {
            last.insert("cache_control".into(), ephemeral());
        }
    }
}

/// A content block while it streams in: the block, and a tool call's input so far.
struct Open {
    block: Value,
    input: String,
}

/// The answer built from the stream's events.
#[derive(Default)]
struct Answer {
    blocks: Vec<Open>,
    stop: Option<Stop>,
    usage: Usage,
    ended: bool,
}

impl Answer {
    /// Takes one event; false once the message is whole.
    fn take(&mut self, event: &Value, on: &mut (dyn FnMut(Delta) + Send)) -> Result<bool, Failure> {
        match event["type"].as_str() {
            Some("message_start") => self.usage.read_claude(&event["message"]["usage"]),
            Some("content_block_start") => self.blocks.push(Open {
                block: event["content_block"].clone(),
                input: String::new(),
            }),
            Some("content_block_delta") => self.grow(&event["delta"], on),
            Some("message_delta") => {
                self.usage.read_claude(&event["usage"]);
                self.stop = event["delta"]["stop_reason"].as_str().map(stop);
            }
            Some("message_stop") => self.ended = true,
            Some("error") => return Err(broken(&event["error"])),
            _ => {}
        }
        Ok(!self.ended)
    }

    /// Adds a delta to the block that is streaming (blocks stream one after another).
    fn grow(&mut self, delta: &Value, on: &mut (dyn FnMut(Delta) + Send)) {
        let Some(open) = self.blocks.last_mut() else {
            return;
        };
        let piece = |key: &str| delta[key].as_str().unwrap_or_default();
        match delta["type"].as_str() {
            Some("text_delta") => {
                append(&mut open.block, "text", piece("text"));
                on(Delta::Text(piece("text").into()));
            }
            Some("thinking_delta") => {
                append(&mut open.block, "thinking", piece("thinking"));
                on(Delta::Thinking(piece("thinking").into()));
            }
            Some("signature_delta") => append(&mut open.block, "signature", piece("signature")),
            Some("input_json_delta") => open.input.push_str(piece("partial_json")),
            _ => {}
        }
    }

    fn finish(self) -> Result<Reply, Failure> {
        let (Some(stop), true) = (self.stop, self.ended) else {
            return Err(Failure::passing("The model's answer was cut off."));
        };
        let blocks = self.blocks.into_iter().map(whole);
        Ok(Reply {
            // The API refuses an empty text block when it is sent back.
            blocks: blocks.filter(|b| !is_empty_text(b)).collect(),
            stop,
            usage: self.usage,
        })
    }
}

fn append(block: &mut Value, key: &str, piece: &str) {
    let so_far = block[key].as_str().unwrap_or_default();
    block[key] = json!(format!("{so_far}{piece}"));
}

fn whole(open: Open) -> Value {
    let b = &open.block;
    match (b["type"].as_str(), b["id"].as_str(), b["name"].as_str()) {
        (Some("tool_use"), Some(id), Some(name)) => tool_use(id, name, &open.input),
        _ => open.block,
    }
}

fn is_empty_text(block: &Value) -> bool {
    block["type"] == "text" && block["text"].as_str().is_none_or(|t| t.trim().is_empty())
}

fn stop(reason: &str) -> Stop {
    match reason {
        "tool_use" => Stop::Tools,
        "max_tokens" | "model_context_window_exceeded" => Stop::Length,
        "refusal" => Stop::Refused,
        _ => Stop::End,
    }
}

/// An error in the middle of a stream.
fn broken(error: &Value) -> Failure {
    let kind = error["type"].as_str().unwrap_or_default();
    match kind {
        "overloaded_error" => Failure::passing("The model is overloaded. Try again in a moment."),
        "rate_limit_error" | "api_error" | "timeout_error" => {
            Failure::passing("The model provider had a problem. Try again in a moment.")
        }
        _ => {
            let said = error["message"].as_str().unwrap_or("no reason given");
            let said = crate::text::one_line(said, 300);
            Failure::fatal(format!("The model stopped with an error: {said}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Model;
    use super::*;
    use crate::providers::ProviderConfig;

    fn claude() -> Model {
        Model {
            provider: ProviderConfig::default()
                .resolve(Some("anthropic"))
                .unwrap(),
            name: "claude-opus-5-5".into(),
            effort: "medium",
            hosts: &[],
        }
    }

    fn user(text: &str) -> Value {
        json!({"role": "user", "content": [{"type": "text", "text": text}]})
    }

    fn said(text: &str) -> Value {
        json!({"role": "assistant", "content": [{"type": "text", "text": text}]})
    }

    fn body_of(messages: &[Value], cache: bool) -> Value {
        let model = claude();
        body(&Call {
            model: &model,
            tools: &[json!({"name": "a", "input_schema": {}})],
            system: "S",
            messages,
            max_tokens: 100,
            cache,
            schema: None,
        })
    }

    /// The breakpoints follow the conversation; everything before them stays byte for byte the
    /// same as it grows, so the next call reads what this one wrote.
    #[test]
    fn breakpoints_follow_the_conversation() {
        let mut talk = vec![user("1"), said("a"), user("2"), said("b"), user("3")];
        let first = body_of(&talk, true);
        let marked =
            |b: &Value, i: usize| !b["messages"][i]["content"][0]["cache_control"].is_null();
        assert_eq!(
            [0, 2, 4].map(|i| marked(&first, i)),
            [false, true, true],
            "{first}"
        );
        assert_eq!(first["system"][0]["cache_control"], ephemeral());
        talk.extend([said("c"), user("4")]);
        let next = body_of(&talk, true);
        assert!(
            marked(&next, 4),
            "the last turn's breakpoint is still there"
        );
        assert_eq!(first["tools"], next["tools"]);
        assert_eq!(first["system"], next["system"]);
        assert!(!body_of(&talk, false).to_string().contains("cache_control"));
    }

    fn read(events: &[Value]) -> (Result<Reply, Failure>, Vec<Delta>) {
        let (mut answer, mut heard) = (Answer::default(), vec![]);
        for e in events {
            if let Err(f) = answer.take(e, &mut |d| heard.push(d)) {
                return (Err(f), heard);
            }
        }
        (answer.finish(), heard)
    }

    fn delta(kind: &str, key: &str, text: &str) -> Value {
        json!({"type": "content_block_delta", "delta": {"type": kind, key: text}})
    }

    fn block(content: Value) -> Value {
        json!({"type": "content_block_start", "content_block": content})
    }

    /// A turn that thinks, speaks and calls a tool.
    fn a_turn() -> Vec<Value> {
        vec![
            json!({"type": "message_start", "message": {"usage": {"input_tokens": 5, "cache_read_input_tokens": 90, "output_tokens": 1}}}),
            block(json!({"type": "thinking", "thinking": "", "signature": ""})),
            delta("thinking_delta", "thinking", "Look"),
            delta("signature_delta", "signature", "sig"),
            block(json!({"type": "text", "text": ""})),
            delta("text_delta", "text", "I'll "),
            delta("text_delta", "text", "check."),
            block(json!({"type": "tool_use", "id": "t1", "name": "read", "input": {}})),
            delta("input_json_delta", "partial_json", "{\"seq\":"),
            delta("input_json_delta", "partial_json", "17}"),
            json!({"type": "message_delta", "delta": {"stop_reason": "tool_use"}, "usage": {"output_tokens": 42}}),
            json!({"type": "message_stop"}),
        ]
    }

    #[test]
    fn a_stream_becomes_the_turn_to_send_back() {
        let (reply, heard) = read(&a_turn());
        let reply = reply.unwrap();
        assert_eq!(
            reply.blocks[0],
            json!({"type": "thinking", "thinking": "Look", "signature": "sig"})
        );
        assert_eq!(reply.text(), "I'll check.");
        assert_eq!(
            reply.tool_calls(),
            [("t1".into(), "read".into(), json!({"seq": 17}))]
        );
        assert_eq!(reply.stop, Stop::Tools);
        assert_eq!(
            (reply.usage.cache_read_tokens, reply.usage.output_tokens),
            (90, 42)
        );
        assert_eq!(heard[0], Delta::Thinking("Look".into()));
        assert_eq!(heard.len(), 3);
    }

    #[test]
    fn a_stream_that_ends_early_is_not_an_answer() {
        let (reply, _) = read(&[block(json!({"type": "text", "text": "Half"}))]);
        assert!(reply.unwrap_err().retry);
        let error = json!({"type": "error", "error": {"type": "overloaded_error"}});
        assert!(read(&[error]).0.unwrap_err().retry);
    }
}
