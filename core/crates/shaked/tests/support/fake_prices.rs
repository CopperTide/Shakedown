//! OpenRouter's list of the hosts that serve a model, with their prices
//! (`GET …/v1/models/<author>/<slug>/endpoints`), on the scripted server: what it was asked, and
//! what it answers. A model it wasn't told of is answered 404, as OpenRouter does.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use serde_json::{json, Value};

use super::fake_decisions::{sent, Reply};

/// A request for a model's list, as it came.
#[derive(Debug, Clone)]
pub struct Listed {
    pub model: String,
    pub authorization: Option<String>,
}

#[derive(Clone, Default)]
pub struct Prices {
    seen: Arc<Mutex<Vec<Listed>>>,
    lists: Arc<Mutex<HashMap<String, Reply>>>,
}

impl Prices {
    /// Answers the list of `model` (`author/slug`) with `reply` from now on.
    pub fn list(&self, model: &str, reply: Reply) {
        self.lists.lock().unwrap().insert(model.into(), reply);
    }

    pub fn seen(&self) -> Vec<Listed> {
        self.seen.lock().unwrap().clone()
    }

    pub fn router(&self) -> Router {
        Router::new()
            .route("/v1/models/{author}/{slug}/endpoints", get(endpoints))
            .with_state(self.clone())
    }
}

async fn endpoints(
    State(p): State<Prices>,
    Path((author, slug)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let model = format!("{author}/{slug}");
    let authorization = headers.get("authorization").and_then(|v| v.to_str().ok());
    p.seen.lock().unwrap().push(Listed {
        model: model.clone(),
        authorization: authorization.map(str::to_string),
    });
    let reply = p.lists.lock().unwrap().get(&model).cloned();
    sent(reply.unwrap_or(Reply::Text(404, "{\"error\":{\"code\":404}}".into()))).await
}

/// One host's prices in dollars per million tokens: input, output, cache read and cache write,
/// a cache price left out when `None`.
pub type HostPrice = (f64, f64, Option<f64>, Option<f64>);

/// The list of `model`'s hosts as OpenRouter gives it, with each host's `prices`. OpenRouter
/// writes prices as strings, per token.
pub fn hosts(model: &str, prices: &[HostPrice]) -> Reply {
    let per_token = |p: f64| format!("{}", p / 1_000_000.0);
    let host = |(i, (input, output, read, write)): (usize, &HostPrice)| {
        let mut pricing = json!({"prompt": per_token(*input), "completion": per_token(*output),
            "request": "0", "image": "0"});
        if let Some(read) = read {
            pricing["input_cache_read"] = json!(per_token(*read));
        }
        if let Some(write) = write {
            pricing["input_cache_write"] = json!(per_token(*write));
        }
        json!({"name": format!("Host {i} | {model}"), "provider_name": format!("Host {i}"),
            "context_length": 262_144, "pricing": pricing, "status": 0})
    };
    let endpoints: Vec<Value> = prices.iter().enumerate().map(host).collect();
    let list = json!({"data": {"id": model, "name": model, "endpoints": endpoints}});
    Reply::Text(200, list.to_string())
}
