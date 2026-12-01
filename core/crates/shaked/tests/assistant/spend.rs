//! The question's spending limit in use: how many steps a model gets before its last call, what
//! a failed provider leaves for the backup, and what a router that times out costs.

use std::{sync::Arc, time::Duration};

use serde_json::{json, Value};

use super::{call, calls, of, text, with_options, Fx, Via};
use crate::support::fake_llm::{fake_streaming_llm, fake_streaming_llm_with};
use crate::support::run;

/// What the model is told when a call is the question's last.
const LAST: &str = "This is your last step for this question.";

/// A model on OpenRouter that the price tables don't list, and what its cheapest host bills a
/// million tokens in November 2026: input, output and cache reads.
const KIMI: &str = "moonshotai/kimi-k3";
const KIMI_BILLED: (f64, f64, f64) = (0.60, 2.50, 0.15);

/// The usage of a step that reads `prompt` tokens, of which `cached` from the cache, and answers
/// in 1,000, as OpenRouter reports it, with what it cost at `(input, output, cache read)`.
fn usage(prompt: i64, cached: i64, (input, output, read): (f64, f64, f64)) -> Value {
    let cost = ((prompt - cached) as f64 * input + cached as f64 * read + 1_000.0 * output) / 1e6;
    json!({"prompt_tokens": prompt, "completion_tokens": 1_000,
        "prompt_tokens_details": {"cached_tokens": cached}, "cost": cost})
}

/// A model that reads the worlds again and again until it is told its call is the last. Its
/// prompt starts at `tokens` and grows 4,000 a step; the cache holds all but the newest part.
fn keeps_reading(tokens: i64, price: (f64, f64, f64)) -> crate::support::fake_llm::StreamAnswerer {
    Arc::new(move |body: &Value| {
        let messages = body["messages"].as_array().unwrap();
        let step = messages.iter().filter(|m| m["role"] == "assistant").count() as i64;
        let (prompt, cached) = (tokens + 4_000 * step, tokens + 4_000 * (step - 1));
        let used = usage(prompt, cached.max(0) * i64::from(step > 0), price);
        let mut reply = match body.to_string().contains(LAST) {
            true => text("Done."),
            false => {
                let list = json!({"name": "worlds_list", "arguments": {}});
                calls(&[(&format!("t{step}"), "use_operation", list)])
            }
        };
        reply.1["usage"] = used;
        (Duration::ZERO, reply)
    })
}

/// The calls made before the last one, by `model` on OpenRouter billed at `billed`, whose prompt
/// starts at `tokens`; and what the question was charged.
async fn steps(
    tag: &str,
    model: &'static str,
    billed: (f64, f64, f64),
    tokens: i64,
) -> (usize, f64) {
    let llm = fake_streaming_llm_with(keeps_reading(tokens, billed)).await;
    let fx = Fx::via(tag, llm, Via::OpenRouter(model)).await;
    let fx = with_options(fx, json!({"routing": "off", "brief": false})).await;
    fx.ask("Look around").await;
    let view = fx.ended().await;
    let end = of(&view, "end")[0].clone();
    let seen = fx.llm.seen.lock().unwrap().clone();
    let before = seen
        .iter()
        .take_while(|s| !s.body.to_string().contains(LAST));
    let charged = end["usage"]["cost_usd"].as_f64().unwrap();
    (before.count(), charged)
}

/// A model the tables don't price is held at the stand-in's price, but charged what OpenRouter
/// reported: a cheap one gets many steps, and the question stays under its limit.
#[test]
fn a_model_without_a_table_price_is_charged_what_was_reported() {
    run(async {
        let (made, charged) = steps("kimi20", KIMI, KIMI_BILLED, 20_000).await;
        assert!(made >= 15, "{made} steps");
        assert!(charged <= 3.0, "${charged}");
        let (_, charged) = steps("kimi150", KIMI, KIMI_BILLED, 150_000).await;
        assert!(charged <= 3.0, "${charged}");
    });
}

/// OpenAI's dearest model in the table, called directly ($30 in and $180 out a million, $60
/// and $270 above 272K tokens, its cache read at the full input price): a question that keeps
/// reading costs its list price, and still ends with its last answer under the limit.
#[test]
fn a_question_on_openais_dearest_model_stays_under_the_limit() {
    run(async {
        let llm = fake_streaming_llm_with(keeps_reading(60_000, (30.0, 180.0, 30.0))).await;
        let fx = Fx::via("openaipro", llm, Via::OpenAiModel("gpt-5.5-pro")).await;
        let fx = with_options(fx, json!({"routing": "off", "brief": false})).await;
        fx.ask("Look around").await;
        let view = fx.ended().await;
        let end = of(&view, "end")[0].clone();
        let charged = end["usage"]["cost_usd"].as_f64().unwrap();
        assert!(charged > 1.0 && charged <= 3.0, "${charged}");
        assert_eq!(end["usage"]["unpriced_calls"], 0, "it has a price: {end}");
        assert_eq!(of(&view, "text").last().unwrap()["text"], "Done.", "{view}");
    });
}

/// The last call asks for no more than 8,000 tokens; the others for 16,000.
#[test]
fn the_last_call_asks_for_a_shorter_answer() {
    run(async {
        let llm = fake_streaming_llm_with(keeps_reading(60_000, KIMI_BILLED)).await;
        let fx = Fx::via("shorter", llm, Via::OpenRouter(KIMI)).await;
        let fx = with_options(fx, json!({"routing": "off", "brief": false})).await;
        fx.ask("Look around").await;
        fx.ended().await;
        let seen = fx.llm.seen.lock().unwrap().clone();
        let asked = |s: &Value| {
            s["max_completion_tokens"]
                .as_u64()
                .or(s["max_tokens"].as_u64())
        };
        let (last, before) = seen.split_last().unwrap();
        assert!(last.body.to_string().contains(LAST));
        assert_eq!(asked(&last.body), Some(8_000));
        assert!(before.iter().all(|s| asked(&s.body) == Some(16_000)));
    });
}

/// A question of about 99,000 bytes, so that a few make a long conversation.
fn long_question(n: usize) -> String {
    format!("Question {n}: {}", "word ".repeat(19_800))
}

/// Opus with a prompt of about 145,000 tokens: its provider fails after it may have billed the
/// call (503), so that call keeps its estimate. The backup still answers.
#[test]
fn after_a_failed_provider_the_backup_still_answers() {
    run(async {
        let answers = vec![text("Ok."), text("Ok."), text("Ok."), text("Done.")];
        let fx = Fx::via("backuplast", fake_streaming_llm(answers).await, Via::Claude).await;
        let options = json!({"tier": "deep", "routing": "off", "brief": false});
        let fx = with_options(fx, options).await;
        for n in 0..3 {
            fx.ask(&long_question(n)).await;
            fx.ended().await;
        }
        fx.llm
            .claude
            .store(503, std::sync::atomic::Ordering::Relaxed);
        fx.ask(&long_question(3)).await;
        let view = fx.ended().await;
        assert_eq!(of(&view, "text").last().unwrap()["text"], "Done.", "{view}");
    });
}

/// The same with a short question: the backup answers as usual, and nothing is said of a limit.
#[test]
fn after_a_failed_provider_a_short_question_goes_on_as_usual() {
    run(async {
        let list = json!({"name": "worlds_list", "arguments": {}});
        let answers = vec![call("use_operation", list), text("Done.")];
        let fx = Fx::via(
            "backupshort",
            fake_streaming_llm(answers).await,
            Via::Claude,
        )
        .await;
        let fx = with_options(fx, json!({"routing": "off", "brief": false})).await;
        fx.llm
            .claude
            .store(503, std::sync::atomic::Ordering::Relaxed);
        fx.ask("How many worlds?").await;
        let view = fx.ended().await;
        assert_eq!(of(&view, "end")[0]["end"], "done", "{view}");
        assert_eq!(fx.calls_made(), 2);
        assert!(!fx.sent(1).to_string().contains(LAST));
    });
}

/// A router that doesn't answer in time, before it said anything, costs only its prompt at most,
/// here at the stand-in's price: never a whole answer ($0.80 at the stand-in's).
#[test]
fn a_router_that_times_out_costs_only_its_prompt() {
    run(async {
        let route = json!({"tier": "main", "read_first": [], "docs_query": "", "skill": ""});
        let answerer = move |body: &Value| match body["model"] == "openai/gpt-oss-120b" {
            true => (Duration::from_secs(4), call("route", route.clone())),
            false => (Duration::ZERO, text("Hello.")),
        };
        let llm = fake_streaming_llm_with(Arc::new(answerer)).await;
        let fx = Fx::via("slowrouter", llm, Via::OpenRouter(KIMI)).await;
        let fx = with_options(fx, json!({"brief": false})).await;
        fx.ask("Hi").await;
        let view = fx.ended().await;
        let end = of(&view, "end")[0];
        let helpers = end["helpers"]["cost_usd"].as_f64().unwrap();
        assert!(helpers < 0.4, "{end}");
    });
}

/// The same router answering in time costs what OpenRouter reported, as before.
#[test]
fn a_router_that_answers_costs_what_was_reported() {
    run(async {
        let route = json!({"tier": "main", "read_first": [], "docs_query": "", "skill": ""});
        let mut routed = call("route", route);
        routed.1["usage"]["cost"] = json!(0.0002);
        let fx = Fx::via(
            "fastrouter",
            fake_streaming_llm(vec![routed, text("Hello.")]).await,
            Via::OpenRouter(KIMI),
        )
        .await;
        let fx = with_options(fx, json!({"brief": false})).await;
        fx.ask("Hi").await;
        let view = fx.ended().await;
        let end = of(&view, "end")[0];
        assert_eq!(end["helpers"]["cost_usd"], 0.0002, "{end}");
        assert_eq!(
            of(&view, "plan")[0]["router"],
            "openrouter:openai/gpt-oss-120b"
        );
    });
}
