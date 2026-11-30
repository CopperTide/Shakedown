//! The assistant's model calls: one internal conversation format (Claude's content blocks, kept
//! exactly as they came), streamed from the Claude API ([`anthropic`]) or from any
//! OpenAI-compatible server ([`chat`]).
//!
//! Runs' agents use [`Provider::send`] instead, whose canonical format is recorded and replayed.
//! The assistant needs what that format leaves out: streaming, `cache_control` breakpoints and
//! thinking blocks that go back unchanged.

mod anthropic;
mod chat;
mod sse;
mod usage;

use std::time::{Duration, Instant};

use serde_json::Value;

use crate::providers::{Provider, ProviderKind};

pub use usage::Usage;

/// How often an overloaded or rate-limited call is tried again.
const RETRIES: u32 = 3;
/// The longest wait a provider may ask for before the call is given up instead.
const MAX_WAIT: Duration = Duration::from_secs(30);

/// A model the assistant calls, and how hard it thinks.
#[derive(Debug, Clone)]
pub struct Model {
    pub provider: Provider,
    pub name: String,
    /// Claude's `effort`; other models ignore it.
    pub effort: &'static str,
    /// The hosts OpenRouter should try first, in order; it picks itself when there are none.
    pub hosts: &'static [&'static str],
}

impl Model {
    /// `provider:model`, as settings and usage name it.
    pub fn label(&self) -> String {
        format!("{}:{}", self.provider.id, self.name)
    }

    /// True for Claude on its own API, where thinking and cache breakpoints are native.
    pub fn is_claude(&self) -> bool {
        self.provider.kind == ProviderKind::Anthropic
    }
}

/// One call: what stays the same between calls first, so it can be read from the cache.
pub struct Call<'a> {
    pub model: &'a Model,
    /// Tools as `{name, description, input_schema, strict?}`, in a stable order. The provider
    /// holds calls of a `strict` tool to its schema.
    pub tools: &'a [Value],
    pub system: &'a str,
    /// User and assistant turns of Claude content blocks.
    pub messages: &'a [Value],
    pub max_tokens: u64,
    /// Mark the stable prefix and the conversation so far for the provider's prompt cache.
    pub cache: bool,
    /// A JSON Schema the whole answer must match; the call then has no tools.
    pub schema: Option<&'a Value>,
}

/// A piece of an answer as it streams in.
#[derive(Debug, Clone, PartialEq)]
pub enum Delta {
    Text(String),
    Thinking(String),
}

/// Why the model stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// It said all it had to say.
    End,
    /// It called tools and waits for their results.
    Tools,
    /// It ran into `max_tokens`.
    Length,
    /// The provider declined to answer.
    Refused,
}

/// A whole answer.
#[derive(Debug, Clone)]
pub struct Reply {
    /// The assistant turn's content blocks, to send back unchanged.
    pub blocks: Vec<Value>,
    pub stop: Stop,
    pub usage: Usage,
}

impl Reply {
    /// The answer's text blocks, joined.
    pub fn text(&self) -> String {
        let text = |b: &Value| match b["type"].as_str() {
            Some("text") => b["text"].as_str().map(str::to_string),
            _ => None,
        };
        self.blocks.iter().filter_map(text).collect()
    }

    /// The tool calls: `(id, name, input)`.
    pub fn tool_calls(&self) -> Vec<(String, String, Value)> {
        let call = |b: &Value| {
            (b["type"] == "tool_use").then(|| {
                let s = |k: &str| b[k].as_str().unwrap_or_default().to_string();
                (s("id"), s("name"), b["input"].clone())
            })
        };
        self.blocks.iter().filter_map(call).collect()
    }
}

/// Why a call failed, in words safe to show.
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub message: String,
    /// Worth trying again: overloaded, rate-limited or cut off before anything was said.
    pub retry: bool,
    /// The wait the provider asked for.
    pub wait: Option<Duration>,
    /// True when the provider surely billed nothing: it couldn't be reached, or it turned the
    /// call away before answering (401, 429, 529), on every try.
    pub unbilled: bool,
    /// True when the provider refused the prompt as too long to read (413, or 400 saying so).
    pub too_long: bool,
    /// True when the provider refused the request as it was (400): sent the same, it fails the
    /// same.
    pub bad_request: bool,
}

impl Failure {
    pub fn fatal(message: impl Into<String>) -> Failure {
        Failure {
            message: message.into(),
            retry: false,
            wait: None,
            unbilled: false,
            too_long: false,
            bad_request: false,
        }
    }

    fn passing(message: impl Into<String>) -> Failure {
        Failure {
            retry: true,
            ..Failure::fatal(message)
        }
    }
}

/// Calls the model, giving each piece of its answer to `on` as it comes. A call that fails
/// before its first piece is tried again when trying again can help.
pub async fn call(
    http: &reqwest::Client,
    call: &Call<'_>,
    on: &mut (dyn FnMut(Delta) + Send),
) -> Result<Reply, Failure> {
    let (mut attempt, mut unbilled) = (0, true);
    loop {
        let mut said = false;
        let mut heard = |d: Delta| {
            said = true;
            on(d);
        };
        let mut failure = match once(http, call, &mut heard).await {
            Ok(reply) => return Ok(reply),
            Err(f) => f,
        };
        unbilled &= failure.unbilled && !said;
        failure.unbilled = unbilled;
        let wait = failure.wait.unwrap_or(Duration::from_secs(1 << attempt));
        if said || !failure.retry || attempt == RETRIES || wait > MAX_WAIT {
            return Err(failure);
        }
        tokio::time::sleep(wait).await;
        attempt += 1;
    }
}

async fn once(
    http: &reqwest::Client,
    call: &Call<'_>,
    on: &mut (dyn FnMut(Delta) + Send),
) -> Result<Reply, Failure> {
    let started = Instant::now();
    let mut first = None;
    let mut timed = |d: Delta| {
        first.get_or_insert_with(|| started.elapsed());
        on(d);
    };
    let mut reply = match call.model.provider.kind {
        ProviderKind::Anthropic => anthropic::stream(http, call, &mut timed).await,
        ProviderKind::Bedrock => Err(Failure::fatal(
            "The assistant can't use Amazon Bedrock yet. Pick another model in Project settings.",
        )),
        _ => chat::stream(http, call, &mut timed).await,
    }?;
    reply.usage.seconds = started.elapsed().as_secs_f64();
    reply.usage.first_token_seconds = first.map(|d| d.as_secs_f64());
    reply.usage.price(call.model);
    Ok(reply)
}

/// Sends `request`; its answer when it is a 2xx, else why not.
pub(super) async fn opened(request: reqwest::RequestBuilder) -> Result<reqwest::Response, Failure> {
    let sent = request.send().await;
    let response = sent.map_err(|e| Failure {
        // Only a connection never made surely sent nothing.
        unbilled: e.is_connect(),
        ..Failure::passing(format!(
            "The model provider can't be reached: {}",
            e.without_url()
        ))
    })?;
    let status = response.status().as_u16();
    if response.status().is_success() {
        return Ok(response);
    }
    let wait = (response.headers().get("retry-after"))
        .and_then(|v| v.to_str().ok()?.trim().parse().ok())
        .map(Duration::from_secs);
    let body: Value = response.json().await.unwrap_or_default();
    Err(Failure {
        message: refusal(status, &body),
        retry: matches!(status, 408 | 409 | 429) || status >= 500,
        wait,
        unbilled: unbilled(status),
        too_long: too_long(status, &body),
        bad_request: status == 400,
    })
}

/// True for a status with which a provider refuses a prompt as too long: 413, or 400 with a
/// message that says so, as Claude's, OpenAI's and OpenRouter's do.
fn too_long(status: u16, body: &Value) -> bool {
    const SAYS: [&str; 6] = [
        "too long",
        "too large",
        "too many tokens",
        "maximum context",
        "context length",
        "context window",
    ];
    let said = body["error"]["message"].as_str().unwrap_or_default();
    let said = said.to_lowercase();
    status == 413 || (status == 400 && SAYS.iter().any(|s| said.contains(s)))
}

/// True for a status with which a provider turns a call away before it runs the model, so it
/// bills nothing: a key it doesn't take (401), a rate limit (429) or overload (529).
fn unbilled(status: u16) -> bool {
    matches!(status, 401 | 429 | 529)
}

/// A provider's error status in words. A 401 or 403 leaves out the provider's own message,
/// which may quote the key.
fn refusal(status: u16, body: &Value) -> String {
    let said = body["error"]["message"].as_str().unwrap_or_default();
    match status {
        401 | 403 => {
            "The model provider rejected the key. Check it in Connections & models.".into()
        }
        402 => "The model provider says the account is out of credit.".into(),
        429 => "The model provider is rate-limiting this key. Try again in a moment.".into(),
        529 | 503 => "The model is overloaded. Try again in a moment.".into(),
        _ if said.is_empty() => format!("The model provider answered {status}."),
        _ => format!(
            "The model provider answered {status}: {}",
            crate::text::one_line(said, 300)
        ),
    }
}

/// `text` as a tool call's input: `{}` when empty, `None` when it isn't a JSON object (an input
/// cut off by `max_tokens`, or one the model wrote wrong).
fn tool_input(text: &str) -> Option<Value> {
    if text.trim().is_empty() {
        return Some(Value::Object(Default::default()));
    }
    serde_json::from_str(text).ok().filter(Value::is_object)
}

/// The key of a tool call whose input didn't parse, kept in the block's input so the loop can
/// answer it with an error the model learns from.
pub const BAD_INPUT: &str = "__unparsed";

/// A `tool_use` block for a call whose input arrived as `text`.
fn tool_use(id: &str, name: &str, text: &str) -> Value {
    let bad = || serde_json::json!({ BAD_INPUT: crate::text::cut(text, 500) });
    let input = tool_input(text).unwrap_or_else(bad);
    serde_json::json!({"type": "tool_use", "id": id, "name": name, "input": input})
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_rejected_key_is_never_quoted() {
        let body = json!({"error": {"message": "invalid key sk-secret"}});
        assert!(!refusal(401, &body).contains("sk-secret"));
        assert!(refusal(400, &body).contains("invalid key"));
    }

    /// Only a refusal before the model runs is surely unbilled; any other error may be billed.
    #[test]
    fn only_a_call_turned_away_before_it_ran_is_unbilled() {
        for status in [401, 429, 529] {
            assert!(unbilled(status), "{status}");
        }
        for status in [400, 402, 403, 408, 500, 502, 503] {
            assert!(!unbilled(status), "{status}");
        }
        assert!(!Failure::fatal("x").unbilled);
    }

    /// Only a prompt too long to read is said to be: an overload, a rate limit or another
    /// refusal isn't.
    #[test]
    fn a_prompt_too_long_is_told_from_other_refusals() {
        let said = |m: &str| json!({"error": {"message": m}});
        for (status, message) in [
            (413, ""),
            (400, "prompt is too long: 212345 tokens > 200000 maximum"),
            (400, "This model's maximum context length is 128000 tokens."),
            (400, "Input exceeds the context window of this model"),
        ] {
            assert!(too_long(status, &said(message)), "{status} {message}");
        }
        for (status, message) in [
            (400, "no such model"),
            (529, "Overloaded"),
            (429, "context length rate limit"),
            (500, "prompt is too long"),
        ] {
            assert!(!too_long(status, &said(message)), "{status} {message}");
        }
    }

    #[test]
    fn a_cut_off_tool_input_is_marked_not_guessed() {
        assert_eq!(tool_use("t", "n", "")["input"], json!({}));
        assert_eq!(tool_use("t", "n", "{\"a\":1}")["input"], json!({"a": 1}));
        assert_eq!(
            tool_use("t", "n", "{\"a\":")["input"],
            json!({ BAD_INPUT: "{\"a\":" })
        );
    }
}
