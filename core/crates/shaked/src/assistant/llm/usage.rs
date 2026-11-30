//! What a model call used: tokens split by how the prompt cache served them, time and money.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::Model;
use crate::prices::{self, CallTokens};

/// The tokens, time and cost of one call, or of several added up.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    pub calls: u32,
    /// Prompt tokens neither read from nor written to the cache.
    pub input_tokens: i64,
    pub cache_write_tokens: i64,
    pub cache_read_tokens: i64,
    pub output_tokens: i64,
    /// What it cost, of the calls whose cost is known.
    pub cost_usd: f64,
    /// What the same tokens would have cost with no prompt cache.
    pub uncached_cost_usd: f64,
    /// Calls whose model has no known price: the costs leave them out.
    pub unpriced_calls: u32,
    pub seconds: f64,
    /// The wait for a single call's first token; for a sum, its first call's.
    pub first_token_seconds: Option<f64>,
    /// The cost the provider itself reported.
    #[serde(skip)]
    pub reported_cost: Option<f64>,
}

impl Usage {
    /// The whole prompt, however the cache served it.
    pub fn prompt_tokens(&self) -> i64 {
        self.input_tokens + self.cache_write_tokens + self.cache_read_tokens
    }

    /// Adds `other`'s tokens, time and cost.
    pub fn add(&mut self, other: &Usage) {
        self.calls += other.calls;
        self.input_tokens += other.input_tokens;
        self.cache_write_tokens += other.cache_write_tokens;
        self.cache_read_tokens += other.cache_read_tokens;
        self.output_tokens += other.output_tokens;
        self.cost_usd += other.cost_usd;
        self.uncached_cost_usd += other.uncached_cost_usd;
        self.unpriced_calls += other.unpriced_calls;
        self.seconds += other.seconds;
        self.first_token_seconds = self.first_token_seconds.or(other.first_token_seconds);
    }

    /// Reads Claude's usage: `input_tokens` leaves out what the cache read and wrote. A later
    /// event of a stream repeats the fields it has news of.
    pub(super) fn read_claude(&mut self, u: &Value) {
        let set = |field: &mut i64, key: &str| {
            if let Some(n) = u[key].as_i64() {
                *field = n;
            }
        };
        set(&mut self.input_tokens, "input_tokens");
        set(&mut self.cache_write_tokens, "cache_creation_input_tokens");
        set(&mut self.cache_read_tokens, "cache_read_input_tokens");
        set(&mut self.output_tokens, "output_tokens");
    }

    /// Reads an OpenAI-style usage, whose `prompt_tokens` is the whole prompt.
    pub(super) fn read_chat(&mut self, u: &Value) {
        let n = |v: &Value| v.as_i64().unwrap_or(0);
        let details = &u["prompt_tokens_details"];
        self.cache_read_tokens = n(&details["cached_tokens"]);
        self.cache_write_tokens = n(&details["cache_write_tokens"]);
        let cached = self.cache_read_tokens + self.cache_write_tokens;
        self.input_tokens = (n(&u["prompt_tokens"]) - cached).max(0);
        self.output_tokens = n(&u["completion_tokens"]);
        self.reported_cost = u["cost"].as_f64();
    }

    /// Prices this single call: what the provider reported, else its list price. What it would
    /// have cost uncached is known only where the model has a list price; else it is taken as
    /// the same, so no saving is claimed.
    pub(super) fn price(&mut self, model: &Model) {
        self.calls = 1;
        let tokens = CallTokens {
            input: self.input_tokens,
            cache_write: self.cache_write_tokens,
            cache_read: self.cache_read_tokens,
            output: self.output_tokens,
        };
        let uncached = CallTokens {
            input: tokens.prompt(),
            cache_write: 0,
            cache_read: 0,
            output: tokens.output,
        };
        let listed = prices::assistants_table().find(&model.provider.id, &model.name);
        let list = |t: &CallTokens| listed.map(|p| p.call_cost(t));
        let known = json!({"prompt_tokens": tokens.prompt(), "completion_tokens": tokens.output,
            "cost": self.reported_cost});
        let cost = model.provider.cost(&known).or_else(|| list(&tokens));
        self.unpriced_calls = u32::from(cost.is_none());
        self.cost_usd = cost.unwrap_or_default();
        self.uncached_cost_usd = match self.reported_cost {
            Some(c) => c,
            None => list(&uncached).unwrap_or(self.cost_usd),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::ProviderConfig;

    fn model(provider: &str, name: &str) -> Model {
        Model {
            provider: ProviderConfig::default().resolve(Some(provider)).unwrap(),
            name: name.into(),
            effort: "medium",
            hosts: &[],
        }
    }

    /// Cache reads are priced at their own rate, and the saving is against the same prompt
    /// sent fresh.
    #[test]
    fn a_cache_read_costs_less_than_the_same_prompt_fresh() {
        let mut u = Usage::default();
        u.read_claude(
            &json!({"input_tokens": 1000, "cache_read_input_tokens": 99_000,
            "cache_creation_input_tokens": 0, "output_tokens": 0}),
        );
        u.price(&model("anthropic", "claude-opus-5-5"));
        assert!((u.cost_usd - (0.004 + 0.0198)).abs() < 1e-9, "{u:?}");
        assert!((u.uncached_cost_usd - 0.4).abs() < 1e-9, "{u:?}");
        assert_eq!((u.prompt_tokens(), u.unpriced_calls), (100_000, 0));
    }

    #[test]
    fn an_unknown_price_is_counted_not_called_free() {
        let mut u = Usage::default();
        u.read_chat(&json!({"prompt_tokens": 10, "completion_tokens": 2,
            "prompt_tokens_details": {"cached_tokens": 4}}));
        u.price(&model("openai", "no-such-model"));
        assert_eq!((u.input_tokens, u.cache_read_tokens), (6, 4));
        assert_eq!((u.unpriced_calls, u.cost_usd), (1, 0.0));
    }

    #[test]
    fn a_reported_cost_wins_and_claims_no_saving() {
        let mut u = Usage::default();
        u.read_chat(&json!({"prompt_tokens": 10, "completion_tokens": 2, "cost": 0.5}));
        u.price(&model("openrouter", "openai/gpt-oss-120b"));
        assert_eq!((u.cost_usd, u.uncached_cost_usd), (0.5, 0.5));
    }
}
