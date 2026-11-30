//! Subagents over the real routes. The scripted model answers each request by who sent it: the
//! parent's turns in order, and a subagent's by its task and its turn, since subagents work at
//! the same time. It stands in for OpenRouter, which reports what each call cost.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde_json::{json, Value};
use shaked::model::EventKind;

use super::{call, calls, of, text, with_options, Fx, Via};
use crate::support::fake_llm::{fake_streaming_llm_with, StreamAnswerer};
use crate::support::{records, run, team_of};

type Scripted = (Duration, (u16, Value));

/// The task of a subagent's request, or `None` for the parent's; and how many turns it had.
fn who(body: &Value) -> (Option<String>, usize) {
    let messages = body["messages"].as_array().unwrap();
    let turn = messages.iter().filter(|m| m["role"] == "assistant").count();
    let system = messages[0]["content"].as_str().unwrap_or_default();
    let task = system.starts_with("You are a subagent");
    let task = task.then(|| messages[1]["content"].as_str().unwrap().to_string());
    (task, turn)
}

/// The parent answers with what `parent` gives for its request; a subagent with what `sub`
/// gives for its task and its turn.
fn scripted(
    parent: impl Fn(&Value) -> (u16, Value) + Send + Sync + 'static,
    sub: impl Fn(&str, usize) -> Scripted + Send + Sync + 'static,
) -> StreamAnswerer {
    Arc::new(move |body| match who(body) {
        (None, _) => (Duration::ZERO, parent(body)),
        (Some(task), turn) => sub(&task, turn),
    })
}

/// The parent answers with `parent`, by its turn.
fn script(
    parent: Vec<(u16, Value)>,
    sub: impl Fn(&str, usize) -> Scripted + Send + Sync + 'static,
) -> StreamAnswerer {
    let by_turn = move |body: &Value| parent[who(body).1.min(parent.len() - 1)].clone();
    scripted(by_turn, sub)
}

/// A conversation with routing off, so the parent's first call is the first request.
async fn fx(tag: &str, answerer: StreamAnswerer, options: Value) -> Fx {
    let llm = fake_streaming_llm_with(answerer).await;
    let fx = Fx::via(tag, llm, Via::OpenRouter("m")).await;
    let mut options = options;
    options["routing"] = json!("off");
    with_options(fx, options).await
}

fn now(answer: (u16, Value)) -> Scripted {
    (Duration::ZERO, answer)
}

fn costing(mut answer: (u16, Value), usd: f64) -> (u16, Value) {
    answer.1["usage"]["cost"] = json!(usd);
    answer
}

fn delegate<T: AsRef<str>>(tasks: &[(&str, T)]) -> (u16, Value) {
    let tasks: Vec<Value> = (tasks.iter())
        .map(|(agent, task)| json!({"agent": agent, "task": task.as_ref()}))
        .collect();
    call("delegate", json!({ "tasks": tasks }))
}

fn report(answer: &str, claims: Value) -> (u16, Value) {
    let report = json!({"answer": answer, "claims": claims, "open_questions": []});
    call("report", report)
}

fn refused() -> (u16, Value) {
    (400, json!({"error": {"message": "no such model"}}))
}

/// The `delegate` item once the answer ended, and its results.
async fn delegated(fx: &Fx) -> (Value, Vec<Value>) {
    let view = fx.ended().await;
    let item = of(&view, "tool")[0].clone();
    assert_eq!(item["name"], "delegate", "{view}");
    let results = item["result"]["results"].as_array().cloned();
    (item, results.unwrap_or_default())
}

fn states(item: &Value) -> Vec<String> {
    let rows = item["subagents"].as_array().unwrap().iter();
    rows.map(|r| r["state"].as_str().unwrap().to_string())
        .collect()
}

/// The requests of the subagent whose task names `task`, or (`None`) of the parent, in order.
fn requests_of(fx: &Fx, task: Option<&str>) -> Vec<(Instant, Value)> {
    let seen = fx.llm.seen.lock().unwrap();
    let of_it = seen.iter().filter(|s| match (who(&s.body).0, task) {
        (Some(asked), Some(task)) => asked.contains(task),
        (None, None) => true,
        _ => false,
    });
    of_it.map(|s| (s.at, s.body.clone())).collect()
}

/// What a request told the model of its calls.
fn tool_messages(body: &Value) -> Vec<String> {
    let all = body["messages"].as_array().unwrap().iter();
    let tool = all.filter(|m| m["role"] == "tool");
    tool.map(|m| m["content"].as_str().unwrap().to_string())
        .collect()
}

/// A failed run whose one step is a tool call that answered "order SO-1001 ships late": its
/// branch and the step's number.
async fn a_run(fx: &Fx) -> (String, i64) {
    let store = records(&fx.app.state.store);
    let team = team_of(vec![]);
    let run = store.create_run("27", &team).await.unwrap();
    let changes = json!({});
    let branch = store.create_branch(&run, None, &team, &changes, None);
    let branch = branch.await.unwrap();
    let step = json!({"name": "lookup", "args": {"order": "SO-1001"},
        "result": "order SO-1001 ships late"});
    let step = store.append(&branch, Some("a"), EventKind::ToolCall, step);
    let seq = step.await.unwrap().seq;
    (branch, seq)
}

/// Three subagents: the first reports late with one true and one made-up quote from the run
/// `quoted` will name, the second fails, the third reports at once.
fn three_kinds(quoted: Arc<Mutex<Option<(String, i64)>>>) -> StreamAnswerer {
    let sub = move |task: &str, _: usize| {
        let (branch, step) = quoted.lock().unwrap().clone().unwrap();
        let quote = |q: &str| json!([{"branch": branch, "step": step, "quote": q}]);
        let claims = json!([{"claim": "It ships late.", "evidence": quote("ships late")},
            {"claim": "It ships on time.", "evidence": quote("ships on time")}]);
        match task {
            t if t.contains("first") => (Duration::from_millis(300), report("Late.", claims)),
            t if t.contains("second") => now(refused()),
            _ => now(report("Nothing in the docs.", json!([]))),
        }
    };
    let tasks = [
        ("trace-investigator", "first"),
        ("run-comparer", "second"),
        ("docs-researcher", "third"),
    ];
    script(vec![delegate(&tasks), text("Done.")], sub)
}

/// Results come in the order of the tasks, whichever ends first. One that fails fails no other.
/// A quote that is in its step makes a claim verified; one that isn't leaves it unverified.
#[test]
fn reports_come_in_order_and_one_failure_fails_no_other() {
    run(async {
        let quoted = Arc::new(Mutex::new(None));
        let fx = fx("delegated", three_kinds(quoted.clone()), json!({})).await;
        *quoted.lock().unwrap() = Some(a_run(&fx).await);
        fx.ask("Look into it").await;
        let (item, results) = delegated(&fx).await;
        let agents: Vec<&Value> = results.iter().map(|r| &r["agent"]).collect();
        assert_eq!(
            agents,
            ["trace-investigator", "run-comparer", "docs-researcher"]
        );
        assert_eq!(states(&item), ["reported", "failed", "reported"]);
        assert!(results[1]["error"]
            .as_str()
            .unwrap()
            .contains("no such model"));
        let claims = &results[0]["report"]["claims"];
        assert_eq!(claims[0]["verified"], true);
        assert_eq!(claims[1]["verified"], false);
        let problem = claims[1]["evidence"][0]["problem"].as_str().unwrap();
        assert!(problem.contains("doesn't contain"), "{problem}");
        assert_eq!(item["state"], "done");
        let parent = requests_of(&fx, None);
        let told = &tool_messages(&parent[1].1)[0];
        assert!(told.contains("\"verified\":false") && told.contains("Nothing in the docs."));
    });
}

/// A docs researcher that first calls three tools it may not use and one it may, then reports.
fn tries_tools_of_others() -> StreamAnswerer {
    let world = json!({"id": "larkspur-plant", "body": {}});
    let tried = calls(&[
        ("a", "worlds_put", world),
        ("b", "app_act", json!({"steps": []})),
        ("c", "runs_list", json!({})),
        ("d", "docs_search", json!({"query": "worlds"})),
    ]);
    let sub = move |_: &str, turn: usize| match turn {
        0 => now(tried.clone()),
        _ => now(report("Read the docs.", json!([]))),
    };
    let tasks = [("docs-researcher", "what is a world")];
    script(vec![delegate(&tasks), text("Done.")], sub)
}

/// A subagent is offered only its agent's tools, and a call of any other is refused when it
/// runs: one that would write, one of the app, and one that only reads but isn't its own.
#[test]
fn a_subagent_can_not_use_a_tool_that_is_not_its_own() {
    run(async {
        let fx = fx("ownonly", tries_tools_of_others(), json!({})).await;
        fx.ask("What is a world?").await;
        let (_, results) = delegated(&fx).await;
        assert_eq!(results[0]["state"], "reported");
        let asked = requests_of(&fx, Some("what is a world"));
        let offered = asked[0].1["tools"].as_array().unwrap().iter();
        let offered: Vec<&Value> = offered.map(|t| &t["function"]["name"]).collect();
        assert_eq!(offered, ["docs_search", "docs_read", "report"]);
        let told = tool_messages(&asked[1].1);
        for refused in &told[..3] {
            assert!(
                refused.contains("isn't one of your tools, so nothing ran"),
                "{refused}"
            );
        }
        assert!(!told[3].starts_with("Error"), "{}", told[3]);
    });
}

/// How a result ended: its state, the limit that ended it, and its steps.
fn ended_by(result: &Value) -> (&str, &str, u64) {
    let text = |key: &str| result[key].as_str().unwrap_or_default();
    (
        text("state"),
        text("limit"),
        result["steps"].as_u64().unwrap(),
    )
}

/// At its limit of calls a subagent gets one last call, and reports; at its limit of money it
/// gets one too, and when it doesn't report then, its result says so with what it found.
#[test]
fn a_subagent_reports_at_its_limit_or_says_why_not() {
    run(async {
        let sub = |task: &str, turn: usize| match (task.contains("count"), turn) {
            (true, 9) => now(report("Counted.", json!([]))),
            (true, _) => now(call("docs_search", json!({"query": format!("q{turn}")}))),
            (false, _) => now(costing(text("Still looking."), 0.3)),
        };
        let tasks = [("docs-researcher", "count"), ("run-comparer", "spend")];
        let answerer = script(vec![delegate(&tasks), text("Done.")], sub);
        let fx = fx("limits", answerer, json!({})).await;
        fx.ask("Count and spend").await;
        let (item, results) = delegated(&fx).await;
        let (counted, spent) = (&results[0], &results[1]);
        assert_eq!(ended_by(counted), ("reported", "calls", 10));
        let last = &requests_of(&fx, Some("count"))[9].1;
        assert!(last["messages"]
            .to_string()
            .contains("This is your last call"));
        assert_eq!(ended_by(spent), ("failed", "cost", 2));
        assert!(
            spent["error"].as_str().unwrap().contains("didn't report"),
            "{spent}"
        );
        assert!(spent["found"].as_str().unwrap().contains("Still looking."));
        let cost = item["subagents"][1]["cost_usd"].as_f64().unwrap();
        assert!((cost - 0.6).abs() < 1e-9, "{item}");
    });
}

/// Subagents share the question's limit: the parent's spending counts against theirs, theirs
/// against the parent's. At it a subagent makes no further call, not even to report, so several
/// at once can't go far over it. The answer ends at its own limit with everything counted.
#[test]
fn subagents_and_the_parent_share_one_limit() {
    run(async {
        let sub = |_: &str, turn: usize| match turn {
            0 => now(costing(text("Looking."), 0.2)),
            _ => now(report("Little.", json!([]))),
        };
        let first = costing(delegate(&[("trace-investigator", "look")]), 2.9);
        let answerer = script(vec![first, text("Done.")], sub);
        let fx = fx("shared", answerer, json!({})).await;
        fx.ask("Look").await;
        let (_, results) = delegated(&fx).await;
        assert_eq!(results[0]["limit"], "question", "{results:?}");
        assert_eq!(ended_by(&results[0]), ("failed", "question", 1));
        assert!(results[0]["found"].as_str().unwrap().contains("Looking."));
        let view = fx.view().await;
        let end = of(&view, "end")[0];
        assert_eq!(end["end"], "limit", "the parent's next call was its last");
        let cost = |u: &Value| u["cost_usd"].as_f64().unwrap();
        assert!((cost(&end["usage"]) - 3.1).abs() < 1e-9, "{end}");
        assert!((cost(&end["helpers"]) - 0.2).abs() < 1e-9, "{end}");
    });
}

/// Stopping the answer stops every subagent: nothing more is asked of the model, each row says
/// so, and what they spent until then counts.
#[test]
fn stopping_the_answer_stops_every_subagent() {
    run(async {
        let sub = |task: &str, turn: usize| match (task.contains("quick"), turn) {
            (true, 0) => now(costing(text("One step."), 0.1)),
            _ => (Duration::from_secs(5), report("Too late.", json!([]))),
        };
        let tasks = [("trace-investigator", "quick"), ("run-comparer", "slow")];
        let answerer = script(vec![delegate(&tasks), text("Done.")], sub);
        let fx = fx("stopped", answerer, json!({})).await;
        fx.ask("Look").await;
        let one_step = |v: &Value| {
            let tools = of(v, "tool");
            tools
                .first()
                .is_some_and(|t| t["subagents"][0]["steps"] == 1)
        };
        fx.until("took a step", one_step).await;
        assert_eq!(fx.app.post(&fx.path("/stop"), json!({})).await.0, 200);
        let view = fx.ended().await;
        let item = of(&view, "tool")[0];
        assert_eq!(item["state"], "stopped");
        assert_eq!(states(item), ["stopped", "stopped"]);
        let end = of(&view, "end")[0];
        assert_eq!(end["end"], "stopped");
        assert!(end["usage"]["cost_usd"].as_f64().unwrap() >= 0.1, "{end}");
        let asked = fx.calls_made();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(fx.calls_made(), asked, "nothing more was asked");
    });
}

/// How long the first subagent of each question waits before its answer begins.
const FIRST_WAIT: Duration = Duration::from_millis(400);

/// Three subagents of one agent for the question `ask NAME`, tasks `NAME-1` to `NAME-3`. The
/// first one's answer begins after [`FIRST_WAIT`]; for `broken`, it then fails.
fn one_prompt() -> StreamAnswerer {
    let parent = |body: &Value| {
        let asked = body["messages"].to_string();
        let names = ["warm", "cold", "broken"].into_iter();
        let name = names.clone().find(|n| asked.contains(&format!("ask {n}")));
        match (who(body).1, name) {
            (0, Some(name)) => {
                let tasks = [1, 2, 3].map(|n| ("trace-investigator", format!("{name}-{n}")));
                delegate(&tasks)
            }
            _ => text("Done."),
        }
    };
    let sub = |task: &str, _: usize| match task {
        t if t.contains("broken-1") => (FIRST_WAIT, refused()),
        t if t.contains("-1") => (FIRST_WAIT, report("First.", json!([]))),
        _ => now(report("Next.", json!([]))),
    };
    scripted(parent, sub)
}

/// How long after the first subagent of `name` each of the others was started.
fn started_after_first(fx: &Fx, name: &str) -> Vec<Duration> {
    let first = requests_of(fx, Some(&format!("{name}-1")))[0].0;
    let rest = [2, 3].map(|n| requests_of(fx, Some(&format!("{name}-{n}")))[0].0);
    rest.iter().map(|at| at.duration_since(first)).collect()
}

/// Subagents with one prompt start once the first one's answer begins, or once it failed; with
/// `warm: false`, all at once.
#[test]
fn subagents_with_one_prompt_wait_for_the_first() {
    run(async {
        let fx = fx("warm", one_prompt(), json!({})).await;
        fx.ask("ask warm").await;
        delegated(&fx).await;
        let warm = started_after_first(&fx, "warm");
        assert!(
            warm.iter()
                .all(|d| *d >= FIRST_WAIT - Duration::from_millis(50)),
            "{warm:?}"
        );
        let fx = with_options(fx, json!({"routing": "off", "warm": false})).await;
        fx.ask("ask cold").await;
        delegated(&fx).await;
        let cold = started_after_first(&fx, "cold");
        assert!(cold.iter().all(|d| *d < FIRST_WAIT / 2), "{cold:?}");
        let fx = with_options(fx, json!({"routing": "off"})).await;
        fx.ask("ask broken").await;
        let (item, _) = delegated(&fx).await;
        assert_eq!(states(&item), ["failed", "reported", "reported"]);
        let broken = started_after_first(&fx, "broken");
        assert!(broken
            .iter()
            .all(|d| *d >= FIRST_WAIT - Duration::from_millis(50)));
    });
}

/// `delegate: false` leaves the tool and what the instructions say of subagents out.
#[test]
fn delegate_false_leaves_the_tool_out() {
    run(async {
        let answerer = script(vec![text("Ok.")], |_, _| now(text("unused")));
        let fx = fx("nodelegate", answerer, json!({"delegate": false})).await;
        fx.ask("Hi").await;
        fx.ended().await;
        let sent = fx.sent(0);
        assert!(!sent["tools"].to_string().contains("\"delegate\""));
        assert!(!sent["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("delegate"));
        let fx = with_options(fx, json!({"routing": "off"})).await;
        fx.ask("Hi").await;
        fx.ended().await;
        assert!(fx.sent(1)["tools"].to_string().contains("\"delegate\""));
    });
}
