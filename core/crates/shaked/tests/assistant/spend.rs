//! The question's spending limit in use: how many steps a model gets before its last call, what
//! a failed provider leaves for the backup, what a last call that can't pay to read a step's
//! results still keeps, and what a router that times out costs.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use serde_json::{json, Value};
use shaked::assistant::session::Session;

use super::{call, calls, of, text, with_options, Fx, Via};
use crate::support::fake_decisions::Reply;
use crate::support::fake_llm::{fake_streaming_llm, fake_streaming_llm_with};
use crate::support::fake_prices::{hosts, HostPrice};
use crate::support::{records, run};

/// What the model is told when a call is the question's last.
const LAST: &str = "This is your last step for this question.";

/// A model OpenRouter lists, with Kimi's prices of November 2026: the cheapest host, and the
/// dearest one, which the limit must hold for.
const KIMI: &str = "moonshotai/kimi-k3";
const CHEAP: HostPrice = (0.60, 2.50, Some(0.15), None);
const DEAR: HostPrice = (4.60, 23.00, None, None);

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

/// The calls made before the last one, by a model on OpenRouter with `prices` listed, whose
/// prompt starts at `tokens`; and what the question was charged.
async fn steps(tag: &str, model: &'static str, prices: &[HostPrice], tokens: i64) -> (usize, f64) {
    let real = (
        prices[0].0,
        prices[0].1,
        prices[0].2.unwrap_or(prices[0].0 / 10.0),
    );
    let llm = fake_streaming_llm_with(keeps_reading(tokens, real)).await;
    llm.prices.list(model, hosts(model, prices));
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

/// A model OpenRouter lists but the price table doesn't is priced at its dearest host: it gets
/// many steps at any prompt size, and the question stays under its limit.
#[test]
fn a_model_priced_by_openrouter_gets_many_steps() {
    run(async {
        for (tokens, least) in [(20_000, 20), (60_000, 10), (150_000, 10)] {
            let tag = format!("kimi{}", tokens / 1_000);
            let (made, charged) = steps(&tag, KIMI, &[CHEAP, DEAR], tokens).await;
            assert!(made >= least, "{tokens} tokens: {made} steps");
            assert!(charged <= 3.0, "{tokens} tokens: ${charged}");
        }
    });
}

/// A model dearer than any in the table is held to its own price, so it ends under the limit,
/// with fewer steps than the same model at Kimi's prices.
#[test]
fn a_model_dearer_than_any_listed_ends_under_the_limit() {
    run(async {
        let dearest = [(20.0, 100.0, None, None)];
        let (made, charged) = steps("dearest", "openai/o9-pro", &dearest, 20_000).await;
        assert!(charged <= 3.0, "${charged}");
        let (cheaper, _) = steps("dearestkimi", "openai/o9-mini", &[CHEAP, DEAR], 20_000).await;
        assert!(made < cheaper, "{made} and {cheaper} steps");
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

/// The list is asked for without a key, and once an hour, not for each question.
#[test]
fn the_price_list_is_asked_for_without_a_key() {
    run(async {
        let llm = fake_streaming_llm_with(keeps_reading(20_000, (0.6, 2.5, 0.15))).await;
        llm.prices.list(KIMI, hosts(KIMI, &[CHEAP, DEAR]));
        let fx = Fx::via("unkeyed", llm, Via::OpenRouter(KIMI)).await;
        let fx = with_options(fx, json!({"routing": "off", "brief": false})).await;
        fx.ask("Look around").await;
        fx.ended().await;
        fx.ask("Again").await;
        fx.ended().await;
        let seen = fx.llm.prices.seen();
        assert!(seen.iter().all(|s| s.authorization.is_none()), "{seen:?}");
        let kimi = seen.iter().filter(|s| s.model == KIMI).count();
        assert_eq!(kimi, 1, "{seen:?}");
    });
}

/// A list that never comes in time: it answers after a minute.
fn hanging(model: &str) -> Reply {
    Reply::After(
        Duration::from_secs(60),
        Box::new(hosts(model, &[CHEAP, DEAR])),
    )
}

/// The routers of an OpenRouter key have no price of their own. A question on Claude still
/// never waits for their list: it is asked for in the background, and the first call (the
/// router's) is made at once. Before that change it came after the 2 seconds a question waits.
#[test]
fn a_question_on_claude_never_waits_for_a_routers_price() {
    run(async {
        let plan = json!({"tier": "main", "read_first": [], "docs_query": "", "skill": ""});
        let answers = vec![call("route", plan), text("Done.")];
        let llm = fake_streaming_llm(answers).await;
        for router in ["openai/gpt-oss-120b", "deepseek/deepseek-v4.1-flash-1017"] {
            llm.prices.list(router, hanging(router));
        }
        let fx = Fx::via("routerprice", llm, Via::Claude).await;
        let fx = with_options(fx, json!({"brief": false})).await;
        let asked = Instant::now();
        fx.ask("How many worlds?").await;
        let view = fx.ended().await;
        assert_eq!(of(&view, "end")[0]["end"], "done", "{view}");
        let first = fx.llm.seen.lock().unwrap()[0].at;
        let waited = first.duration_since(asked);
        assert!(waited < Duration::from_millis(1_500), "{waited:?}");
        let seen = fx.llm.prices.seen();
        assert!(
            seen.iter().any(|s| s.model == "openai/gpt-oss-120b"),
            "{seen:?}"
        );
    });
}

/// A model on OpenRouter that answers without a price of its own needs its list: the question
/// waits for it, but 2 seconds at most, and then goes on, priced as before.
#[test]
fn a_question_waits_at_most_two_seconds_for_its_models_price() {
    run(async {
        let llm = fake_streaming_llm(vec![text("Done.")]).await;
        llm.prices.list(KIMI, hanging(KIMI));
        let fx = Fx::via("modelprice", llm, Via::OpenRouter(KIMI)).await;
        let fx = with_options(fx, json!({"routing": "off", "brief": false})).await;
        let asked = Instant::now();
        fx.ask("Look around").await;
        let view = fx.ended().await;
        assert_eq!(of(&view, "end")[0]["end"], "done", "{view}");
        let first = fx.llm.seen.lock().unwrap()[0].at;
        let waited = first.duration_since(asked);
        let (least, most) = (Duration::from_millis(1_900), Duration::from_secs(10));
        assert!(waited >= least && waited < most, "{waited:?}");
    });
}

/// The last call asks for no more than 8,000 tokens; the others for 16,000.
#[test]
fn the_last_call_asks_for_a_shorter_answer() {
    run(async {
        let llm = fake_streaming_llm_with(keeps_reading(60_000, (0.6, 2.5, 0.15))).await;
        llm.prices.list(KIMI, hosts(KIMI, &[CHEAP, DEAR]));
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
/// call (503), so that call keeps its estimate. The backup can't pay for a call with room for
/// another after it, but it can for a last one, so it still answers.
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
        let end = of(&view, "end").last().unwrap().to_owned().clone();
        assert_eq!(end["end"], "limit", "{end}");
        assert_eq!(of(&view, "text").last().unwrap()["text"], "Done.", "{view}");
        let last = fx.sent(fx.calls_made() - 1).to_string();
        assert!(last.contains(LAST), "the backup's call is the last");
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

/// One reply of [`READS`] long reads (about 200,000 bytes) and an edit, that cost $2.62.
fn reads_and_an_edit() -> (u16, Value) {
    let read = |n: usize| {
        let file = ["reference", "concepts", "assistant", "protocol"][n % 4];
        let args = json!({"file": format!("shakedown/docs/{file}.md"),
            "from": 1 + 250 * (n / 4), "lines": 250});
        (format!("r{n}"), "docs_read", args)
    };
    let reads: Vec<(String, &str, Value)> = (0..READS).map(read).collect();
    let body = json!({"format": "shakedown-scenario/1", "label": "Renamed",
        "world": "larkspur-plant", "task": "Keep SO-1001 on schedule."});
    let edit = json!({"name": "scenarios_put", "arguments": {"id": "supplier-slip", "body": body}});
    let mut all: Vec<(&str, &str, Value)> = (reads.iter())
        .map(|(id, n, a)| (id.as_str(), *n, a.clone()))
        .collect();
    all.push(("e1", "use_operation", edit));
    let mut step = calls(&all);
    step.1["usage"]["cost"] = json!(2.62);
    step
}

/// Long reads and an edit in one reply, of a question that then has room only for a last call:
/// in that call the reads keep how they ended and the start of what they said, and the edit its
/// whole result. Only that call is sent them short: the saved conversation, and so the next
/// question and the conversation after a restart, keeps every result whole.
#[test]
fn a_left_out_step_keeps_what_was_done() {
    run(async {
        let answers = vec![
            reads_and_an_edit(),
            text("Partly done."),
            text("It was renamed."),
        ];
        let via = Via::OpenRouter("anthropic/claude-opus-5.5");
        let fx = Fx::via("leftout", fake_streaming_llm(answers).await, via).await;
        let options = json!({"tier": "deep", "routing": "off", "brief": false});
        let fx = with_options(fx, options).await;
        fx.ask("Read the docs and rename it").await;
        let item = fx.waiting().await;
        fx.decide(&item, true, None).await;
        fx.ended().await;
        assert!(fx.scenario().contains("label: Renamed"));
        let told = fx.told(1);
        assert!(fx.sent(1).to_string().contains(LAST));
        is_left_out(&told);
        is_whole_after(&fx).await;
    });
}

/// The conversation of [`a_left_out_step_keeps_what_was_done`] keeps its results whole: as it
/// is saved, and so after a restart, and in the next question.
async fn is_whole_after(fx: &Fx) {
    let store = records(&fx.app.state.store);
    let (title, doc) = store.assistant_session(&fx.id).await.unwrap().unwrap();
    let back = Session::open(&fx.id, &title, &doc).unwrap();
    let after_restart = json!(back.messages()).to_string();
    assert!(!after_restart.contains(LEFT_OUT), "whole after a restart");
    fx.ask("Was it renamed?").await;
    fx.ended().await;
    let whole = fx.told(2);
    assert_eq!(whole.len(), READS + 1);
    for read in &whole[..READS] {
        assert!(read.len() > 2_000 && !read.contains(LEFT_OUT), "{read}");
    }
}

/// How many large edits [`a_step_of_large_changes_is_cut_to_their_starts`] makes.
const EDITS: usize = 5;

/// One reply of [`EDITS`] edits, each with a task of about 30,000 bytes that its result shows
/// again, that cost `usd`.
fn large_edits(usd: f64) -> (u16, Value) {
    let edit = |n: usize| {
        let task = format!(
            "Keep SO-1001 on schedule, take {n}. {}",
            "Check it. ".repeat(3_000)
        );
        let body = json!({"format": "shakedown-scenario/1", "label": format!("Take {n}"),
            "world": "larkspur-plant", "task": task});
        json!({"name": "scenarios_put", "arguments": {"id": format!("take-{n}"), "body": body}})
    };
    let ids: Vec<String> = (0..EDITS).map(|n| format!("e{n}")).collect();
    let all: Vec<(&str, &str, Value)> = (0..EDITS)
        .map(|n| (ids[n].as_str(), "use_operation", edit(n)))
        .collect();
    let mut step = calls(&all);
    step.1["usage"]["cost"] = json!(usd);
    step
}

/// A step of large changes, near the limit: nothing in it only reads, so its results are cut
/// last, each to how it ended and its start, never to a line. The last call is still made.
#[test]
fn a_step_of_large_changes_is_cut_to_their_starts() {
    run(async {
        let answers = vec![large_edits(2.45), text("Five takes saved.")];
        let via = Via::OpenRouter("anthropic/claude-opus-5.5");
        let fx = Fx::via("largechanges", fake_streaming_llm(answers).await, via).await;
        let options = json!({"tier": "deep", "routing": "off", "brief": false});
        let fx = with_options(fx, options).await;
        fx.ask("Save five takes").await;
        fx.agree_to_each(EDITS).await;
        let view = fx.ended().await;
        let answer = of(&view, "text").last().map(|t| t["text"].clone());
        assert_eq!(answer, Some(json!("Five takes saved.")), "{view}");
        let told = told_in(&fx.sent(1));
        assert_eq!(told.len(), EDITS, "{told:?}");
        for edit in &told {
            assert!(edit.starts_with("Done."), "{edit}");
            assert!(edit.contains("left out after its start"), "{edit}");
            assert!(edit.len() < 1_000 && edit.contains("Check it."), "{edit}");
        }
    });
}

/// The same edits with room to read them: their results stay whole.
#[test]
fn large_changes_with_room_stay_whole() {
    run(async {
        let answers = vec![large_edits(0.5), text("Five takes saved.")];
        let via = Via::OpenRouter("anthropic/claude-opus-5.5");
        let fx = Fx::via("largeroom", fake_streaming_llm(answers).await, via).await;
        let options = json!({"tier": "deep", "routing": "off", "brief": false});
        let fx = with_options(fx, options).await;
        fx.ask("Save five takes").await;
        fx.agree_to_each(EDITS).await;
        fx.ended().await;
        assert!(!fx.sent(1).to_string().contains(LAST));
        let told = told_in(&fx.sent(1));
        assert_eq!(told.len(), EDITS);
        assert!(told.iter().all(|t| t.len() > 20_000), "{told:?}");
    });
}

/// What `request` told the model of its calls: each result's text, also when it is in parts.
fn told_in(request: &Value) -> Vec<String> {
    let all = request["messages"].as_array().unwrap().iter();
    let words = |m: &Value| match &m["content"] {
        Value::Array(parts) => parts.iter().filter_map(|p| p["text"].as_str()).collect(),
        content => content.as_str().unwrap_or_default().to_string(),
    };
    all.filter(|m| m["role"] == "tool").map(words).collect()
}

/// What a shortened result says.
const LEFT_OUT: &str = "Its result was left out";

/// How many reads [`a_left_out_step_keeps_what_was_done`] makes.
const READS: usize = 12;

/// The reads of [`a_left_out_step_keeps_what_was_done`] say how they ended and how they began;
/// the edit's result is whole.
fn is_left_out(told: &[String]) {
    assert_eq!(told.len(), READS + 1, "{told:?}");
    let edit = &told[READS];
    assert!(
        edit.starts_with("The person agreed, and this has been done."),
        "{edit}"
    );
    assert!(edit.contains("Renamed"), "{edit}");
    for read in &told[..READS] {
        assert!(read.len() < 700, "{read}");
        assert!(read.starts_with("Done."), "{read}");
        assert!(read.contains("left out"), "{read}");
    }
}

/// A router that doesn't answer in time, before it said anything, costs only its prompt at
/// most: with its price from OpenRouter's list, less than a cent.
#[test]
fn a_router_that_times_out_costs_next_to_nothing() {
    run(async {
        let route = json!({"tier": "main", "read_first": [], "docs_query": "", "skill": ""});
        let answerer = move |body: &Value| match body["model"] == "openai/gpt-oss-120b" {
            true => (Duration::from_secs(4), call("route", route.clone())),
            false => (Duration::ZERO, text("Hello.")),
        };
        let llm = fake_streaming_llm_with(Arc::new(answerer)).await;
        let oss = "openai/gpt-oss-120b";
        llm.prices
            .list(oss, hosts(oss, &[(0.10, 0.50, None, None)]));
        let deepseek = "deepseek/deepseek-v4.1-flash-1017";
        llm.prices
            .list(deepseek, hosts(deepseek, &[(0.20, 0.80, None, None)]));
        let fx = Fx::via("slowrouter", llm, Via::OpenRouter(KIMI)).await;
        let fx = with_options(fx, json!({"brief": false})).await;
        fx.ask("Hi").await;
        let view = fx.ended().await;
        let end = of(&view, "end")[0];
        let helpers = end["helpers"]["cost_usd"].as_f64().unwrap();
        assert!(helpers < 0.01, "{end}");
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
