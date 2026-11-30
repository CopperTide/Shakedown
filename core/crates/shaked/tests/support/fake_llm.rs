//! A scripted OpenAI-compatible server shaped like vLLM's gpt-oss answers (v0.32.0 `ChatMessage`:
//! the thought in `reasoning`), standing in for a model in tests only.
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{json, Value};
use tokio::sync::oneshot;

use super::fake_claude::FakeClaude;
use super::fake_decisions::Decisions;
use super::fake_prices::Prices;

/// A request the server got.
#[derive(Debug, Clone)]
pub struct Seen {
    pub path: String,
    pub authorization: Option<String>,
    pub body: Value,
    /// When it arrived.
    pub at: Instant,
}

/// The server: its base URL (`…/v1`) and what it was asked. It shuts down on drop.
pub struct FakeLlm {
    pub base: String,
    pub seen: Arc<Mutex<Vec<Seen>>>,
    /// Its answers, for a test that only knows them after it started; none for `fake_llm_with`.
    pub answers: Arc<Mutex<Vec<(u16, Value)>>>,
    /// Its decisions API, which counts in none of the above.
    pub decisions: Decisions,
    /// Its lists of the hosts of a model and their prices; in none of the above either.
    pub prices: Prices,
    /// The status Claude's own API (`/v1/messages`) answers with, for [`fake_streaming_llm`]:
    /// 401 until it is set. [`fake_streaming_llm_and_claude`] doesn't use it.
    pub claude: Arc<AtomicU16>,
    _stop: oneshot::Sender<()>,
}

#[derive(Clone)]
struct Script {
    answers: Arc<Mutex<Vec<(u16, Value)>>>,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Script {
    /// The `n`th answer, or the last one.
    fn nth(&self, n: usize) -> (u16, Value) {
        let answers = self.answers.lock().unwrap();
        answers[n.min(answers.len() - 1)].clone()
    }
}

/// A server answering `POST …/v1/chat/completions` with `answers` in order (the last one
/// repeats); a `Value::String` body is sent as `text/html`.
pub async fn fake_llm(answers: Vec<(u16, Value)>) -> FakeLlm {
    let seen = Arc::new(Mutex::new(vec![]));
    let script = Script {
        answers: Arc::new(Mutex::new(answers)),
        seen: seen.clone(),
    };
    let answers = script.answers.clone();
    let app = Router::new()
        .route("/v1/chat/completions", post(answer))
        .with_state(script);
    serve(app, seen, answers).await
}

/// The answers of a scripted server, in order.
type Answers = Arc<Mutex<Vec<(u16, Value)>>>;

/// Serves `app` on a free port until the server is dropped.
async fn serve(app: Router, seen: Arc<Mutex<Vec<Seen>>>, answers: Answers) -> FakeLlm {
    serve_with(app, seen, answers, Arc::new(AtomicU16::new(401))).await
}

/// [`serve`], with the status Claude's own API answers with.
async fn serve_with(
    app: Router,
    seen: Arc<Mutex<Vec<Seen>>>,
    answers: Answers,
    claude: Arc<AtomicU16>,
) -> FakeLlm {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", l.local_addr().unwrap());
    let (stop, stopped) = oneshot::channel::<()>();
    let (decisions, prices) = (Decisions::default(), Prices::default());
    let app = app.merge(decisions.router()).merge(prices.router());
    let serve = axum::serve(l, app).with_graceful_shutdown(async {
        let _ = stopped.await;
    });
    tokio::spawn(async move { serve.await.unwrap() });
    FakeLlm {
        base,
        seen,
        answers,
        decisions,
        prices,
        claude,
        _stop: stop,
    }
}

/// What a scripted server answers to a request's body.
pub type Answerer = Arc<dyn Fn(&Value) -> Value + Send + Sync>;

/// A server answering `POST …/v1/chat/completions` with what `answerer` gives for each request
/// (200), for agents whose turns depend on what they were asked rather than on the order.
pub async fn fake_llm_with(answerer: Answerer) -> FakeLlm {
    let seen = Arc::new(Mutex::new(vec![]));
    let state = (answerer, seen.clone());
    let app = Router::new()
        .route("/v1/chat/completions", post(answer_with))
        .with_state(state);
    serve(app, seen, Arc::default()).await
}

async fn answer_with(
    State((answerer, seen)): State<(Answerer, Arc<Mutex<Vec<Seen>>>)>,
    Json(body): Json<Value>,
) -> Response {
    let out = answerer(&body);
    let path = "/v1/chat/completions".to_string();
    let authorization = None;
    seen.lock().unwrap().push(Seen {
        path,
        authorization,
        body,
        at: Instant::now(),
    });
    Json(out).into_response()
}

async fn answer(State(s): State<Script>, headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let authorization = (headers.get("authorization"))
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let n = {
        let mut seen = s.seen.lock().unwrap();
        let path = "/v1/chat/completions".to_string();
        seen.push(Seen {
            path,
            authorization,
            body,
            at: Instant::now(),
        });
        seen.len() - 1
    };
    let (status, body) = s.nth(n);
    let status = StatusCode::from_u16(status).unwrap();
    match body {
        Value::String(html) => (status, [("content-type", "text/html")], html).into_response(),
        v => (status, Json(v)).into_response(),
    }
}

/// [`fake_llm`] for a client that streams: a 200 answer is sent as server-sent events, its text
/// in two pieces, its tool calls whole, then its finish reason and usage. Claude's own API
/// (`/v1/messages`) refuses the key (401), as a provider does before it runs the model, or
/// fails with the status [`FakeLlm::claude`] is set to.
pub async fn fake_streaming_llm(answers: Vec<(u16, Value)>) -> FakeLlm {
    let claude = Arc::new(AtomicU16::new(401));
    let status = claude.clone();
    let refused = move || async move {
        let status = StatusCode::from_u16(status.load(Ordering::Relaxed)).unwrap();
        let error = json!({"type": "error", "error": {"type": "authentication_error",
            "message": "invalid x-api-key"}});
        // Tried again at once, so a test doesn't wait out the backoff.
        (status, [("retry-after", "0")], Json(error))
    };
    let messages = Router::new().route("/v1/messages", post(refused));
    serve_streaming(answers, messages, claude).await
}

/// [`fake_streaming_llm`] with Claude's own API served by `claude`, which keeps its own requests
/// ([`FakeClaude::seen`]); [`FakeLlm::seen`] has the others.
pub async fn fake_streaming_llm_and_claude(
    answers: Vec<(u16, Value)>,
    claude: &FakeClaude,
) -> FakeLlm {
    let unused = Arc::new(AtomicU16::new(401));
    serve_streaming(answers, claude.router(), unused).await
}

/// A server streaming `answers` at `…/chat/completions`, with `messages` at `…/messages`.
async fn serve_streaming(
    answers: Vec<(u16, Value)>,
    messages: Router,
    claude: Arc<AtomicU16>,
) -> FakeLlm {
    let seen = Arc::new(Mutex::new(vec![]));
    let script = Script {
        answers: Arc::new(Mutex::new(answers)),
        seen: seen.clone(),
    };
    let answers = script.answers.clone();
    let app = Router::new()
        .route("/v1/chat/completions", post(stream_answer))
        .with_state(script)
        .merge(messages);
    serve_with(app, seen, answers, claude).await
}

async fn stream_answer(
    State(s): State<Script>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let n = s.seen.lock().unwrap().len();
    let (status, answer) = s.nth(n);
    if status != 200 {
        return self::answer(State(s), headers, Json(body)).await;
    }
    s.seen.lock().unwrap().push(Seen {
        path: "/v1/chat/completions".into(),
        authorization: None,
        body,
        at: Instant::now(),
    });
    streamed(&answer)
}

/// A whole 200 answer as server-sent events.
fn streamed(answer: &Value) -> Response {
    let events = pieces(answer).into_iter().map(|e| format!("data: {e}\n\n"));
    let text: String = events.chain(["data: [DONE]\n\n".to_string()]).collect();
    ([("content-type", "text/event-stream")], text).into_response()
}

/// What a scripted streaming server answers to a request's body: how long it waits before its
/// first byte, then the status and the answer.
pub type StreamAnswerer = Arc<dyn Fn(&Value) -> (Duration, (u16, Value)) + Send + Sync>;

/// [`fake_streaming_llm`] answering each request with what `answerer` gives for it: for calls
/// made at the same time, whose order isn't known.
pub async fn fake_streaming_llm_with(answerer: StreamAnswerer) -> FakeLlm {
    let seen = Arc::new(Mutex::new(vec![]));
    let state = (answerer, seen.clone());
    let app = Router::new()
        .route("/v1/chat/completions", post(stream_answer_with))
        .with_state(state);
    serve(app, seen, Arc::default()).await
}

async fn stream_answer_with(
    State((answerer, seen)): State<(StreamAnswerer, Arc<Mutex<Vec<Seen>>>)>,
    Json(body): Json<Value>,
) -> Response {
    let (wait, (status, answer)) = answerer(&body);
    seen.lock().unwrap().push(Seen {
        path: "/v1/chat/completions".into(),
        authorization: None,
        body,
        at: Instant::now(),
    });
    tokio::time::sleep(wait).await;
    let status = StatusCode::from_u16(status).unwrap();
    match status.as_u16() {
        200 => streamed(&answer),
        // A failure that is tried again is tried at once, so a test doesn't wait out the backoff.
        _ => (status, [("retry-after", "0")], Json(answer)).into_response(),
    }
}

/// A whole chat completion as the chunks it would stream in.
fn pieces(answer: &Value) -> Vec<Value> {
    let choice = &answer["choices"][0];
    let message = &choice["message"];
    let chunk = |delta: Value| json!({"choices": [{"index": 0, "delta": delta}]});
    let text: Vec<char> = (message["content"].as_str().unwrap_or_default().chars()).collect();
    let (a, b) = text.split_at(text.len() / 2);
    let mut out: Vec<Value> = [a, b]
        .map(|part| chunk(json!({"content": part.iter().collect::<String>()})))
        .to_vec();
    for (i, call) in (message["tool_calls"].as_array().into_iter().flatten()).enumerate() {
        let mut call = call.clone();
        call["index"] = json!(i);
        out.push(chunk(json!({ "tool_calls": [call] })));
    }
    out.push(json!({"choices": [{"delta": {}, "finish_reason": choice["finish_reason"]}]}));
    out.push(json!({"choices": [], "usage": answer["usage"]}));
    out
}

/// A gpt-oss answer as vLLM v0.32.0 gives it: one `shell` tool call, or `content` when given,
/// with `reasoning` and usage 812/64 (768 cached).
pub fn gpt_oss(reasoning: &str, content: Option<&str>) -> Value {
    let message = match content {
        Some(c) => json!({"role": "assistant", "content": c, "reasoning": reasoning}),
        None => json!({"role": "assistant", "content": null, "reasoning": reasoning,
            "tool_calls": [{"id": "chatcmpl-tool-1", "type": "function",
                "function": {"name": "shell", "arguments": "{\"cmd\":\"gh pr list\"}"}}]}),
    };
    let finish = if content.is_some() {
        "stop"
    } else {
        "tool_calls"
    };
    json!({"id": "chatcmpl-1", "object": "chat.completion", "model": "openai/gpt-oss-120b",
        "choices": [{"index": 0, "finish_reason": finish, "message": message}],
        "usage": {"prompt_tokens": 812, "completion_tokens": 64, "total_tokens": 876,
                  "prompt_tokens_details": {"cached_tokens": 768}}})
}
