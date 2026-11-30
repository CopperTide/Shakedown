use super::*;
use crate::providers::{Endpoint, ProviderConfig};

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

/// An estimate of `most` for a priced model.
fn est(most: f64) -> Estimate {
    Estimate {
        most,
        unpriced: None,
    }
}

fn model(provider: &str, name: &str) -> Model {
    Model {
        provider: ProviderConfig::default().resolve(Some(provider)).unwrap(),
        name: name.into(),
        effort: "medium",
        hosts: &[],
    }
}

/// A model on a server the person runs, with `rate` declared or none.
fn local(rate: Option<Rate>) -> Model {
    let mut model = model("openai", "llama");
    model.provider.kind = ProviderKind::Local;
    model.provider.endpoint = Endpoint::new("http://127.0.0.1:8000/v1", None);
    model.provider.rate = rate;
    model
}

fn fresh(tokens: i64) -> Prompt {
    Prompt { tokens, cached: 0 }
}

/// Copies share one total: a subagent's call counts against the question at once, and in
/// its own part.
#[test]
fn every_copy_adds_to_one_total() {
    let spending = Spending::default();
    let part = spending.part();
    spending.hold(est(0.0)).unwrap().settle(&costing(1.0));
    part.hold(est(0.0))
        .unwrap()
        .settle(&costing(MAX_COST_USD - 1.0));
    assert!(!spending.fits(0.01));
    let (total, helpers) = spending.totals();
    assert_eq!((total.calls, helpers.calls), (2, 2));
    assert_eq!(part.used().cost_usd, MAX_COST_USD - 1.0);
    assert_eq!(MAX_COST_USD, 3.0);
}

/// Calls at once can't all pass: each holds its estimate, so the one that doesn't fit beside
/// the others is refused. The real cost then takes the estimate's place.
#[test]
fn holds_at_once_never_go_over_the_limit() {
    let spending = Spending::default();
    spending.hold(est(0.0)).unwrap().settle(&costing(2.0));
    let holds: Vec<Option<Hold>> = (0..3).map(|_| spending.part().hold(est(0.4))).collect();
    assert_eq!(holds.iter().filter(|h| h.is_some()).count(), 2);
    for hold in holds.into_iter().flatten() {
        hold.settle(&costing(0.1));
    }
    assert!((cost(&spending) - 2.2).abs() < 1e-9);
    spending.hold(est(0.7)).unwrap().settle(&Usage::default());
}

/// A call that is dropped before it ends (stopped, cut off, failed) keeps its estimate, in
/// the question's total and in its part's.
#[test]
fn a_dropped_call_keeps_its_estimate() {
    let spending = Spending::default();
    let part = spending.part();
    drop(part.hold(est(0.25)));
    assert!((cost(&spending) - 0.25).abs() < 1e-9);
    assert!((part.used().cost_usd - 0.25).abs() < 1e-9);
    assert!(
        spending.fits(MAX_COST_USD - 0.25),
        "nothing is held any more"
    );
}

/// A call the provider surely didn't bill (no connection, 401, 429, 529 before anything came)
/// costs nothing, so a backup can still be called; any other failure keeps the estimate.
#[test]
fn a_call_that_surely_wasnt_billed_costs_nothing() {
    let spending = Spending::default();
    let unbilled = Failure {
        unbilled: true,
        ..Failure::fatal("The model provider rejected the key.")
    };
    spending.hold(est(0.5)).unwrap().ended(Err(&unbilled));
    assert_eq!(cost(&spending), 0.0);
    assert!(spending.fits(MAX_COST_USD));
    let maybe = Failure::fatal("The model provider answered 500.");
    spending.hold(est(0.5)).unwrap().ended(Err(&maybe));
    assert!((cost(&spending) - 0.5).abs() < 1e-9);
    spending.hold(est(0.5)).unwrap().ended(Ok(&costing(0.1)));
    assert!((cost(&spending) - 0.6).abs() < 1e-9);
}

/// A decision model's call counts like any helper's, in its part too, and also on its own. It
/// can't use what the answer keeps back either.
#[test]
fn a_decision_models_calls_are_helpers_with_a_count_of_their_own() {
    let spending = Spending::default();
    let part = spending.part();
    spending.hold(est(0.2)).unwrap().settle(&costing(0.1));
    part.hold_decision(0.5).unwrap().settle(&costing(0.25));
    drop(spending.hold_decision(0.5));
    let (all, helpers) = spending.totals();
    let decisions = spending.decisions();
    assert_eq!((all.calls, helpers.calls, decisions.calls), (3, 3, 2));
    assert!((helpers.cost_usd - 0.85).abs() < 1e-9);
    assert!(
        (decisions.cost_usd - 0.75).abs() < 1e-9,
        "one kept its estimate"
    );
    assert!((part.used().cost_usd - 0.25).abs() < 1e-9);
    let own = spending.hold_own(est(0.5), Some(1.0)).unwrap();
    assert!(spending.hold_decision(0.7).is_none());
    own.settle(&costing(0.1));
}

/// What the answer keeps back for its last call no helper may use; the last call may.
#[test]
fn room_is_kept_for_the_answers_last_call() {
    let spending = Spending::default();
    spending.hold(est(0.0)).unwrap().settle(&costing(2.0));
    let own = spending.hold_own(est(0.3), Some(0.5)).unwrap();
    own.settle(&costing(0.1));
    assert!(
        spending.hold(est(0.5)).is_none(),
        "0.5 of the 0.9 left is kept back"
    );
    spending.hold(est(0.3)).unwrap().settle(&costing(0.3));
    assert!(
        spending.hold_own(est(0.4), Some(0.4)).is_none(),
        "no room for both"
    );
    assert!(
        spending.hold_own(est(0.4), None).is_some(),
        "but for the last one"
    );
}

/// The estimate prices every prompt token the cache doesn't hold as a cache write, the rest at
/// the cache-read rate, and the whole answer.
#[test]
fn an_estimate_is_the_dearest_a_call_can_be() {
    let sonnet = model("openrouter", "anthropic/claude-sonnet-5.5");
    // 100k tokens at $2.50 per million (1.25 x $2), 10k at $10 per million.
    let all = estimate(&sonnet, fresh(100_000), 10_000).most;
    assert!((all - 0.35).abs() < 1e-9, "{all}");
    // 90k of them read from the cache at $0.10 per million.
    let cached = Prompt {
        tokens: 100_000,
        cached: 90_000,
    };
    let read = estimate(&sonnet, cached, 10_000).most;
    assert!((read - (0.009 + 0.025 + 0.1)).abs() < 1e-9, "{read}");
    let haiku = model("anthropic", "claude-haiku-5-5");
    let long = estimate(&haiku, fresh(200_000), 0).most;
    assert!(
        long > estimate(&haiku, fresh(100_000), 0).most * 2.0,
        "long"
    );
}

/// A model without a known price is priced like the dearest listed one, before its call and
/// after; a server the person runs costs its declared rate, or nothing.
#[test]
fn a_model_without_a_price_is_counted_at_the_dearest_price() {
    let unknown = estimate(&model("openai", "no-such-model"), fresh(100_000), 10_000);
    let fable = model("anthropic", "claude-fable-5-1");
    let dearest = estimate(&fable, fresh(100_000), 10_000).most;
    assert!(unknown.most > 0.0 && (unknown.most - dearest).abs() < 1e-9);
    let spending = Spending::default();
    let used = Usage {
        input_tokens: 100_000,
        output_tokens: 10_000,
        unpriced_calls: 1,
        calls: 1,
        ..Usage::default()
    };
    spending.hold(unknown).unwrap().settle(&used);
    assert_eq!(cost(&spending), 0.0, "its cost is still shown as unknown");
    // 100k fresh at $10, 10k at $50 per million.
    assert!((spending.charged() - 1.5).abs() < 1e-9);
    assert!(!spending.fits(1.6));
    assert_eq!(estimate(&local(None), fresh(100_000), 10_000).most, 0.0);
    let rate = Rate {
        input_per_mtok: 1.0,
        output_per_mtok: 2.0,
    };
    let paid = estimate(&local(Some(rate)), fresh(100_000), 10_000).most;
    assert!((paid - 0.12).abs() < 1e-9, "{paid}");
}

/// A prompt is what the provider last counted, and what was added since at three bytes a
/// token. What its cache held counts only for the same model, while warm, less a margin.
#[test]
fn a_prompt_is_measured_from_the_last_count() {
    let opus = model("anthropic", "claude-opus-5-5");
    let mut m = Measured::default();
    assert_eq!(m.prompt(&opus, 3_000), fresh(1_000));
    let counted = Usage {
        input_tokens: 400,
        cache_read_tokens: 600,
        ..Usage::default()
    };
    m.counted(&opus, &counted, 5_000);
    let held = Prompt {
        tokens: 2_000,
        cached: 540,
    };
    assert_eq!(m.prompt(&opus, 8_000), held);
    let other = model("anthropic", "claude-sonnet-5-5");
    assert_eq!(m.prompt(&other, 8_000), fresh(2_000), "another model");
    assert_eq!(m.prompt(&opus, 4_000).cached, 0, "a prompt that shrank");
    m.counted(&opus, &Usage::default(), 9_000);
    assert_eq!(
        m.tokens(8_000),
        2_000,
        "a call without a count changes nothing"
    );
    m.at = Instant::now().checked_sub(WARM);
    assert_eq!(m.prompt(&opus, 8_000).cached, 0, "a cache gone cold");
}

/// A long answer on the deep tier: a prompt of 160k tokens that grows 4k a step, each step
/// read from the cache and answered in 1k tokens. With the cache priced at its rate it gets
/// far more steps than the old estimate's 7 before its last call: 24, each held at about $0.45
/// and costing about $0.08 ($1.93 in all), with about $1 held for the next call and kept for the
/// last.
#[test]
fn a_long_deep_tier_answer_gets_many_steps() {
    let opus = model("anthropic", "claude-opus-5-5");
    let spending = Spending::default();
    let (mut tokens, grow, max) = (160_000_i64, 4_000_i64, 16_000);
    let mut steps = 0;
    let warm = |tokens: i64, cached: i64| Prompt {
        tokens,
        cached: (cached as f64 * CACHED_SHARE) as i64,
    };
    loop {
        let now = estimate(&opus, warm(tokens, tokens - grow), max);
        let then = estimate(&opus, warm(tokens + grow + max as i64, tokens), max);
        let Some(hold) = spending.hold_own(now, Some(then.most)) else {
            break;
        };
        hold.settle(&a_step(&opus, tokens, grow));
        (tokens, steps) = (tokens + grow, steps + 1);
    }
    assert!(steps >= 24, "{steps} steps");
}

/// A step of `tokens` whose `grow` newest are written to the cache and the rest read, answered
/// in 1k tokens, at its list price.
fn a_step(model: &Model, tokens: i64, grow: i64) -> Usage {
    let used = Usage {
        cache_read_tokens: tokens - grow,
        cache_write_tokens: grow,
        output_tokens: 1_000,
        ..Usage::default()
    };
    Usage {
        cost_usd: list_price(model).unwrap().call_cost(&tokens_of(&used)),
        ..used
    }
}
