//! OpenRouter's decisions API (`POST /alpha/decisions`, beside `/v1`) on the scripted server:
//! what it was asked, in its exact bytes, and what it answers. Until it is told, it answers 404.
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::Router;
use serde_json::{json, Value};

/// The cost each whole answer reports: its [`INPUT`] tokens at $0.042 a million. It must be
/// below the most a request can cost (a token for each byte), or it isn't believed.
pub const COST: f64 = 0.0000252;
/// The input tokens each whole answer reports: a token for three bytes of a small request.
pub const INPUT: i64 = 600;

/// A request as it came.
#[derive(Debug, Clone)]
pub struct Asked {
    pub authorization: Option<String>,
    pub text: String,
    /// When it arrived.
    pub at: Instant,
}

impl Asked {
    pub fn body(&self) -> Value {
        serde_json::from_str(&self.text).unwrap()
    }
}

/// What it answers.
#[derive(Debug, Clone)]
pub enum Reply {
    /// This status and body, as text.
    Text(u16, String),
    /// The same after a while.
    After(Duration, Box<Reply>),
    /// The start of an answer, then a broken connection.
    Dropped,
}

pub type Answerer = Arc<dyn Fn(&Value) -> Reply + Send + Sync>;

#[derive(Clone, Default)]
pub struct Decisions {
    seen: Arc<Mutex<Vec<Asked>>>,
    answerer: Arc<Mutex<Option<Answerer>>>,
}

impl Decisions {
    /// Answers each request from now on with what `answerer` gives for its body.
    pub fn answer(&self, answerer: impl Fn(&Value) -> Reply + Send + Sync + 'static) {
        *self.answerer.lock().unwrap() = Some(Arc::new(answerer));
    }

    pub fn seen(&self) -> Vec<Asked> {
        self.seen.lock().unwrap().clone()
    }

    pub fn router(&self) -> Router {
        Router::new()
            .route("/alpha/decisions", post(decide))
            .with_state(self.clone())
    }
}

async fn decide(State(d): State<Decisions>, headers: HeaderMap, text: String) -> Response {
    let body = serde_json::from_str(&text).unwrap_or_default();
    let authorization = headers.get("authorization").and_then(|v| v.to_str().ok());
    let authorization = authorization.map(str::to_string);
    d.seen.lock().unwrap().push(Asked {
        authorization,
        text,
        at: Instant::now(),
    });
    let answerer = d.answerer.lock().unwrap().clone();
    let reply = match answerer {
        Some(answerer) => answerer(&body),
        None => Reply::Text(404, "{}".into()),
    };
    sent(reply).await
}

/// `reply` as it is sent, after its waits.
pub async fn sent(mut reply: Reply) -> Response {
    while let Reply::After(wait, then) = reply {
        tokio::time::sleep(wait).await;
        reply = *then;
    }
    match reply {
        Reply::Text(status, body) => (StatusCode::from_u16(status).unwrap(), body).into_response(),
        _ => dropped(),
    }
}

fn dropped() -> Response {
    let broken = std::io::Error::other("the host broke off");
    let parts = futures_util::stream::iter([Ok("{\"model\":".to_string()), Err(broken)]);
    Body::from_stream(parts).into_response()
}

/// A whole answer with `answers`.
pub fn whole(answers: Value) -> Value {
    json!({"model": "typesafe/jev-1.14-20261014", "answers": answers, "id": "gen-1",
        "provider": "TypeSafe", "usage": {"input_tokens": INPUT, "output_tokens": 40,
            "cost": COST, "is_byok": false}})
}

pub fn ok(body: &Value) -> Reply {
    Reply::Text(200, body.to_string())
}

/// An answer to each yes-or-no question: what `p` gives for its name.
pub fn nouls(body: &Value, p: impl Fn(&str) -> f64) -> Value {
    let asked = body["questions"].as_object().unwrap().keys();
    let one = |name: &String| (name.clone(), json!({"type": "noul", "noul": p(name)}));
    asked.map(one).collect::<serde_json::Map<_, _>>().into()
}

/// The answer that chooses `choice` with probability 0.9.
pub fn chooses(body: &Value, choice: &str) -> Value {
    let options = body["questions"]["skill"]["criteria"].as_object().unwrap();
    let p = |name: &String| if name == choice { 0.9 } else { 0.1 };
    let probabilities: Value = (options.keys())
        .map(|name| (name.clone(), json!(p(name))))
        .collect::<serde_json::Map<_, _>>()
        .into();
    json!({"skill": {"type": "choice", "choice": choice, "probabilities": probabilities,
        "confidence": 0.8}})
}
