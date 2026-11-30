//! What one question has used so far: its own model calls, and those of the helpers and
//! subagents it starts.
//!
//! The limit holds before a call, not after: each model call first holds a cautious estimate of
//! what it may cost from the shared total, in one step, so calls made at the same time can't all
//! pass a check that only one of them fits. When the call ends its real cost takes the estimate's
//! place; a call that failed, was cut off or was stopped keeps its estimate, since what it was
//! billed isn't known. Helpers and subagents leave room for the answer's own last call.

use std::sync::{Arc, Mutex, MutexGuard};

use super::{
    llm::{Model, Usage},
    models::list_price,
};
use crate::prices::CallTokens;

/// The most the assistant's own model calls for one question may cost, in dollars, subagents
/// included. What the runs it starts cost is agreed to call by call.
pub const MAX_COST_USD: f64 = 3.0;
/// How many bytes of a prompt are taken as one token when nobody counted them. Text and JSON in
/// English take about four; three leaves room.
const BYTES_PER_TOKEN: usize = 3;

/// A question's running total, shared by everything that works on it. A part of it (a
/// subagent's) also keeps its own total.
#[derive(Clone, Default)]
pub struct Spending {
    all: Arc<Mutex<Spent>>,
    part: Option<Arc<Mutex<Usage>>>,
}

#[derive(Default)]
struct Spent {
    total: Usage,
    /// The part that went to routing, reading runs and subagents.
    helpers: Usage,
    /// The estimates of the calls under way.
    held: f64,
    /// What the answer keeps back for its own last call: no helper may use it.
    kept: f64,
}

impl Spent {
    fn fits(&self, cost: f64) -> bool {
        self.total.cost_usd + self.held + cost <= MAX_COST_USD
    }
}

impl Spending {
    fn spent(&self) -> MutexGuard<'_, Spent> {
        self.all.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A part of this total, such as a subagent's: what it adds counts here too.
    pub fn part(&self) -> Spending {
        Spending {
            all: self.all.clone(),
            part: Some(Arc::default()),
        }
    }

    /// Adds what a call used; `helper` when it wasn't the answer's own model call.
    pub fn add(&self, usage: &Usage, helper: bool) {
        self.book(usage, helper, 0.0);
    }

    /// Adds `usage` and lets go of `held`, in one step.
    fn book(&self, usage: &Usage, helper: bool, held: f64) {
        let mut spent = self.spent();
        spent.held -= held;
        spent.total.add(usage);
        if helper {
            spent.helpers.add(usage);
        }
        if let Some(part) = &self.part {
            part.lock().unwrap_or_else(|e| e.into_inner()).add(usage);
        }
    }

    /// What this part used; for the whole question, everything.
    pub fn used(&self) -> Usage {
        match &self.part {
            Some(part) => part.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            None => self.spent().total.clone(),
        }
    }

    /// Holds `estimate` for a helper's or a subagent's call, if it fits beside the calls under
    /// way and what the answer keeps back; `None` at the limit.
    pub fn hold(&self, estimate: f64) -> Option<Hold> {
        let mut spent = self.spent();
        let kept = spent.kept;
        spent
            .fits(estimate + kept)
            .then(|| self.held(&mut spent, estimate, true))
    }

    /// Holds `estimate` for the answer's own call and keeps `then` back for its last one, or,
    /// for the last (`then: None`), uses what was kept; `None` when that doesn't fit.
    pub fn hold_own(&self, estimate: f64, then: Option<f64>) -> Option<Hold> {
        let mut spent = self.spent();
        let then = then.unwrap_or(0.0);
        spent.fits(estimate + then).then(|| {
            spent.kept = then;
            self.held(&mut spent, estimate, false)
        })
    }

    /// True when a call of the answer's own that may cost `cost` fits now.
    pub fn fits(&self, cost: f64) -> bool {
        self.spent().fits(cost)
    }

    fn held(&self, spent: &mut Spent, estimate: f64, helper: bool) -> Hold {
        spent.held += estimate;
        Hold {
            spending: self.clone(),
            estimate,
            helper,
            open: true,
        }
    }

    /// Everything, and the helpers' part of it.
    pub fn totals(&self) -> (Usage, Usage) {
        let spent = self.spent();
        (spent.total.clone(), spent.helpers.clone())
    }
}

/// An estimate held for one model call until it ends.
#[must_use]
pub struct Hold {
    spending: Spending,
    estimate: f64,
    helper: bool,
    open: bool,
}

impl Hold {
    /// The call ended with `usage`: its real cost takes the estimate's place.
    pub fn settle(mut self, usage: &Usage) {
        self.open = false;
        self.spending.book(usage, self.helper, self.estimate);
    }
}

impl Drop for Hold {
    /// A call that failed, or was cut off or stopped, may have been billed: it keeps its estimate.
    fn drop(&mut self) {
        if self.open {
            let usage = Usage {
                calls: 1,
                cost_usd: self.estimate,
                ..Usage::default()
            };
            self.spending.book(&usage, self.helper, self.estimate);
        }
    }
}

/// The most a call to `model` with a prompt of `prompt_tokens` and at most `max_tokens` of
/// answer can cost: every prompt token as a cache write, the dearest way to send it, at the
/// long-context rates when it is over their threshold. A model without a known price holds
/// nothing, so only the call limits and the check of the total before each call bound it.
pub fn estimate(model: &Model, prompt_tokens: i64, max_tokens: u64) -> f64 {
    let tokens = CallTokens {
        cache_write: prompt_tokens,
        output: max_tokens as i64,
        ..CallTokens::default()
    };
    list_price(model).map_or(0.0, |p| p.call_cost(&tokens))
}

/// A conversation's prompt as the provider last counted it: its tokens, and its size in bytes
/// then. A later prompt is that, and the bytes added since at [`BYTES_PER_TOKEN`].
#[derive(Debug, Clone, Copy, Default)]
pub struct Measured {
    tokens: i64,
    bytes: usize,
}

impl Measured {
    /// The tokens of a prompt of `bytes`.
    pub fn tokens(&self, bytes: usize) -> i64 {
        self.tokens + (bytes.saturating_sub(self.bytes) / BYTES_PER_TOKEN) as i64
    }

    /// Takes the count of a call whose prompt had `bytes`.
    pub fn counted(&mut self, usage: &Usage, bytes: usize) {
        if usage.prompt_tokens() > 0 {
            *self = Measured {
                tokens: usage.prompt_tokens(),
                bytes,
            };
        }
    }
}

/// The size of a prompt, in bytes of JSON.
pub fn bytes_of(
    system: &str,
    tools: &[serde_json::Value],
    messages: &[serde_json::Value],
) -> usize {
    let json = |v: &[serde_json::Value]| serde_json::to_string(v).map_or(0, |s| s.len());
    system.len() + json(tools) + json(messages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::ProviderConfig;

    fn costing(cost_usd: f64) -> Usage {
        Usage {
            calls: 1,
            cost_usd,
            ..Usage::default()
        }
    }

    fn cost(spending: &Spending) -> f64 {
        spending.totals().0.cost_usd
    }

    /// Copies share one total: a subagent's call counts against the question at once, and in
    /// its own part.
    #[test]
    fn every_copy_adds_to_one_total() {
        let spending = Spending::default();
        let part = spending.part();
        spending.add(&costing(1.0), false);
        part.add(&costing(MAX_COST_USD - 1.0), true);
        assert!(!spending.fits(0.01));
        let (total, helpers) = spending.totals();
        assert_eq!((total.calls, helpers.calls), (2, 1));
        assert_eq!(part.used().cost_usd, MAX_COST_USD - 1.0);
        assert_eq!(MAX_COST_USD, 3.0);
    }

    /// Calls at once can't all pass: each holds its estimate, so the one that doesn't fit beside
    /// the others is refused. The real cost then takes the estimate's place.
    #[test]
    fn holds_at_once_never_go_over_the_limit() {
        let spending = Spending::default();
        spending.add(&costing(2.0), false);
        let holds: Vec<Option<Hold>> = (0..3).map(|_| spending.part().hold(0.4)).collect();
        assert_eq!(holds.iter().filter(|h| h.is_some()).count(), 2);
        for hold in holds.into_iter().flatten() {
            hold.settle(&costing(0.1));
        }
        assert!((cost(&spending) - 2.2).abs() < 1e-9);
        spending.hold(0.7).unwrap().settle(&Usage::default());
    }

    /// A call that is dropped before it ends (stopped, cut off, failed) keeps its estimate, in
    /// the question's total and in its part's.
    #[test]
    fn a_dropped_call_keeps_its_estimate() {
        let spending = Spending::default();
        let part = spending.part();
        drop(part.hold(0.25));
        assert!((cost(&spending) - 0.25).abs() < 1e-9);
        assert!((part.used().cost_usd - 0.25).abs() < 1e-9);
        assert!(
            spending.fits(MAX_COST_USD - 0.25),
            "nothing is held any more"
        );
    }

    /// What the answer keeps back for its last call no helper may use; the last call may.
    #[test]
    fn room_is_kept_for_the_answers_last_call() {
        let spending = Spending::default();
        spending.add(&costing(2.0), false);
        let own = spending.hold_own(0.3, Some(0.5)).unwrap();
        own.settle(&costing(0.1));
        assert!(
            spending.hold(0.5).is_none(),
            "0.5 of the 0.9 left is kept back"
        );
        spending.hold(0.3).unwrap().settle(&costing(0.3));
        assert!(
            spending.hold_own(0.4, Some(0.4)).is_none(),
            "no room for both"
        );
        assert!(
            spending.hold_own(0.4, None).is_some(),
            "but for the last one"
        );
    }

    /// The estimate prices every prompt token as a cache write, and the whole answer.
    #[test]
    fn an_estimate_is_the_dearest_a_call_can_be() {
        let model = |provider: &str, name: &str| Model {
            provider: ProviderConfig::default().resolve(Some(provider)).unwrap(),
            name: name.into(),
            effort: "medium",
            hosts: &[],
        };
        let sonnet = model("openrouter", "anthropic/claude-sonnet-5.5");
        // 100k tokens at $2.50 per million (1.25 x $2), 10k at $10 per million.
        assert!((estimate(&sonnet, 100_000, 10_000) - 0.35).abs() < 1e-9);
        let haiku = model("anthropic", "claude-haiku-5-5");
        assert!(
            estimate(&haiku, 200_000, 0) > estimate(&haiku, 100_000, 0) * 2.0,
            "long"
        );
        assert_eq!(
            estimate(&model("openai", "no-such-model"), 100_000, 10_000),
            0.0
        );
    }

    /// A prompt is what the provider last counted, and what was added since at three bytes a
    /// token.
    #[test]
    fn a_prompt_is_measured_from_the_last_count() {
        let mut m = Measured::default();
        assert_eq!(m.tokens(3_000), 1_000);
        let counted = Usage {
            input_tokens: 400,
            cache_read_tokens: 600,
            ..Usage::default()
        };
        m.counted(&counted, 5_000);
        assert_eq!(m.tokens(8_000), 2_000);
        m.counted(&Usage::default(), 9_000);
        assert_eq!(
            m.tokens(8_000),
            2_000,
            "a call without a count changes nothing"
        );
    }
}
