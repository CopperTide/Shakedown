//! The chat-completions stream of OpenRouter, OpenAI and local servers (vLLM, Ollama, …).
//!
//! The conversation is kept as Claude content blocks, so it is translated on the way out and
//! back. Thinking blocks belong to the model that wrote them and are left out. These servers
//! cache prefixes on their own; only Claude on OpenRouter needs breakpoints.

use serde_json::{json, Value};

use super::{opened, sse, tool_use, Call, Delta, Failure, Reply, Stop, Usage};
use crate::providers::ProviderKind;

pub(super) async fn stream(
    http: &reqwest::Client,
    call: &Call<'_>,
    on: &mut (dyn FnMut(Delta) + Send),
) -> Result<Reply, Failure> {
    let provider = &call.model.provider;
    let mut body = body(call);
    if let Some(cap) = &provider.cap {
        body = cap.apply(provider.kind, body);
    }
    let response = opened(provider.raw_post(http, "chat/completions").json(&body)).await?;
    let mut answer = Answer::default();
    sse::each(response, |event| answer.take(event, on)).await?;
    answer.finish()
}

fn body(call: &Call<'_>) -> Value {
    let openrouter = call.model.provider.kind == ProviderKind::OpenRouter;
    let breakpoints = call.cache && openrouter && call.model.name.starts_with("anthropic/");
    let mut messages = vec![json!({"role": "system", "content": call.system})];
    messages.extend(call.messages.iter().flat_map(turn));
    if breakpoints {
        mark(&mut messages);
    }
    let mut out = json!({
        "model": call.model.name,
        "messages": messages,
        "stream": true,
        limit_field(call.model.provider.kind): call.max_tokens,
    });
    match openrouter {
        true => out["usage"] = json!({"include": true}),
        false => out["stream_options"] = json!({"include_usage": true}),
    }
    if openrouter && !call.model.hosts.is_empty() {
        out["provider"] = json!({"order": call.model.hosts, "require_parameters": true});
    }
    if !call.tools.is_empty() {
        out["tools"] = call.tools.iter().map(function).collect();
    }
    if let Some(schema) = call.schema {
        out["response_format"] = json!({"type": "json_schema",
            "json_schema": {"name": "answer", "strict": true, "schema": schema}});
    }
    out
}

/// What a provider calls the most tokens an answer may have.
fn limit_field(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::OpenAi => "max_completion_tokens",
        _ => "max_tokens",
    }
}

/// Breakpoints on the system prompt and the last message that is plain text or a tool result.
fn mark(messages: &mut [Value]) {
    let last = messages.len() - 1;
    for i in [0, last] {
        let m = &mut messages[i];
        if let Some(text) = m["content"].as_str().filter(|t| !t.is_empty()) {
            m["content"] = json!([{"type": "text", "text": text,
                "cache_control": {"type": "ephemeral"}}]);
        }
    }
}

fn function(tool: &Value) -> Value {
    let mut f = json!({"name": tool["name"], "description": tool["description"],
        "parameters": tool["input_schema"]});
    if tool["strict"] == true {
        f["strict"] = json!(true);
    }
    json!({"type": "function", "function": f})
}

/// One turn as chat messages: a user turn's tool results come first, each its own message.
fn turn(message: &Value) -> Vec<Value> {
    let blocks: Vec<&Value> = (message["content"].as_array().into_iter().flatten()).collect();
    let texts: Vec<&str> = (blocks.iter().filter(|b| b["type"] == "text"))
        .filter_map(|b| b["text"].as_str())
        .collect();
    let text = texts.join("\n\n");
    if message["role"] == "assistant" {
        return vec![assistant(&text, &blocks)];
    }
    let results = blocks.iter().filter(|b| b["type"] == "tool_result");
    let mut out: Vec<Value> = results
        .map(|b| {
            json!({"role": "tool", "tool_call_id": b["tool_use_id"],
            "content": b["content"].as_str().unwrap_or_default()})
        })
        .collect();
    if !text.is_empty() {
        out.push(json!({"role": "user", "content": text}));
    }
    out
}

fn assistant(text: &str, blocks: &[&Value]) -> Value {
    let calls: Vec<Value> = (blocks.iter().filter(|b| b["type"] == "tool_use"))
        .map(|b| {
            json!({"id": b["id"], "type": "function",
            "function": {"name": b["name"], "arguments": b["input"].to_string()}})
        })
        .collect();
    let mut out = json!({"role": "assistant", "content": text});
    if !calls.is_empty() {
        out["tool_calls"] = json!(calls);
    }
    out
}

/// A tool call while it streams in.
#[derive(Default)]
struct OpenCall {
    id: String,
    name: String,
    arguments: String,
}

#[derive(Default)]
struct Answer {
    text: String,
    calls: Vec<OpenCall>,
    stop: Option<Stop>,
    usage: Usage,
}

impl Answer {
    /// Takes one event. The usage comes after the last choice, so it reads to the end.
    fn take(&mut self, event: &Value, on: &mut (dyn FnMut(Delta) + Send)) -> Result<bool, Failure> {
        if let Some(error) = event.get("error").filter(|e| !e.is_null()) {
            let said = error["message"].as_str().unwrap_or("no reason given");
            let said = crate::text::one_line(said, 300);
            return Err(Failure::passing(format!("The model stopped: {said}")));
        }
        if event["usage"].is_object() {
            self.usage.read_chat(&event["usage"]);
        }
        let choice = &event["choices"][0];
        self.grow(&choice["delta"], on);
        if let Some(reason) = choice["finish_reason"].as_str() {
            self.stop = Some(stop(reason));
        }
        Ok(true)
    }

    fn grow(&mut self, delta: &Value, on: &mut (dyn FnMut(Delta) + Send)) {
        let thought = delta["reasoning"].as_str();
        let thought = thought.or(delta["reasoning_content"].as_str());
        if let Some(t) = thought.filter(|t| !t.is_empty()) {
            on(Delta::Thinking(t.into()));
        }
        if let Some(t) = delta["content"].as_str().filter(|t| !t.is_empty()) {
            self.text.push_str(t);
            on(Delta::Text(t.into()));
        }
        for call in delta["tool_calls"].as_array().into_iter().flatten() {
            self.grow_call(call);
        }
    }

    /// Adds a piece of the tool call at its index. A server that sends each call whole may give
    /// them all the same index: a new id then starts a new call.
    fn grow_call(&mut self, piece: &Value) {
        let id = piece["id"].as_str().unwrap_or_default();
        let at = piece["index"].as_u64().unwrap_or(0) as usize;
        let known = self
            .calls
            .iter()
            .rposition(|c| !id.is_empty() && c.id == id);
        let same_slot = |c: &OpenCall| id.is_empty() || c.id.is_empty();
        let slot = known.or_else(|| self.calls.get(at).filter(|c| same_slot(c)).map(|_| at));
        let slot = slot.unwrap_or_else(|| {
            self.calls.push(OpenCall::default());
            self.calls.len() - 1
        });
        let call = &mut self.calls[slot];
        if call.id.is_empty() {
            call.id = id.into();
        }
        let f = &piece["function"];
        if call.name.is_empty() {
            call.name = f["name"].as_str().unwrap_or_default().into();
        }
        call.arguments
            .push_str(f["arguments"].as_str().unwrap_or_default());
    }

    fn finish(self) -> Result<Reply, Failure> {
        let Some(stop) = self.stop else {
            return Err(Failure::passing("The model's answer was cut off."));
        };
        let mut blocks = vec![];
        if !self.text.trim().is_empty() {
            blocks.push(json!({"type": "text", "text": self.text}));
        }
        // Ids of our own, unique in the conversation: a server may give none, repeat them or use
        // characters that the provider the conversation moves to refuses.
        blocks.extend(self.calls.iter().map(|c| {
            let id = format!("call_{}", uuid::Uuid::new_v4().simple());
            tool_use(&id, &safe_name(&c.name), &c.arguments)
        }));
        // Some servers say `stop` for an answer that calls tools.
        let stop = match (stop, self.calls.is_empty()) {
            (Stop::End, false) => Stop::Tools,
            (s, _) => s,
        };
        Ok(Reply {
            blocks,
            stop,
            usage: self.usage,
        })
    }
}

/// A tool's name as every provider takes it back, even one the model made up.
fn safe_name(name: &str) -> String {
    let allowed = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    let name: String = name.chars().filter(allowed).take(64).collect();
    match name.is_empty() {
        true => "unknown".into(),
        false => name,
    }
}

fn stop(reason: &str) -> Stop {
    match reason {
        "tool_calls" | "function_call" => Stop::Tools,
        "length" => Stop::Length,
        "content_filter" => Stop::Refused,
        _ => Stop::End,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_with_tool_results_becomes_tool_messages_then_the_user() {
        let asked = json!({"role": "assistant", "content": [
            {"type": "thinking", "thinking": "hm", "signature": "s"},
            {"type": "text", "text": "Looking."},
            {"type": "tool_use", "id": "t1", "name": "read", "input": {"seq": 1}}]});
        let got = turn(&asked);
        assert_eq!(got[0]["content"], "Looking.");
        assert_eq!(
            got[0]["tool_calls"][0]["function"]["arguments"],
            "{\"seq\":1}"
        );
        assert!(!got[0].to_string().contains("hm"), "thinking stays home");
        let answered = json!({"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "t1", "content": "ok"},
            {"type": "text", "text": "Go on."}]});
        let roles: Vec<Value> = turn(&answered).iter().map(|m| m["role"].clone()).collect();
        assert_eq!(roles, ["tool", "user"]);
    }

    fn read(events: &[Value]) -> Result<Reply, Failure> {
        let mut answer = Answer::default();
        for e in events {
            answer.take(e, &mut |_| {})?;
        }
        answer.finish()
    }

    fn piece(index: u64, id: &str, name: &str, arguments: &str) -> Value {
        json!({"choices": [{"delta": {"tool_calls": [{"index": index, "id": id,
            "function": {"name": name, "arguments": arguments}}]}}]})
    }

    #[test]
    fn tool_calls_stream_in_pieces_by_index() {
        let reply = read(&[
            piece(0, "a", "one", "{\"x\""),
            piece(0, "", "", ":1}"),
            piece(1, "b", "two", "{}"),
            json!({"choices": [{"delta": {}, "finish_reason": "stop"}]}),
            json!({"choices": [], "usage": {"prompt_tokens": 9, "completion_tokens": 3}}),
        ]);
        let reply = reply.unwrap();
        let calls = reply.tool_calls();
        assert_eq!((&*calls[0].1, &calls[0].2), ("one", &json!({"x": 1})));
        assert_ne!(calls[0].0, calls[1].0, "each has an id of its own");
        assert_eq!(calls[1].1, "two");
        assert_eq!((reply.stop, reply.usage.output_tokens), (Stop::Tools, 3));
    }

    #[test]
    fn whole_calls_that_share_an_index_stay_apart() {
        let end = json!({"choices": [{"delta": {}, "finish_reason": "tool_calls"}]});
        let reply = read(&[piece(0, "a", "one", "{}"), piece(0, "b", "two", "{}"), end]);
        assert_eq!(reply.unwrap().tool_calls().len(), 2);
    }

    #[test]
    fn an_error_in_the_stream_is_a_failure() {
        let failed = read(&[json!({"error": {"message": "upstream died"}})]);
        assert!(failed.unwrap_err().message.contains("upstream died"));
    }
}
