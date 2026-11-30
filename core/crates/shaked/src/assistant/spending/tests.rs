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
    Estimate::of_reading(most)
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

/// A call given up before anything of its answer came (a router too slow) keeps only what its
/// prompt may cost, not its answer.
#[test]
fn a_call_given_up_before_its_answer_keeps_its_prompt() {
    let spending = Spending::default();
    let router = model("openai", "gpt-oss-unlisted");
    let held = estimate(&router, fresh(3_000), 1_024);
    let prompt = estimate(&router, fresh(3_000), 0).most;
    assert!(held.most > prompt * 2.0, "the answer is most of it");
    spending.hold(held).unwrap().unanswered();
    assert!((cost(&spending) - prompt).abs() < 1e-12);
    assert!(
        spending.fits(MAX_COST_USD - prompt),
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
    m.counted(&opus, &counted, (5_000, Instant::now()));
    let held = Prompt {
        tokens: 2_000,
        cached: 540,
    };
    assert_eq!(m.prompt(&opus, 8_000), held);
    let other = model("anthropic", "claude-sonnet-5-5");
    assert_eq!(m.prompt(&other, 8_000), fresh(2_000), "another model");
    assert_eq!(m.prompt(&opus, 4_000).cached, 0, "a prompt that shrank");
    m.counted(&opus, &Usage::default(), (9_000, Instant::now()));
    assert_eq!(
        m.tokens(8_000),
        2_000,
        "a call without a count changes nothing"
    );
    m.at = Instant::now().checked_sub(WARM);
    assert_eq!(m.prompt(&opus, 8_000).cached, 0, "a cache gone cold");
}

/// The cache's minutes count from when the call read the prompt, at its start: a call that
/// took long ends with a cache older than its end says.
#[test]
fn the_cache_is_as_old_as_the_calls_start() {
    let opus = model("anthropic", "claude-opus-5-5");
    let counted = Usage {
        cache_read_tokens: 600,
        ..Usage::default()
    };
    let mut m = Measured::default();
    let started = Instant::now()
        .checked_sub(WARM - Duration::from_secs(1))
        .unwrap();
    m.counted(&opus, &counted, (5_000, started));
    assert_eq!(m.at, Some(started));
    assert!(m.prompt(&opus, 8_000).cached > 0, "still warm");
    m.at = started.checked_sub(Duration::from_secs(2));
    assert_eq!(
        m.prompt(&opus, 8_000).cached,
        0,
        "cold, though the call just ended"
    );
}

/// The calls an answer makes before its last one, as the answer itself holds them ([`next`],
/// [`Spending::hold_own`]): a prompt of `tokens` that grows 4,000 a step, the cache cold on the
/// first call and warm after, each step answered in 1,000 tokens. `bill` gives what the provider
/// reports for such a step, as Claude would count it (all but the cache's tokens written to it).
/// At most 39: the 40th call of a question is its last.
fn calls_before_the_last(model: &Model, tokens: i64, bill: impl Fn(&Usage) -> Usage) -> i64 {
    let (spending, mut measured) = (Spending::default(), Measured::default());
    for step in 0..39 {
        let prompt = tokens + 4_000 * step;
        let bytes = (prompt * BYTES_PER_TOKEN as i64) as usize;
        let costs = next(&measured, (model, bytes), &[model]);
        let Some(hold) = spending.hold_own(costs.now, Some(costs.then)) else {
            return step;
        };
        let cached = if step == 0 { 0 } else { prompt - 4_000 };
        let billed = bill(&Usage {
            calls: 1,
            cache_read_tokens: cached,
            cache_write_tokens: prompt - cached,
            output_tokens: 1_000,
            ..Usage::default()
        });
        hold.settle(&billed);
        measured.counted(model, &billed, (bytes, Instant::now()));
    }
    39
}

/// What a Claude tier bills for a step: its list price.
fn at_list_price(model: &Model) -> impl Fn(&Usage) -> Usage + '_ {
    |used| Usage {
        cost_usd: list_price(model).unwrap().call_cost(&tokens_of(used)),
        ..used.clone()
    }
}

/// What OpenAI reports for a step: no cache writes, the prompt's new part as fresh input. A model
/// of the table costs its list price; one it doesn't list, nothing known.
fn as_openai(model: &Model) -> impl Fn(&Usage) -> Usage + '_ {
    |used| {
        let mut billed = Usage {
            input_tokens: used.cache_write_tokens,
            cache_write_tokens: 0,
            ..used.clone()
        };
        match list_price(model) {
            Some(price) => billed.cost_usd = price.call_cost(&tokens_of(&billed)),
            None => billed.unpriced_calls = 1,
        }
        billed
    }
}

/// Claude's tiers get the whole question's steps at any prompt size the review counted; the
/// deep tier, the dearest, still many with a long prompt.
#[test]
fn claudes_tiers_get_many_steps_before_the_last() {
    for name in ["claude-sonnet-5-5", "claude-haiku-5-5"] {
        let m = model("anthropic", name);
        for tokens in [20_000, 60_000, 150_000] {
            let steps = calls_before_the_last(&m, tokens, at_list_price(&m));
            assert_eq!(steps, 39, "{name} {tokens}");
        }
    }
    let opus = model("anthropic", "claude-opus-5-5");
    let bill = at_list_price(&opus);
    let steps = [20_000, 60_000, 150_000].map(|t| calls_before_the_last(&opus, t, &bill));
    assert!(
        steps[0] >= 30 && steps[1] >= 25 && steps[2] >= 15,
        "{steps:?}"
    );
}

/// A model OpenRouter prices, at Kimi's prices (its dearest host $4.60 and $23.00 a million
/// tokens, billed at its cheapest, $0.60, $0.15 cached, and $2.50), gets many steps at any
/// prompt size, and the question ends under its limit.
#[tokio::test]
async fn a_model_priced_by_openrouter_gets_many_steps_before_the_last() {
    let hosts = [(0.60, 2.50, Some(0.15), None), (4.60, 23.00, None, None)];
    let kimi = super::listed::tests::priced("moonshotai/kimi-k3-table", &hosts).await;
    let bill = |used: &Usage| {
        let fresh = used.cache_write_tokens as f64 * 0.60;
        let cached = used.cache_read_tokens as f64 * 0.15;
        Usage {
            cost_usd: (fresh + cached + used.output_tokens as f64 * 2.50) / 1e6,
            ..used.clone()
        }
    };
    for (tokens, least) in [(20_000, 20), (60_000, 10), (150_000, 10)] {
        let steps = calls_before_the_last(&kimi, tokens, bill);
        assert!(steps >= least, "{tokens}: {steps}");
    }
}

/// OpenAI's models called directly, at their list prices (the uncached prompt held at the
/// 12-hour cache write, billed as fresh input), and one the table doesn't list, held and counted
/// at Claude Fable's price, as before.
#[test]
fn openais_models_called_directly_get_steps_before_the_last() {
    let at = |name: &str| {
        let m = model("openai", name);
        [20_000, 60_000, 150_000].map(|t| calls_before_the_last(&m, t, as_openai(&m)))
    };
    // The numbers of the table in docs/assistant.md.
    assert_eq!(at("gpt-6.1-sol"), [39, 39, 31]);
    assert_eq!(at("gpt-5.1"), [39; 3]);
    assert_eq!(at("gpt-4.1-mini"), [39; 3]);
    assert_eq!(at("gpt-unlisted"), [9, 0, 0]);
}
