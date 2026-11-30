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
pub async fn serve(listings: HashMap<String, Listing>) -> (String, Asked) {
    serve_changing(Arc::new(Mutex::new(listings))).await
}

/// What the server was asked: the model and its `authorization` header.
pub type Asked = Arc<Mutex<Vec<(String, Option<String>)>>>;

/// The same, answering from `listings` as they are when asked.
pub async fn serve_changing(listings: Arc<Mutex<HashMap<String, Listing>>>) -> (String, Asked) {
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
            let listing = listings.lock().unwrap().get(&model).cloned();
            let Some(Listing { list, wait }) = listing else {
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
/// list that comes after a minute.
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
    let wait = |name: &str| Duration::from_secs(60 * u64::from(name == "a/slow"));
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
/// waits two seconds at most for all of them, not for the list that takes a minute. (The bound
/// leaves a busy machine three seconds more.)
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
    let waited = started.elapsed();
    assert!(waited < PATIENCE + Duration::from_secs(3), "{waited:?}");
    for model in &models {
        assert!(price(model).is_none(), "{}", model.name);
    }
}

/// Makes what was found for `model` as old as `age`.
fn aged(model: &Model, age: Duration) {
    let mut all = FOUND.lock().unwrap();
    let found = all.get_mut(&key(model).unwrap()).unwrap();
    found.at = Instant::now().checked_sub(age).unwrap();
}

/// A price found once still counts after the hour, while it is asked for again; a fetch that
/// fails then keeps it, and is tried again only after a minute.
#[tokio::test]
async fn a_price_found_once_is_kept_when_its_list_goes_wrong() {
    let list = Listing {
        list: hosts(&[(1.0, 2.0, None, None)]),
        wait: Duration::ZERO,
    };
    let lists = Arc::new(Mutex::new(HashMap::from([("c/kept".to_string(), list)])));
    let (base, seen) = serve_changing(lists.clone()).await;
    let model = routed(&base, "c/kept");
    let http = reqwest::Client::new();
    load(&http, [&model]).await;
    let first = price(&model).unwrap();
    lists.lock().unwrap().clear();
    aged(&model, FRESH + Duration::from_secs(1));
    assert_eq!(price(&model), Some(first.clone()), "an hour old");
    load(&http, [&model]).await;
    assert_eq!(seen.lock().unwrap().len(), 2, "asked for again");
    assert_eq!(price(&model), Some(first.clone()), "after a failed fetch");
    load(&http, [&model]).await;
    assert_eq!(seen.lock().unwrap().len(), 2, "not again within a minute");
    aged(&model, RETRY + Duration::from_secs(1));
    load(&http, [&model]).await;
    assert_eq!(seen.lock().unwrap().len(), 3, "again after a minute");
    assert_eq!(price(&model), Some(first));
}

/// The price `list` gives a model of its own.
async fn price_of(name: &str, list: Value) -> Option<Arc<Price>> {
    let listing = Listing {
        list,
        wait: Duration::ZERO,
    };
    let (base, _) = serve(HashMap::from([(name.to_string(), listing)])).await;
    let model = routed(&base, name);
    load(&reqwest::Client::new(), [&model]).await;
    price(&model)
}

/// A host with an odd price beside good ones: each kind is priced at the dearer of the good
/// hosts' highest and the table's dearest model (Fable: $10, $50, $12.50 and $0.25).
#[tokio::test]
async fn an_odd_host_beside_good_ones_is_priced_at_the_dearer_of_them_and_the_table() {
    let with_odd = |prices: &[(f64, f64, Option<f64>, Option<f64>)]| {
        let mut list = hosts(prices);
        let odd = json!({"pricing": {"prompt": "-1", "completion": "-1"}});
        list["data"]["endpoints"].as_array_mut().unwrap().push(odd);
        list
    };
    let dear = price_of("d/dear", with_odd(&[(150.0, 600.0, None, None)])).await;
    let dear = dear.expect("priced");
    assert!(close(dear.input_per_mtok, 150.0) && close(dear.output_per_mtok, 600.0));
    assert!(close(dear.cache_write_per_mtok.unwrap(), 187.5), "{dear:?}");
    assert!(close(dear.cache_read_per_mtok.unwrap(), 15.0), "{dear:?}");
    let cheap = price_of("d/cheap", with_odd(&[(0.60, 2.50, Some(0.15), None)])).await;
    let cheap = cheap.expect("priced");
    assert!(close(cheap.input_per_mtok, 10.0) && close(cheap.output_per_mtok, 50.0));
    assert!(
        close(cheap.cache_write_per_mtok.unwrap(), 12.5),
        "{cheap:?}"
    );
    assert!(close(cheap.cache_read_per_mtok.unwrap(), 0.25), "{cheap:?}");
}

/// Without an odd host the price is the hosts' own highest, as before, however cheap.
#[tokio::test]
async fn good_hosts_alone_are_priced_as_before() {
    let list = hosts(&[(0.60, 2.50, Some(0.15), None), (0.80, 3.00, None, None)]);
    let p = price_of("d/good", list).await.expect("priced");
    assert!(close(p.input_per_mtok, 0.8) && close(p.output_per_mtok, 3.0));
    assert!(close(p.cache_read_per_mtok.unwrap(), 0.15), "{p:?}");
    assert!(close(p.cache_write_per_mtok.unwrap(), 1.0), "{p:?}");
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
