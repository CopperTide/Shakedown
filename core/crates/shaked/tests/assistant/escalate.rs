//! Escalation: when the fast tier the router picked struggles, the answer goes on at the main
//! tier, once, and says so. Claude's tiers on OpenRouter, so each request names its model; the
//! router (an open model there) is the first request of each question.

use serde_json::{json, Value};

use super::{call, calls, of, rename, text, with_options, Fx, Via};
use crate::support::fake_llm::fake_streaming_llm;
use crate::support::run;

const FAST: &str = "anthropic/claude-haiku-5.5";
const MAIN: &str = "anthropic/claude-sonnet-5.5";

fn routed(tier: &str) -> (u16, Value) {
    let plan = json!({"tier": tier, "read_first": [], "docs_query": "", "skill": ""});
    call("route", plan)
}

/// One reply of three calls that fail: there is no such run.
fn three_failures() -> (u16, Value) {
    let missing = |id: &'static str| (id, "runs_overview", json!({"id": format!("no-run-{id}")}));
    calls(&[missing("a"), missing("b"), missing("c")])
}

async fn fx(tag: &str, answers: Vec<(u16, Value)>) -> Fx {
    let llm = fake_streaming_llm(answers).await;
    Fx::via(tag, llm, Via::OpenRouter("anthropic/claude-opus-5.5")).await
}

/// The model of each request.
fn models(fx: &Fx) -> Vec<String> {
    let seen = fx.llm.seen.lock().unwrap();
    let model = |s: &crate::support::fake_llm::Seen| s.body["model"].as_str().unwrap().to_string();
    seen.iter().map(model).collect()
}

/// The notices that say the answer went on at the main tier. Each says so in a field the page
/// reads, and in words with the name the page gives the tier.
async fn escalations(fx: &Fx) -> usize {
    let view = fx.ended().await;
    let notices = of(&view, "notice").into_iter();
    let switched = notices.filter(|n| !n["switched"].is_null());
    let main = json!({"tier": "main", "model": format!("openrouter:{MAIN}")});
    let said =
        |n: &&Value| n["switched"] == main && n["text"].as_str().unwrap().contains("Standard");
    switched.inspect(|n| assert!(said(n), "{n}")).count()
}

/// When the provider fails, the answer goes on with the same tier on another, and the notice
/// names it in the same field.
#[test]
fn a_switch_of_provider_is_named_in_the_notice() {
    run(async {
        let llm = fake_streaming_llm(vec![text("Done.")]).await;
        let fx = Fx::via("switch", llm, Via::Claude).await;
        let fx = with_options(fx, json!({"routing": "off"})).await;
        fx.ask("Hi").await;
        let view = fx.ended().await;
        let notice = of(&view, "notice")[0];
        let to = json!({"tier": "main", "model": format!("openrouter:{MAIN}")});
        assert_eq!(notice["switched"], to, "{notice}");
        assert_eq!(models(&fx), [MAIN]);
        assert_eq!(of(&view, "text")[0]["text"], "Done.");
    });
}

/// A provider that turns a call away before it runs the model (401) billed nothing: the call
/// costs nothing, so the backup still gets the question's last call, though the router's left
/// little.
#[test]
fn a_call_turned_away_costs_nothing_so_the_backup_still_answers() {
    run(async {
        let mut route = routed("main");
        route.1["usage"]["cost"] = json!(2.6);
        let llm = fake_streaming_llm(vec![route, text("Done.")]).await;
        let fx = Fx::via("unbilled", llm, Via::Claude).await;
        fx.ask("Hi").await;
        let view = fx.ended().await;
        assert_eq!(of(&view, "text").last().unwrap()["text"], "Done.", "{view}");
        assert_eq!(models(&fx)[1..], [MAIN], "the backup answered");
        let end = of(&view, "end")[0];
        let cost = end["usage"]["cost_usd"].as_f64().unwrap();
        assert!((2.6..2.65).contains(&cost), "{end}");
    });
}

/// Three calls that end in an error hand the answer to the main tier, once: more errors later
/// change nothing.
#[test]
fn three_errors_hand_the_answer_to_the_main_tier_once() {
    run(async {
        let answers = vec![
            routed("fast"),
            three_failures(),
            three_failures(),
            text("Done."),
        ];
        let fx = fx("escalate", answers).await;
        fx.ask("Why did it fail?").await;
        assert_eq!(escalations(&fx).await, 1);
        assert_eq!(models(&fx)[1..], [FAST, MAIN, MAIN]);
    });
}

/// A person's no is no error, but more than eight steps hand the answer over too.
#[test]
fn a_no_is_no_error_but_many_steps_hand_over() {
    run(async {
        let declined = [rename("A"), rename("B"), rename("C")];
        let read = call(
            "use_operation",
            json!({"name": "worlds_list", "arguments": {}}),
        );
        let mut answers = vec![routed("fast")];
        answers.extend(declined);
        answers.extend(std::iter::repeat_n(read, 5));
        answers.push(text("Done."));
        let fx = fx("manysteps", answers).await;
        fx.ask("Rename it").await;
        let mut decided = vec![];
        for _ in 0..3 {
            let item = fx.waiting_besides(&decided).await;
            fx.decide(&item, false, None).await;
            decided.push(item["id"].clone());
        }
        assert_eq!(escalations(&fx).await, 1);
        let models = models(&fx);
        assert_eq!(
            models[1..9],
            [FAST; 8],
            "three noes and five reads stay fast"
        );
        assert_eq!(models[9], MAIN, "the ninth step goes on at the main tier");
    });
}

/// A tier the options fix never changes, nor does one the router picked above fast, nor any
/// with `escalate: false`.
#[test]
fn a_fixed_or_higher_tier_never_changes() {
    run(async {
        let mut fx = fx("fixed", vec![]).await;
        let cases = [
            (json!({"tier": "fast"}), "fast", FAST),
            (json!({"escalate": false}), "fast", FAST),
            (json!({}), "main", MAIN),
        ];
        for (n, (options, tier, model)) in cases.into_iter().enumerate() {
            let answers = [routed(tier), three_failures(), text("Done.")];
            fx.llm.answers.lock().unwrap().extend(answers);
            fx = with_options(fx, options).await;
            fx.ask("Why did it fail?").await;
            assert_eq!(escalations(&fx).await, 0, "case {n}");
            assert_eq!(
                models(&fx)[n * 3 + 1..n * 3 + 3],
                [model, model],
                "case {n}"
            );
        }
    });
}
