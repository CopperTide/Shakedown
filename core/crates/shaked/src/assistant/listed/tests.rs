//! OpenRouter's lists, as a small server on this machine gives them.

use std::time::Duration;

use axum::{extract::Path, http::HeaderMap, routing::get, Json, Router};
use serde_json::json;

use super::*;
use crate::providers::{Endpoint, ProviderConfig, Secret};

/// What the server answers for a model: its list, after a wait.
#[derive(Clone)]
pub struct Listing {
    pub list: Value,
    pub wait: Duration,
}

/// A server that answers each model's list as `listings` says (404 for others), and what it
/// was asked: the model and its `authorization` header. Its base URL, `…/v1`.
pub async fn serve(
    listings: HashMap<String, Listing>,
) -> (String, Arc<Mutex<Vec<(String, Option<String>)>>>) {
    let seen = Arc::new(Mutex::new(vec![]));
    let asked = seen.clone();
    let list = move |Path((author, slug)): Path<(String, String)>, headers: HeaderMap| {
        let (listings, seen) = (listings.clone(), asked.clone());
        async move {
            let model = format!("{author}/{slug}");
            let key = headers
                .get("authorization")
                .map(|v| v.to_str().unwrap().to_string());
            seen.lock().unwrap().push((model.clone(), key));
            let Some(Listing { list, wait }) = listings.get(&model).cloned() else {
                return Err(axum::http::StatusCode::NOT_FOUND);
            };
            tokio::time::sleep(wait).await;
            Ok(Json(list))
        }
    };
    let app = Router::new().route("/v1/models/{author}/{slug}/endpoints", get(list));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, seen)
}

/// The list of hosts with these prices per million tokens: input, output, and cache read and
/// write when given, as OpenRouter writes them (text, per token).
pub fn hosts(prices: &[(f64, f64, Option<f64>, Option<f64>)]) -> Value {
    let per_token = |p: f64| format!("{}", p / 1_000_000.0);
    let host = |(input, output, read, write): &(f64, f64, Option<f64>, Option<f64>)| {
        let mut pricing = json!({"prompt": per_token(*input), "completion": per_token(*output),
            "request": "0"});
        if let Some(read) = read {
            pricing["input_cache_read"] = json!(per_token(*read));
        }
        if let Some(write) = write {
            pricing["input_cache_write"] = json!(per_token(*write));
        }
        json!({"provider_name": "Host", "pricing": pricing})
    };
    json!({"data": {"endpoints": prices.iter().map(host).collect::<Vec<_>>()}})
}

/// `name` on OpenRouter at `base`, with a key.
pub fn routed(base: &str, name: &str) -> Model {
    let config = ProviderConfig {
        openrouter: Endpoint::new(base, Some(Secret::new("sk-or-secret"))),
        ..ProviderConfig::default()
    };
    Model {
        provider: config.resolve(Some(OPENROUTER)).unwrap(),
        name: name.into(),
        effort: "medium",
        hosts: &[],
    }
}

/// `name` priced from a list of hosts with `prices`, as a question finds it.
pub async fn priced(name: &str, prices: &[(f64, f64, Option<f64>, Option<f64>)]) -> Model {
    let list = Listing {
        list: hosts(prices),
        wait: Duration::ZERO,
    };
    let (base, _) = serve(HashMap::from([(name.to_string(), list)])).await;
    let model = routed(&base, name);
    load(&reqwest::Client::new(), [&model]).await;
    assert!(price(&model).is_some(), "{name} is priced");
    model
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// Each kind of price is the highest of any host; a host without a cache price charges the
/// table's multiple of its own input.
#[tokio::test]
async fn a_model_is_priced_at_its_dearest_hosts() {
    let cheap = (0.60, 2.50, Some(0.15), None);
    let dear = (4.60, 23.00, None, None);
    let model = priced("moonshotai/kimi-k3", &[cheap, dear]).await;
    let p = price(&model).unwrap();
    assert!(close(p.input_per_mtok, 4.6) && close(p.output_per_mtok, 23.0));
    assert!(close(p.cache_read_per_mtok.unwrap(), 0.46), "{p:?}");
    assert!(close(p.cache_write_per_mtok.unwrap(), 5.75), "{p:?}");
    let listed = priced("acme/cached", &[(1.0, 2.0, Some(0.3), Some(2.0))]).await;
    let p = price(&listed).unwrap();
    assert!(
        close(p.cache_read_per_mtok.unwrap(), 0.3) && close(p.cache_write_per_mtok.unwrap(), 2.0)
    );
}

/// Lists that are odd, by the model they are for: a price missing, zero, negative, above
/// $1,000 a million, a number rather than text, or no number; no host; another shape; and a
/// list that comes after five seconds.
fn odd_listings() -> HashMap<String, Listing> {
    let host = |prompt: Value, completion: Value| json!({"data": {"endpoints": [{"pricing": {"prompt": prompt, "completion": completion}}]}});
    let missing = json!({"data": {"endpoints": [{"pricing": {"prompt": "0.000001"}}]}});
    let lists = [
        ("a/missing", missing),
        ("a/zero", host(json!("0"), json!("0.00001"))),
        ("a/negative", host(json!("-0.000001"), json!("0.00001"))),
        ("a/absurd", host(json!("0.000001"), json!("0.01"))),
        ("a/number", host(json!(0.000001), json!(0.00001))),
        ("a/text", host(json!("cheap"), json!("0.00001"))),
        ("a/empty", json!({"data": {"endpoints": []}})),
        ("a/shape", json!({"data": "nothing"})),
        ("a/negcache", hosts(&[(1.0, 2.0, Some(-1.0), None)])),
        ("a/slow", hosts(&[(1.0, 2.0, None, None)])),
    ];
    let wait = |name: &str| Duration::from_secs(5 * u64::from(name == "a/slow"));
    (lists.into_iter())
        .map(|(name, list)| {
            (
                name.to_string(),
                Listing {
                    list,
                    wait: wait(name),
                },
            )
        })
        .collect()
}

/// A list that is missing, slow or odd leaves the model unpriced, as before; the question
/// waits two seconds at most for all of them.
#[tokio::test]
async fn an_odd_or_missing_list_leaves_the_model_as_before() {
    let listings = odd_listings();
    let names: Vec<String> = (listings.keys().cloned())
        .chain(["a/unlisted".into()])
        .collect();
    let (base, _) = serve(listings).await;
    let models: Vec<Model> = names.iter().map(|n| routed(&base, n)).collect();
    let started = Instant::now();
    load(&reqwest::Client::new(), &models).await;
    assert!(
        started.elapsed() < Duration::from_millis(2_500),
        "{:?}",
        started.elapsed()
    );
    for model in &models {
        assert!(price(model).is_none(), "{}", model.name);
    }
}

/// The list is public: no key is sent for it. It is asked for once an hour, not for each
/// question, and only for a model of OpenRouter without a price of its own.
#[tokio::test]
async fn only_an_unpriced_model_of_openrouter_is_looked_up_without_a_key() {
    let list = Listing {
        list: hosts(&[(1.0, 2.0, None, None)]),
        wait: Duration::ZERO,
    };
    let listings = HashMap::from([
        ("b/fresh".to_string(), list.clone()),
        ("anthropic/claude-opus-5.5".to_string(), list.clone()),
    ]);
    let (base, seen) = serve(listings).await;
    let fresh = routed(&base, "b/fresh");
    let mut local = routed(&base, "b/fresh:nitro");
    local.provider.kind = ProviderKind::Local;
    let mut openai = routed(&base, "b/fresh");
    openai.provider.id = "openai".into();
    let claude = routed(&base, "anthropic/claude-opus-5.5");
    let http = reqwest::Client::new();
    for _ in 0..3 {
        load(&http, [&fresh, &local, &openai, &claude]).await;
    }
    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen, [("b/fresh".to_string(), None)]);
    assert!(price(&fresh).is_some());
    assert!(price(&local).is_none() && price(&openai).is_none() && price(&claude).is_none());
    let variant = routed(&base, "b/fresh:nitro");
    assert_eq!(
        price(&variant),
        price(&fresh),
        "a variant is priced as its model"
    );
}
