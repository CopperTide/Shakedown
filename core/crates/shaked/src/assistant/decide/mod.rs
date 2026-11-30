//! Decision models. One answers fixed questions about a state with probabilities, and writes no
//! text. It is asked through OpenRouter's decisions API, with the caller's own OpenRouter key
//! and base URL; without a key of their own, nothing here happens.
//!
//! - [`call`]: a call's questions and its exact bytes, and how strictly its answers are read.
//! - [`run`]: a failed run as the state of its step checks.
//! - [`checks`]: the questions on each step, their calls, and the hints made of the answers.
//! - [`windows`]: the parts of a run too long for one state.
//! - [`skill`]: which skill fits a question.
//!
//! The API is alpha. Anything unexpected in an answer makes the whole call no answer, and no
//! failure here ever stops a question: it goes on as if there were no decision model.
//!
//! **Text in a state is data.** A step of a run, or the description of a project's skill, may
//! try to steer the answers. At worst it gets a wrong hint or a wrong skill: answers are only
//! names we offered and numbers, they start no action, and evidence is always looked up in the
//! run's record, where no hint is.
//!
//! What was measured, and how this differs from it, is in [`checks`] and [`skill`].

mod call;
pub mod checks;
pub mod run;
pub mod skill;
mod windows;

use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

use serde_json::Value;

use super::{
    llm::{self, Usage},
    spending::{Hold, Spending},
};
use crate::providers::{Provider, ProviderConfig, OPENROUTER};
use call::{Answers, Call};

/// The decision model, and what it is called for the person. Never a `:free` one: a free host
/// may keep what it is sent.
pub const MODEL: &str = "typesafe/jev-1.14";
pub const NAME: &str = "Jev";
/// What [`MODEL`]'s input costs. Its output is free.
const USD_PER_MTOK: f64 = 0.042;
/// The most tokens [`MODEL`] reads: no call can be billed for more.
const MAX_INPUT: usize = 262_144;
/// Where decisions are made, under OpenRouter's base URL without its `/v1`.
const PATH: &str = "alpha/decisions";
/// The most of an answer that is read, in bytes: far more than the answers to a whole call.
const MAX_ANSWER: usize = 256 * 1024;

/// The decision model as `provider:model`, as settings and usage name one.
pub fn label() -> String {
    format!("{OPENROUTER}:{MODEL}")
}

/// The decision model on the caller's own OpenRouter key.
#[derive(Debug, Clone)]
pub struct Decider {
    provider: Provider,
}

impl Decider {
    /// `None` without an OpenRouter key. A key that is lent comes with limits that this API
    /// can't be held to, and it isn't the caller's own.
    pub fn of(config: &ProviderConfig) -> Option<Decider> {
        let mut provider = config.resolve(Some(OPENROUTER)).ok()?;
        if provider.unavailable().is_some() || provider.cap.is_some() {
            return None;
        }
        let base = provider.endpoint.base.trim_end_matches('/');
        provider.endpoint.base = base.strip_suffix("/v1").unwrap_or(base).to_string();
        Some(Decider { provider })
    }

    /// The base URL it is asked at.
    fn base(&self) -> &str {
        &self.provider.endpoint.base
    }

    /// The version of the model that last answered at this base since shaked started, as the
    /// model said it (`typesafe/jev-1.14-20261014`).
    fn latest(&self) -> Option<String> {
        let latest = LATEST.lock().unwrap_or_else(|e| e.into_inner());
        latest.get(self.base()).cloned()
    }

    /// The answers to `call` within `limit`; `None` when there are none to trust, or when the
    /// question can't pay for it. It is tried once. It first holds the most it can cost; its
    /// reported cost then takes that place, as for any helper's call.
    async fn ask(
        &self,
        http: &reqwest::Client,
        call: &Call,
        (spending, limit): (&Spending, Duration),
    ) -> Option<Given> {
        let hold = spending.hold_decision(most(call.body().len()))?;
        let asking = self.ask_once(http, call, hold);
        tokio::time::timeout(limit, asking).await.ok()?
    }

    async fn ask_once(&self, http: &reqwest::Client, call: &Call, hold: Hold) -> Option<Given> {
        let started = Instant::now();
        let request = (self.provider.raw_post(http, PATH))
            .header("content-type", "application/json")
            .body(call.body().to_string());
        let response = match llm::opened(request).await {
            Ok(response) => response,
            Err(why) => {
                hold.ended(Err(&why));
                return None;
            }
        };
        // Until its cost is known, the hold keeps its estimate.
        let mut given = read(response).await?;
        settle(hold, usage(&given, started)?)?;
        let version = given["model"].as_str().filter(|m| is_ours(m))?.to_string();
        let answers = call.answers(given["answers"].take())?;
        (LATEST.lock().unwrap_or_else(|e| e.into_inner()))
            .insert(self.base().to_string(), version.clone());
        Some(Given { answers, version })
    }
}

/// The version of the model that last answered at each base URL, since shaked started.
static LATEST: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Mutex::default);

/// Answers, and the model that gave them, with the date of its version when it said one.
struct Given {
    answers: Answers,
    version: String,
}

/// Puts the cost `used` reports in the place of `hold`'s estimate; `None`, keeping the estimate,
/// when it reports more than the call can cost: then nothing in the answer is trusted.
fn settle(hold: Hold, used: Usage) -> Option<()> {
    if used.cost_usd > hold.most() {
        eprintln!(
            "shaked: the decision model reported ${} for a call that can cost at most ${:.6}; \
             its answers are not used, and the call counts at that most",
            used.cost_usd,
            hold.most()
        );
        return None;
    }
    hold.settle(&used);
    Some(())
}

/// The most a call of `bytes` can cost: a token is at least one byte, and the model reads no
/// more than [`MAX_INPUT`]. (Its own count was one token for 2.7 to 3.3 bytes in our requests.)
fn most(bytes: usize) -> f64 {
    bytes.min(MAX_INPUT) as f64 * USD_PER_MTOK / 1_000_000.0
}

/// The body of an answer as JSON, of at most [`MAX_ANSWER`] bytes.
async fn read(mut response: reqwest::Response) -> Option<Value> {
    let mut body = vec![];
    while let Some(chunk) = response.chunk().await.ok()? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_ANSWER {
            return None;
        }
    }
    serde_json::from_slice(&body).ok()
}

/// What a call used; `None` when it doesn't say what it cost.
fn usage(given: &Value, started: Instant) -> Option<Usage> {
    let used = &given["usage"];
    let cost = used["cost"].as_f64().filter(|c| *c >= 0.0)?;
    let tokens = |key: &str| used[key].as_i64().unwrap_or(0).max(0);
    Some(Usage {
        calls: 1,
        input_tokens: tokens("input_tokens"),
        output_tokens: tokens("output_tokens"),
        cost_usd: cost,
        // It reports no cached tokens, so no saving is claimed.
        uncached_cost_usd: cost,
        seconds: started.elapsed().as_secs_f64(),
        ..Usage::default()
    })
}

/// True for [`MODEL`], also with the date of its version (`typesafe/jev-1.14-20261014`).
fn is_ours(model: &str) -> bool {
    let version = |v: &str| v.len() > 1 && v[1..].bytes().all(|b| b.is_ascii_digit());
    match model.strip_prefix(MODEL) {
        Some("") => true,
        Some(rest) => rest.starts_with('-') && version(rest),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::{Endpoint, Secret};

    fn config(base: &str, key: bool) -> ProviderConfig {
        let key = key.then(|| Secret::new("k"));
        ProviderConfig {
            openrouter: Endpoint::new(base, key),
            ..ProviderConfig::default()
        }
    }

    /// The decisions API is beside `/v1`, under the base URL the caller set.
    #[test]
    fn it_is_asked_only_with_the_callers_key_at_their_own_base() {
        assert!(Decider::of(&config("https://openrouter.ai/api/v1", false)).is_none());
        for (base, url) in [
            (
                "https://openrouter.ai/api/v1",
                "https://openrouter.ai/api/alpha/decisions",
            ),
            (
                "https://mine.example/api/v1/",
                "https://mine.example/api/alpha/decisions",
            ),
            (
                "https://mine.example/or",
                "https://mine.example/or/alpha/decisions",
            ),
        ] {
            let decider = Decider::of(&config(base, true)).unwrap();
            let request = decider.provider.raw_post(&reqwest::Client::new(), PATH);
            let request = request.build().unwrap();
            assert_eq!(request.url().as_str(), url);
            assert_eq!(request.headers()["authorization"], "Bearer k");
            assert_eq!(label(), "openrouter:typesafe/jev-1.14");
        }
    }

    /// No free host, which may keep what it is sent; and the price the limit counts with.
    #[test]
    fn the_model_is_a_paid_one_at_its_listed_price() {
        assert!(!MODEL.ends_with(":free"));
        assert!((most(10_000) - 0.000_42).abs() < 1e-12);
        assert_eq!(
            most(1_000_000),
            most(MAX_INPUT),
            "no more than its context holds"
        );
    }

    #[test]
    fn an_answer_of_another_model_is_not_ours() {
        assert!(is_ours("typesafe/jev-1.14") && is_ours("typesafe/jev-1.14-20261014"));
        for other in [
            "typesafe/jev-1.15",
            "typesafe/jev-1.14:free",
            "typesafe/jev-1.14-mini",
            "typesafe/jev-1.14-",
            "typesafe/jev-1.140",
            "",
        ] {
            assert!(!is_ours(other), "{other}");
        }
    }

    /// A cost that isn't one leaves the estimate in place.
    #[test]
    fn only_a_reported_cost_is_settled() {
        let now = Instant::now();
        let used = |cost: Value| usage(&serde_json::json!({"usage": {"cost": cost}}), now);
        assert_eq!(used(serde_json::json!(0.25)).unwrap().cost_usd, 0.25);
        for bad in [serde_json::json!(-1), serde_json::json!("0.1"), Value::Null] {
            assert!(used(bad).is_none());
        }
        assert!(usage(&Value::Null, now).is_none());
    }
}
