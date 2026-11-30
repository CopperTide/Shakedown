//! Claude's own Messages API (`POST …/v1/messages`), streamed as server-sent events and scripted
//! like [`super::fake_llm`], for tests only.
//!
//! Before it answers, it checks each request against the rules of the real API that this repo
//! states (`assistant/llm/anthropic.rs`, `assistant/session.rs`, `assistant/session/turns.rs`,
//! `providers/anthropic/request.rs`). A request that breaks one gets a 400 that names the rule,
//! and [`FakeClaude::kept_the_rules`] fails the test. Nothing here states, so it isn't checked:
//! that results come before other blocks of their turn, how many cache breakpoints there may be,
//! the fields of a tool, that call ids are unique, a result answered twice, and thinking at the
//! start of each step of a loop (only the loop's first turn must start with it).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{json, Value};

mod rules;

/// One block of a scripted message.
#[derive(Debug, Clone)]
pub enum Block {
    Thinking(String),
    Text(String),
    /// A tool call: its id, its tool and its input.
    Call(String, String, Value),
}

/// A scripted message.
#[derive(Debug, Clone)]
pub struct Message {
    pub blocks: Vec<Block>,
    /// Its `stop_reason`; by default `tool_use` with calls, else `end_turn`.
    pub stop: Option<&'static str>,
    /// Its usage: input, cache write, cache read and output tokens.
    pub usage: [i64; 4],
}

impl Message {
    /// A message that starts with `thought`.
    pub fn thinks(thought: &str) -> Message {
        Message {
            blocks: vec![Block::Thinking(thought.into())],
            stop: None,
            usage: [10, 0, 0, 5],
        }
    }

    /// The same with words after what it has.
    pub fn say(mut self, text: &str) -> Message {
        self.blocks.push(Block::Text(text.into()));
        self
    }

    /// The same with a tool call after what it has.
    pub fn call(mut self, id: &str, name: &str, input: Value) -> Message {
        self.blocks.push(Block::Call(id.into(), name.into(), input));
        self
    }

    pub fn usage(self, usage: [i64; 4]) -> Message {
        Message { usage, ..self }
    }

    fn stop_reason(&self) -> &'static str {
        let calls = self.blocks.iter().any(|b| matches!(b, Block::Call(..)));
        self.stop
            .unwrap_or(if calls { "tool_use" } else { "end_turn" })
    }
}

/// What the server does with one request.
#[derive(Debug, Clone)]
pub enum Step {
    /// Streams the message whole.
    Answer(Message),
    /// Turns the call away before it streams, with this status and the error's type (429
    /// `rate_limit_error`, 529 `overloaded_error`, 400 `invalid_request_error`).
    Refuse(u16, &'static str),
    /// Streams the message's first `n` blocks, then an `error` event of this type.
    Break(Message, usize, &'static str),
    /// Streams the message's first `n` blocks, then cuts the connection.
    Cut(Message, usize),
}

/// What the server does with a request's body, the `n`th it got.
pub type Answerer = Arc<dyn Fn(&Value, usize) -> Step + Send + Sync>;

/// A request it got, and the rule it broke, if it broke one.
#[derive(Debug, Clone)]
pub struct Asked {
    pub body: Value,
    pub broke: Option<String>,
}

/// A thinking block it sent: the block, the model that made it, and what it was made under.
struct Issued {
    block: Value,
    model: String,
    frame: String,
}

/// The server's state: serve it with [`FakeClaude::router`].
#[derive(Clone)]
pub struct FakeClaude {
    answerer: Answerer,
    seen: Arc<Mutex<Vec<Asked>>>,
    /// Its thinking blocks, by signature.
    issued: Arc<Mutex<HashMap<String, Issued>>>,
}

impl FakeClaude {
    /// Answers with `steps` in order; the last one repeats.
    pub fn scripted(steps: Vec<Step>) -> FakeClaude {
        FakeClaude::with(Arc::new(move |_, n| steps[n.min(steps.len() - 1)].clone()))
    }

    /// Answers each request with what `answerer` gives for it.
    pub fn with(answerer: Answerer) -> FakeClaude {
        FakeClaude {
            answerer,
            seen: Arc::default(),
            issued: Arc::default(),
        }
    }

    pub fn router(&self) -> Router {
        let route = Router::new().route("/v1/messages", post(messages));
        route.with_state(self.clone())
    }

    /// The requests it got, in order.
    pub fn seen(&self) -> Vec<Asked> {
        self.seen.lock().unwrap().clone()
    }

    /// The model each request named.
    pub fn models(&self) -> Vec<String> {
        let model = |a: &Asked| a.body["model"].as_str().unwrap_or_default().to_string();
        self.seen().iter().map(model).collect()
    }

    /// Fails the test if a request broke a rule.
    pub fn kept_the_rules(&self) {
        let broken: Vec<String> = self.seen().into_iter().filter_map(|a| a.broke).collect();
        assert!(broken.is_empty(), "requests the API refuses: {broken:#?}");
    }
}

async fn messages(
    State(claude): State<FakeClaude>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let broke = {
        let issued = claude.issued.lock().unwrap();
        rules::check(&headers, &body, &issued).err()
    };
    let n = {
        let mut seen = claude.seen.lock().unwrap();
        let asked = Asked {
            body: body.clone(),
            broke: broke.clone(),
        };
        seen.push(asked);
        seen.len() - 1
    };
    if let Some(rule) = broke {
        return error_status(400, "invalid_request_error", &rule);
    }
    match (claude.answerer)(&body, n) {
        Step::Answer(m) => claude.stream(&body, &m, m.blocks.len(), Ending::Whole),
        Step::Refuse(status, kind) => error_status(status, kind, "scripted"),
        Step::Break(m, at, kind) => claude.stream(&body, &m, at, Ending::Error(kind)),
        Step::Cut(m, at) => claude.stream(&body, &m, at, Ending::Cut),
    }
}

/// An API error before the stream. A failure that is tried again is tried at once, so a test
/// doesn't wait out the backoff.
fn error_status(status: u16, kind: &str, message: &str) -> Response {
    let status = axum::http::StatusCode::from_u16(status).unwrap();
    let error = json!({"type": "error", "error": {"type": kind, "message": message}});
    (status, [("retry-after", "0")], Json(error)).into_response()
}

/// How a stream ends.
enum Ending {
    Whole,
    Error(&'static str),
    Cut,
}

impl FakeClaude {
    /// The first `upto` blocks of `m` as events, ended as `ending` says.
    fn stream(&self, body: &Value, m: &Message, upto: usize, ending: Ending) -> Response {
        let mut events = vec![start(body, m)];
        for (at, block) in m.blocks.iter().take(upto).enumerate() {
            events.extend(self.block_events(body, at, block));
        }
        let error = |kind: &str| json!({"type": "error", "error": {"type": kind, "message": kind}});
        match ending {
            Ending::Whole => events.extend(end(m)),
            Ending::Error(kind) => events.push(error(kind)),
            Ending::Cut => {}
        }
        let text: Vec<String> = events.iter().map(sse).collect();
        let body = match ending {
            Ending::Cut => cut_after(text),
            _ => Body::from(text.concat()),
        };
        ([("content-type", "text/event-stream")], body).into_response()
    }

    /// One block's events: its start, its deltas (each piece in two), its stop.
    fn block_events(&self, body: &Value, at: usize, block: &Block) -> Vec<Value> {
        let (first, deltas): (Value, Vec<Value>) = match block {
            Block::Thinking(t) => {
                let signed = json!({"type": "signature_delta", "signature": self.issue(body, t)});
                let pieces = halves(t).map(|p| json!({"type": "thinking_delta", "thinking": p}));
                let first = json!({"type": "thinking", "thinking": "", "signature": ""});
                (first, pieces.into_iter().chain([signed]).collect())
            }
            Block::Text(t) => (
                json!({"type": "text", "text": ""}),
                halves(t)
                    .map(|p| json!({"type": "text_delta", "text": p}))
                    .to_vec(),
            ),
            Block::Call(id, name, input) => (
                json!({"type": "tool_use", "id": id, "name": name, "input": {}}),
                (halves(&input.to_string()))
                    .map(|p| json!({"type": "input_json_delta", "partial_json": p}))
                    .to_vec(),
            ),
        };
        let delta = |d: Value| json!({"type": "content_block_delta", "index": at, "delta": d});
        let start = json!({"type": "content_block_start", "index": at, "content_block": first});
        let stop = json!({"type": "content_block_stop", "index": at});
        let deltas = deltas.into_iter().map(delta);
        [start].into_iter().chain(deltas).chain([stop]).collect()
    }

    /// A signature for `thought`, made by the request's model under its instructions and tools.
    fn issue(&self, body: &Value, thought: &str) -> String {
        let mut issued = self.issued.lock().unwrap();
        let signature = format!("EqQB{}", issued.len() + 1);
        let block = json!({"type": "thinking", "thinking": thought, "signature": signature});
        let model = body["model"].as_str().unwrap_or_default().to_string();
        let frame = rules::frame(body);
        issued.insert(
            signature.clone(),
            Issued {
                block,
                model,
                frame,
            },
        );
        signature
    }
}

/// The stream's first event, with the message's usage.
fn start(body: &Value, m: &Message) -> Value {
    let [input, written, read, _] = m.usage;
    let usage = json!({"input_tokens": input, "cache_creation_input_tokens": written,
        "cache_read_input_tokens": read, "output_tokens": 1});
    json!({"type": "message_start", "message": {"id": "msg_1", "type": "message",
        "role": "assistant", "model": body["model"], "content": [], "stop_reason": null,
        "usage": usage}})
}

/// The stream's last events: why it stopped, what it wrote, and its end.
fn end(m: &Message) -> [Value; 2] {
    let delta = json!({"stop_reason": m.stop_reason(), "stop_sequence": null});
    let usage = json!({"output_tokens": m.usage[3]});
    [
        json!({"type": "message_delta", "delta": delta, "usage": usage}),
        json!({"type": "message_stop"}),
    ]
}

fn sse(event: &Value) -> String {
    let kind = event["type"].as_str().unwrap_or_default();
    format!("event: {kind}\ndata: {event}\n\n")
}

/// `events`, then a connection cut before the stream's end. The cut waits a moment, so the
/// events reach the client first.
fn cut_after(events: Vec<String>) -> Body {
    use futures_util::StreamExt;
    let sent = futures_util::stream::iter(events.into_iter().map(Ok));
    let cut = futures_util::stream::once(async {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        Err(std::io::Error::new(
            std::io::ErrorKind::ConnectionReset,
            "cut",
        ))
    });
    Body::from_stream(sent.chain(cut))
}

/// `text` in two pieces.
fn halves(text: &str) -> [String; 2] {
    let chars: Vec<char> = text.chars().collect();
    let (a, b) = chars.split_at(chars.len() / 2);
    [a.iter().collect(), b.iter().collect()]
}
