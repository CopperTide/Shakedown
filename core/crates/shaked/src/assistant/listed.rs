//! OpenRouter's own prices for a model the built-in table (`docs/prices.toml`) doesn't have.
//!
//! OpenRouter lists the hosts that serve a model and what each charges
//! (`GET <base>/models/<author>/<slug>/endpoints`, a public list: no key is sent). The limit
//! counts such a model at the highest price of any listed host, for input, output, cache reads
//! and cache writes, so it holds whichever host answers. A host that lists no cache price is
//! taken to charge as the table says then: a cache write at 1.25 times its input, a cache read
//! at 0.1 times. What OpenRouter reports a call cost still settles that call.
//!
//! A list is asked for again after an hour; a price found once counts until a new one is found,
//! so it can't lapse in the middle of a question, and a failed fetch never takes it away. A
//! failed fetch is tried again after [`RETRY`]. A host with an odd price (missing, zero,
//! negative or above [`ABSURD`]) may hide a dearer one, so beside it each kind of price is the
//! dearer of the other hosts' highest and the table's stand-in for an unknown price (Claude
//! Fable's). A question waits for the lists of the models that may answer it, at most
//! [`PATIENCE`], beside its other first work; a router's list is asked for in the background, so
//! a question never waits for it. A list that isn't there by then, or has no host that isn't odd,
//! leaves the model priced as before: at the stand-in. A model with a price of its own in the
//! table, one on a server the person runs (`local:<name>`), and one of any other provider are
//! never looked up.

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
/// The most a million tokens of any kind may cost, in dollars: twenty times Claude Fable's
/// output, nearly four times the dearest of the table; a higher price is taken for a wrong list.
const ABSURD: f64 = 1_000.0;
/// What a cache write and a cache read cost when a host lists none, times its input price.
const CACHE_WRITE: f64 = 1.25;
const CACHE_READ: f64 = 0.1;

/// What was found for a model: when it was last asked for, the last price found, and whether
/// that fetch failed.
struct Found {
    at: Instant,
    price: Option<Arc<Price>>,
    failed: bool,
}

impl Found {
    /// True while it needn't be asked for again.
    fn fresh(&self) -> bool {
        let lasts = match self.failed {
            false => FRESH,
            true => RETRY,
        };
        self.at.elapsed() < lasts
    }
}

static FOUND: LazyLock<Mutex<HashMap<String, Found>>> = LazyLock::new(Mutex::default);

/// The last price OpenRouter listed for `model`, if one was found.
pub fn price(model: &Model) -> Option<Arc<Price>> {
    let found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    found.get(&key(model)?)?.price.clone()
}

/// Finds the prices a question needs: those of the models that may answer it (`answering`),
/// within [`PATIENCE`]; those of its `routers` in the background. A question never waits for a
/// router's price, and a router without one is priced as before until it comes.
pub async fn load_for(http: &reqwest::Client, answering: &[&Model], routers: &[Model]) {
    let answers = |r: &Model| answering.iter().any(|m| key(m) == key(r));
    let routers: Vec<Model> = (routers.iter())
        .filter(|r| wants(r) && !answers(r))
        .cloned()
        .collect();
    if !routers.is_empty() {
        let http = http.clone();
        tokio::spawn(async move { load(&http, &routers).await });
    }
    load(http, answering.iter().copied()).await;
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
        let before = all.remove(&key).and_then(|f| f.price);
        let found = Found {
            at: Instant::now(),
            failed: price.is_none(),
            price: price.map(Arc::new).or(before),
        };
        all.insert(key, found);
    }
}

/// True for a model OpenRouter's list should price, and that wasn't asked for lately.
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

/// The list of `model`'s hosts, as one price; `None` when it can't be had or no host in it
/// lists good prices.
async fn fetch(http: &reqwest::Client, model: &Model) -> Option<Price> {
    let url = format!("{}/endpoints", key(model)?);
    // A public list: no key is sent, to OpenRouter or to anyone else.
    let response = http.get(url).timeout(PATIENCE).send().await.ok()?;
    let body: Value = response.error_for_status().ok()?.json().await.ok()?;
    let Some(price) = highest(&body["data"]["endpoints"]) else {
        eprintln!(
            "shaked: OpenRouter's list of prices for {} looks wrong, so the assistant's limit \
             keeps the last price it found for it, or prices it like Claude Fable",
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

/// The highest of the hosts' prices, each kind on its own; beside a host with an odd price, at
/// least the stand-in's (Claude Fable's). `None` when no host lists good prices.
fn highest(endpoints: &Value) -> Option<Price> {
    let hosts: Vec<Option<Rates>> = endpoints.as_array()?.iter().map(rates).collect();
    let good = hosts.iter().flatten().copied();
    let mut highest = good.reduce(dearer)?;
    if hosts.contains(&None) {
        highest = dearer(highest, stand_in()?);
    }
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

/// Each kind of price, the dearer of `a`'s and `b`'s.
fn dearer(a: Rates, b: Rates) -> Rates {
    std::array::from_fn(|i| a[i].max(b[i]))
}

/// The prices of the table's stand-in for an unknown price (Claude Fable's), with its cache
/// prices as [`rates`] reads a host's.
fn stand_in() -> Option<Rates> {
    let p = crate::prices::table().stand_in()?;
    let cached = |listed: Option<f64>, times: f64| listed.unwrap_or(p.input_per_mtok * times);
    Some([
        p.input_per_mtok,
        p.output_per_mtok,
        cached(p.cache_write_per_mtok, CACHE_WRITE),
        cached(p.cache_read_per_mtok, CACHE_READ),
    ])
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
