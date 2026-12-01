//! What one question has used so far: its own model calls, and those of the helpers and
//! subagents it starts.
//!
//! The limit holds before a call, not after: each model call first holds the most it may cost
//! from the shared total, in one step, so calls made at the same time can't all pass a check that
//! only one of them fits. When the call ends its real cost takes the estimate's place. A call the
//! provider surely didn't bill (it couldn't be reached, or turned the call away before answering)
//! costs nothing; any other failure, a cut-off or a stop keeps its estimate, since what it was
//! billed isn't known.
//!
//! An estimate is simple and cautious: every prompt token at the dearest input rate (a cache
//! write), and the whole answer. A model without a price in the tables is priced like Claude
//! Fable, the table's stand-in ([`prices::Prices::stand_in`]); a listed model that costs more is
//! priced at its own. A server on the person's own machine (`local:<name>`) costs its declared
//! rate, or nothing.

use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use super::{
    llm::{Failure, Model, Usage},
    models::list_price,
};
use crate::{
    prices::{self, CallTokens, Price},
    providers::{ProviderKind, Rate},
};

/// The most the assistant's own model calls for one question may cost, in dollars, subagents
/// included. What the runs it starts cost is agreed to call by call.
pub const MAX_COST_USD: f64 = 3.0;
/// The most tokens one of the answer's calls asks for.
pub const MAX_TOKENS: u64 = 16_000;
/// The most its last call asks for, thinking included. That call only writes the answer from
/// what was found. Last calls weren't measured on their own. In our evaluations, all of an
/// answer's own calls together wrote fewer than 8,000 tokens in all 717 questions not on Kimi
/// K3.1 Pro, and in 100 of 102 on it (the others: 8,832 and 9,219, over many calls).
pub const LAST_TOKENS: u64 = 8_000;
/// How many bytes of a prompt are taken as one token when nobody counted them. Text and JSON in
/// English take about four; three leaves room.
const BYTES_PER_TOKEN: usize = 3;

/// A question's running total, shared by everything that works on it. A part of it (a
/// subagent's) also keeps its own total.
#[derive(Clone, Default)]
pub struct Spending {
    all: Arc<Mutex<Spent>>,
    part: Option<Arc<Mutex<Tally>>>,
}

/// What calls used, and what calls of models without a known price are counted as on top.
#[derive(Clone, Default)]
struct Tally {
    usage: Usage,
    assumed: f64,
}

impl Tally {
    fn add(&mut self, usage: &Usage, assumed: f64) {
        self.usage.add(usage);
        self.assumed += assumed;
    }

    /// What counts against a limit.
    fn charged(&self) -> f64 {
        self.usage.cost_usd + self.assumed
    }
}

/// Who a call is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum By {
    Answer,
    Helper,
    /// A decision model: a helper whose usage is also counted on its own.
    Decision,
}

#[derive(Default)]
struct Spent {
    all: Tally,
    /// The part that went to routing, reading runs, summaries, subagents and decision models.
    helpers: Usage,
    /// The helpers' part that went to decision models.
    decisions: Usage,
    /// The estimates of the calls under way.
    held: f64,
}

impl Spent {
    fn fits(&self, cost: f64) -> bool {
        self.all.charged() + self.held + cost <= MAX_COST_USD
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

    /// Adds `usage`, and `assumed` for a model without a price, and lets go of `held`, in one
    /// step.
    fn book(&self, usage: &Usage, by: By, (held, assumed): (f64, f64)) {
        let mut spent = self.spent();
        spent.held -= held;
        spent.all.add(usage, assumed);
        if by != By::Answer {
            spent.helpers.add(usage);
        }
        if by == By::Decision {
            spent.decisions.add(usage);
        }
        if let Some(part) = &self.part {
            part.lock()
                .unwrap_or_else(|e| e.into_inner())
                .add(usage, assumed);
        }
    }

    /// What this part used; for the whole question, everything.
    pub fn used(&self) -> Usage {
        self.tally().usage
    }

    /// What this part, or the whole question, counts against its limit: what it cost, and the
    /// calls of models without a price at the stand-in's.
    pub fn charged(&self) -> f64 {
        self.tally().charged()
    }

    fn tally(&self) -> Tally {
        match &self.part {
            Some(part) => part.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            None => self.spent().all.clone(),
        }
    }

    /// Holds `estimate` for a helper's or a subagent's call, if it fits beside the calls under
    /// way; `None` at the limit.
    pub fn hold(&self, estimate: Estimate) -> Option<Hold> {
        self.hold_for(estimate, By::Helper)
    }

    /// The same for a decision model's call, which costs at most `most`.
    pub fn hold_decision(&self, most: f64) -> Option<Hold> {
        self.hold_for(Estimate::of_reading(most), By::Decision)
    }

    /// The same for a call of the answer's own.
    pub fn hold_own(&self, estimate: Estimate) -> Option<Hold> {
        self.hold_for(estimate, By::Answer)
    }

    fn hold_for(&self, estimate: Estimate, by: By) -> Option<Hold> {
        let mut spent = self.spent();
        spent
            .fits(estimate.most)
            .then(|| self.held(&mut spent, estimate, by))
    }

    /// True when a call of the answer's own that may cost `cost` fits now.
    #[cfg(test)]
    fn fits(&self, cost: f64) -> bool {
        self.spent().fits(cost)
    }

    fn held(&self, spent: &mut Spent, estimate: Estimate, by: By) -> Hold {
        spent.held += estimate.most;
        Hold {
            spending: self.clone(),
            estimate,
            by,
            open: true,
        }
    }

    /// Everything, and the helpers' part of it.
    pub fn totals(&self) -> (Usage, Usage) {
        let spent = self.spent();
        (spent.all.usage.clone(), spent.helpers.clone())
    }

    /// The decision models' part of the helpers' usage.
    pub fn decisions(&self) -> Usage {
        self.spent().decisions.clone()
    }
}

/// An estimate held for one model call until it ends.
#[must_use]
pub struct Hold {
    spending: Spending,
    estimate: Estimate,
    by: By,
    open: bool,
}

impl Hold {
    /// The most the call can cost, as it was held.
    pub fn most(&self) -> f64 {
        self.estimate.most
    }

    /// The call ended with `usage`: its real cost takes the estimate's place. A model without a
    /// price is counted at the stand-in's for the tokens it used.
    pub fn settle(mut self, usage: &Usage) {
        self.open = false;
        let assumed = match (&self.estimate.unpriced, usage.unpriced_calls > 0) {
            (Some(price), true) => price.call_cost(&tokens_of(usage)),
            _ => 0.0,
        };
        let held = (self.estimate.most, assumed);
        self.spending.book(usage, self.by, held);
    }

    /// The call was given up before anything of its answer came: it may have been billed for
    /// its prompt, but for no answer.
    pub fn unanswered(mut self) {
        self.open = false;
        let usage = Usage {
            calls: 1,
            cost_usd: self.estimate.prompt,
            ..Usage::default()
        };
        let held = (self.estimate.most, 0.0);
        self.spending.book(&usage, self.by, held);
    }

    /// The call ended as `ended` says: with a reply's usage, or failed. A failure the provider
    /// surely didn't bill costs nothing; any other keeps the estimate.
    pub fn ended(self, ended: Result<&Usage, &Failure>) {
        match ended {
            Ok(usage) => self.settle(usage),
            Err(f) if f.unbilled => self.settle(&Usage::default()),
            Err(_) => drop(self),
        }
    }
}

impl Drop for Hold {
    /// A call that failed, or was cut off or stopped, may have been billed: it keeps its estimate.
    fn drop(&mut self) {
        if self.open {
            let usage = Usage {
                calls: 1,
                cost_usd: self.estimate.most,
                ..Usage::default()
            };
            let held = (self.estimate.most, 0.0);
            self.spending.book(&usage, self.by, held);
        }
    }
}

fn tokens_of(usage: &Usage) -> CallTokens {
    CallTokens {
        input: usage.input_tokens,
        cache_write: usage.cache_write_tokens,
        cache_read: usage.cache_read_tokens,
        output: usage.output_tokens,
    }
}

/// The most a call can cost, the most its prompt alone can, and the price a call is counted at
/// when its cost isn't reported.
#[derive(Debug, Clone, Default)]
pub struct Estimate {
    pub most: f64,
    prompt: f64,
    unpriced: Option<Arc<Price>>,
}

impl Estimate {
    /// A call of a known price that costs at most `most`, all for what it reads.
    pub fn of_reading(most: f64) -> Estimate {
        Estimate {
            most,
            prompt: most,
            unpriced: None,
        }
    }
}

/// How a model's calls are priced for the limit.
enum Rates {
    Listed(&'static Price),
    /// A server the person runs (`local:<name>`): its declared rate, or free.
    Local(Option<Rate>),
    /// No known price: the stand-in's, Claude Fable's.
    Unknown(Arc<Price>),
}

impl Rates {
    fn of(model: &Model) -> Rates {
        if model.provider.kind == ProviderKind::Local {
            return Rates::Local(model.provider.rate);
        }
        match list_price(model) {
            Some(price) => Rates::Listed(price),
            None => Rates::Unknown(STAND_IN.clone()),
        }
    }

    fn cost(&self, t: &CallTokens) -> f64 {
        match self {
            Rates::Listed(p) => p.call_cost(t),
            Rates::Unknown(p) => p.call_cost(t),
            Rates::Local(None) => 0.0,
            Rates::Local(Some(r)) => {
                let per = |n: i64, p: f64| n as f64 * p / 1_000_000.0;
                per(t.prompt(), r.input_per_mtok) + per(t.output, r.output_per_mtok)
            }
        }
    }

    /// The price a call that reports no cost is counted at, when it isn't the table's.
    fn unreported(self) -> Option<Arc<Price>> {
        match self {
            Rates::Unknown(price) => Some(price),
            Rates::Listed(_) | Rates::Local(_) => None,
        }
    }
}

/// The price of a model whose price isn't known ([`prices::Prices::stand_in`]).
static STAND_IN: LazyLock<Arc<Price>> = LazyLock::new(|| {
    let stand_in = prices::table().stand_in();
    Arc::new(
        stand_in
            .expect("docs/prices.toml lists Claude's models: a test parses it")
            .clone(),
    )
});

/// The most a call to `model` with a prompt of `tokens` and at most `max_tokens` of answer can
/// cost: every prompt token as a cache write, at the long-context rates when the prompt is over
/// their threshold.
pub fn estimate(model: &Model, tokens: i64, max_tokens: u64) -> Estimate {
    let prompt = CallTokens {
        cache_write: tokens.max(0),
        ..CallTokens::default()
    };
    let tokens = CallTokens {
        output: max_tokens as i64,
        ..prompt
    };
    let rates = Rates::of(model);
    Estimate {
        most: rates.cost(&tokens),
        prompt: rates.cost(&prompt),
        unpriced: rates.unreported(),
    }
}

/// A conversation's prompt as the provider last counted it: its tokens and its size in bytes
/// then. A later prompt is that, and the bytes added since at [`BYTES_PER_TOKEN`].
#[derive(Debug, Clone, Default)]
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
mod tests;
