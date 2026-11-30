//! OpenRouter's own prices for a model the built-in table (`docs/prices.toml`) doesn't have.
//!
//! OpenRouter lists the hosts that serve a model and what each charges
//! (`GET <base>/models/<author>/<slug>/endpoints`, a public list: no key is sent). The limit
//! counts such a model at the highest price of any listed host, for input, output, cache reads
//! and cache writes, so it holds whichever host answers. A host that lists no cache price is
//! taken to charge as the table says then: a cache write at 1.25 times its input, a cache read
//! at 0.1 times. What OpenRouter reports a call cost still settles that call.
//!
//! A list is kept in memory for an hour. One that can't be had within [`PATIENCE`], or that is
//! odd (a price missing, zero, negative or above [`ABSURD`]), leaves the model priced as before:
//! like the dearest model of the table. A failed fetch is tried again after [`RETRY`]. A model
//! with a price of its own in the table, one on a server the person runs (`local:<name>`), and
//! one of any other provider are never looked up.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use futures_util::future::join_all;
use serde_json::Value;

use super::{llm::Model, models::list_price};
use crate::{
    prices::Price,
    providers::{ProviderKind, OPENROUTER},
};

/// How long a list is used.
const FRESH: Duration = Duration::from_secs(60 * 60);
/// How long after a failed fetch it is tried again.
const RETRY: Duration = Duration::from_secs(60);
/// The longest a question waits for the lists, all of them together.
pub const PATIENCE: Duration = Duration::from_secs(2);
/// The most a million tokens of any kind may cost, in dollars. Twenty times the dearest output
/// of the table; a higher price is taken for a wrong list.
const ABSURD: f64 = 1_000.0;
/// What a cache write and a cache read cost when a host lists none, times its input price.
const CACHE_WRITE: f64 = 1.25;
const CACHE_READ: f64 = 0.1;

/// What was found for a model, and when.
struct Found {
    at: Instant,
    price: Option<Arc<Price>>,
}

impl Found {
    fn fresh(&self) -> bool {
        let lasts = match self.price {
            Some(_) => FRESH,
            None => RETRY,
        };
        self.at.elapsed() < lasts
    }
}

static FOUND: LazyLock<Mutex<HashMap<String, Found>>> = LazyLock::new(Mutex::default);

/// The price OpenRouter lists for `model`, if it was found within the hour.
pub fn price(model: &Model) -> Option<Arc<Price>> {
    let found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    let found = found.get(&key(model)?).filter(|f| f.fresh())?;
    found.price.clone()
}

/// Finds the price of each of `models` that has none of its own and none found in the hour,
/// all at once, within [`PATIENCE`]: what isn't there by then is priced as before.
pub async fn load<'m>(http: &reqwest::Client, models: impl IntoIterator<Item = &'m Model>) {
    let mut keys = HashSet::new();
    let wanted: Vec<&Model> = (models.into_iter())
        .filter(|m| wants(m) && keys.insert(key(m)))
        .collect();
    if wanted.is_empty() {
        return;
    }
    let fetches = wanted.iter().map(|m| fetch(http, m));
    let found = tokio::time::timeout(PATIENCE, join_all(fetches)).await;
    let found = found.unwrap_or_else(|_| vec![None; wanted.len()]);
    let mut all = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    for (model, price) in wanted.iter().zip(found) {
        let Some(key) = key(model) else { continue };
        let price = price.map(Arc::new);
        all.insert(
            key,
            Found {
                at: Instant::now(),
                price,
            },
        );
    }
}

/// True for a model OpenRouter's list should price, and that has no price found in the hour.
fn wants(model: &Model) -> bool {
    let found = || {
        let all = FOUND.lock().unwrap_or_else(|e| e.into_inner());
        key(model).and_then(|k| all.get(&k).map(Found::fresh)) == Some(true)
    };
    key(model).is_some() && list_price(model).is_none() && !found()
}

/// Where `model`'s price is kept: its base URL and its name, without a variant (`:nitro`);
/// `None` for a model that isn't OpenRouter's, or whose name isn't `author/slug`.
fn key(model: &Model) -> Option<String> {
    let provider = &model.provider;
    let routed = provider.id == OPENROUTER && provider.kind != ProviderKind::Local;
    let name = model.name.split(':').next().unwrap_or_default();
    let (author, slug) = name.split_once('/')?;
    let plain = |part: &str| !part.is_empty() && !part.contains(['/', '?', '#']);
    let base = provider.endpoint.base.trim_end_matches('/');
    (routed && plain(author) && plain(slug)).then(|| format!("{base}/models/{name}"))
}

/// The list of `model`'s hosts, as one price; `None` when it can't be had or is odd.
async fn fetch(http: &reqwest::Client, model: &Model) -> Option<Price> {
    let url = format!("{}/endpoints", key(model)?);
    // A public list: no key is sent, to OpenRouter or to anyone else.
    let response = http.get(url).timeout(PATIENCE).send().await.ok()?;
    let body: Value = response.error_for_status().ok()?.json().await.ok()?;
    let Some(price) = highest(&body["data"]["endpoints"]) else {
        eprintln!(
            "shaked: OpenRouter's list of prices for {} looks wrong, so the assistant's limit \
             prices it like the dearest model it knows",
            model.name
        );
        return None;
    };
    Some(Price {
        provider: OPENROUTER.into(),
        model: model.name.clone(),
        source: "OpenRouter's list of the model's hosts, the highest of their prices".into(),
        as_of: chrono::Utc::now().format("%Y-%m-%d").to_string(),
        ..price
    })
}

/// One host's prices, per million tokens: input, output, cache write, cache read.
type Rates = [f64; 4];

/// The highest of the hosts' prices, each kind on its own; `None` when there is no host or one
/// lists an odd price.
fn highest(endpoints: &Value) -> Option<Price> {
    let hosts: Option<Vec<Rates>> = endpoints.as_array()?.iter().map(rates).collect();
    let highest = hosts?
        .into_iter()
        .reduce(|a, b| std::array::from_fn(|i| a[i].max(b[i])))?;
    let [input, output, cache_write, cache_read] = highest;
    Some(Price {
        provider: String::new(),
        model: String::new(),
        input_per_mtok: input,
        output_per_mtok: output,
        cache_write_per_mtok: Some(cache_write),
        cache_read_per_mtok: Some(cache_read),
        long_context_above: None,
        long_input_per_mtok: None,
        long_output_per_mtok: None,
        source: String::new(),
        as_of: String::new(),
    })
}

/// What one host charges; `None` when a price is odd. Input and output must be listed and
/// above zero; a cache price that is missing or zero is the table's multiple of the input.
fn rates(host: &Value) -> Option<Rates> {
    let pricing = &host["pricing"];
    let per_million = |key: &str| -> Option<Option<f64>> {
        let Some(text) = pricing[key].as_str() else {
            return Some(None);
        };
        let p = text.trim().parse::<f64>().ok()? * 1_000_000.0;
        (p.is_finite() && (0.0..=ABSURD).contains(&p)).then_some(Some(p))
    };
    let input = per_million("prompt")?.filter(|p| *p > 0.0)?;
    let output = per_million("completion")?.filter(|p| *p > 0.0)?;
    let cached = |key: &str, times: f64| -> Option<f64> {
        let listed = per_million(key)?.filter(|p| *p > 0.0);
        Some(listed.unwrap_or(input * times))
    };
    let write = cached("input_cache_write", CACHE_WRITE)?;
    Some([
        input,
        output,
        write,
        cached("input_cache_read", CACHE_READ)?,
    ])
}

#[cfg(test)]
pub(super) mod tests;
