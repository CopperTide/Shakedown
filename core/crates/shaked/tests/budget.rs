//! A run's model-spend limit (`max_cost_usd`, `src/budget.rs`), without a model:
//! - a Claude Code session whose stream shows a call that takes the run past its limit has its
//!   turn stopped at once (the process is not waited for), as a budget failure, and its end
//!   counts the live estimate as its cost;
//! - an `http` agent that reports a cost over the limit ends its run `budget_exceeded`, scored
//!   (a failure), with the limit in `RunStart` and in `GET /api/branches/{id}`;
//! - a fork may be given its own limit (`max_cost_usd` on the fork), held to its own spend from
//!   the fork point; without one it keeps its parent's.
mod support;
use support::records;
use support::team_of;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use axum::{routing::post, Json, Router};
use serde_json::{json, Value};
use shaked::{
    agents::{
        claude::ClaudeDriver,
        session::{SessionStart, Turn},
        AgentResult, Driver, FailureKind,
    },
    exec::BranchCtx,
    model::*,
    store::Store,
};
use support::packages::TestHub;
use support::{app, live, run};

fn member(id: &str, kind: AgentKind, model: &str) -> AgentSpec {
    AgentSpec::new(id, kind).with_model(model).with_prompt("p")
}

/// A stand-in for `claude` (stream-json): on its first input it shows one Haiku call with 50 M
/// cache-read tokens (USD 2.50 at the long-context rate), then works on for a minute.
fn fake_claude(dir: &std::path::Path) -> String {
    let path = dir.join("claude");
    let call = json!({"type": "assistant", "message": {"id": "msg_1", "model": "claude-haiku-5-5",
        "usage": {"input_tokens": 10, "cache_read_input_tokens": 50_000_000, "output_tokens": 5},
        "content": [{"type": "text", "text": "thinking"}]}});
    support::write_script(&path, &format!("read line\necho '{call}'\nsleep 60"));
    path.to_string_lossy().into_owned()
}

/// A live branch of a retail world for one Claude Code agent, its run limited to USD 1.
async fn claude_branch(hub: &TestHub, store: &Arc<Store>) -> (Team, Arc<BranchCtx>) {
    let team = team_of(vec![member("lead", AgentKind::ClaudeCode, "haiku")]);
    let run_id = records(store).create_run("task", &team).await.unwrap();
    let branch = records(store)
        .create_branch(&run_id, None, &team, &json!([]), None)
        .await
        .unwrap();
    let world = hub.start_world("retail", &branch).await;
    let rules = Rules::new(Runner::Dispatch).with_max_cost(Some(1.0));
    let ctx = BranchCtx::new(branch, world, team.clone(), "task".into()).with_rules(rules);
    let ctx = support::in_store(ctx, store);
    (team, Arc::new(ctx))
}

/// One turn of the fake `claude` on `ctx`: how it ended, the session's end, and how long it took.
async fn one_turn(ctx: &Arc<BranchCtx>, spec: AgentSpec) -> (Turn, AgentResult, Duration) {
    let dir = tempfile::tempdir().unwrap();
    let mut driver = ClaudeDriver::new("http://127.0.0.1:9");
    driver.binary = fake_claude(dir.path());
    let start = SessionStart {
        branch: ctx.clone(),
        spec,
    };
    let mut session = driver.session(start).await.unwrap();
    let since = Instant::now();
    let turn = session.turn("go".into()).await;
    let took = since.elapsed();
    let end = session.end(true).await;
    (turn, end, took)
}

#[test]
fn a_claude_turn_over_the_limit_is_stopped_at_once_and_its_estimate_is_its_cost() {
    run(async {
        let hub = TestHub::new(&[]);
        let (store, _clean) = app::meta_store("budget", "claude").await;
        let (team, ctx) = claude_branch(&hub, &store).await;
        let (turn, end, took) = one_turn(&ctx, team.agents[0].clone()).await;
        assert!(took < Duration::from_secs(20), "the turn was waited out");
        assert_eq!(turn.failure, Some(FailureKind::Budget), "{turn:?}");
        let why = turn.error.unwrap();
        assert!(
            why.contains("USD 2.50") && why.contains("USD 1.00"),
            "{why}"
        );
        let cost = end.cost_usd.unwrap();
        assert!((cost - 2.5).abs() < 0.01, "{cost}");
        assert_eq!(end.cost_source.as_deref(), Some("list_price_estimate"));
        let calls = records(&store).events(&ctx.branch_id).await.unwrap();
        assert!(calls.iter().any(|e| e.kind == EventKind::ModelCall));
        ctx.world.stop().await;
    });
}

/// An `http` agent that does nothing and reports USD 0.25.
async fn spender() -> String {
    let app = Router::new().route(
        "/run",
        post(|Json(body): Json<Value>| async move {
            if body["type"] == "hello" {
                return Json(json!({"name": "Spender"}));
            }
            Json(
                json!({"ok": true, "usage": {"input_tokens": 1000, "output_tokens": 10},
                        "cost_usd": 0.25}),
            )
        }),
    );
    let (listener, base) = app::bind().await;
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("{base}/run")
}

async fn post_run(base: &str, body: Value) -> (u16, Value) {
    let req = reqwest::Client::new().post(format!("{base}/api/runs"));
    app::send(req.json(&body)).await
}

async fn get(base: &str, path: &str) -> Value {
    app::send(reqwest::Client::new().get(format!("{base}{path}")))
        .await
        .1
}

#[test]
fn a_run_whose_reported_cost_passes_its_limit_ends_budget_exceeded_and_scored() {
    run(async {
        let hub = TestHub::new(&[]);
        let (store, _clean) = app::meta_store("budget", "http").await;
        let (state, base) = app::idle_app(store, hub.hub.clone(), None, |_| {}).await;
        let url = spender().await;
        let team = json!({"id": "t", "name": "T", "agents": [
            {"id": "remote", "name": "Remote", "kind": "http", "url": url}]});
        let post = |body: Value| post_run(&base, body);
        let (st, v) = post(json!({"task_id": "27", "team": team, "max_cost_usd": 0})).await;
        assert_eq!(st, 400, "{v}");
        let (st, v) = post(json!({"task_id": "27", "team": team, "max_cost_usd": 0.1})).await;
        assert_eq!(st, 200, "{v}");
        let id = v["branch_id"].as_str().unwrap();
        let b = live::ended(&state, id).await;
        assert_eq!(b.status, BranchStatus::BudgetExceeded, "{:?}", b.error);
        assert!(b.error.unwrap().contains("USD 0.25"));
        let evs = records(&state.store).events(id).await.unwrap();
        assert!(
            evs.iter().any(|e| e.kind == EventKind::Check),
            "scored as it stood"
        );
        let start = evs.iter().find(|e| e.kind == EventKind::RunStart).unwrap();
        assert_eq!(start.payload["max_cost_usd"], 0.1);
        let shown = get(&base, &format!("/api/branches/{id}")).await;
        assert_eq!(shown["budget"]["max_cost_usd"], 0.1);
        assert_eq!(shown["status"], "budget_exceeded");
    });
}

/// An `http` agent that answers its run once `go` is notified: `fail` with HTTP 500, else
/// never.
async fn waiting_agent(go: Arc<tokio::sync::Notify>, fail: bool) -> String {
    let app = Router::new().route(
        "/run",
        post(move |Json(body): Json<Value>| {
            let go = go.clone();
            async move {
                if body["type"] == "hello" {
                    return (axum::http::StatusCode::OK, Json(json!({"name": "Waiter"})));
                }
                go.notified().await;
                if !fail {
                    std::future::pending::<()>().await;
                }
                (
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({})),
                )
            }
        }),
    );
    let (listener, base) = app::bind().await;
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("{base}/run")
}

/// A local run over its estimate: its app (with what drops its database), base and branch.
struct Local {
    state: Arc<shaked::app::AppState>,
    base: String,
    id: String,
    _hub: TestHub,
    _clean: support::pg::Cleanup,
}

/// A local run of the agent at `url` with a limit of USD 0.1, its estimate put past it (by its
/// own count, not the control box's word).
async fn over_its_estimate(url: &str, tag: &str) -> Local {
    let hub = TestHub::new(&[]);
    let (store, clean) = app::meta_store("budget", tag).await;
    let (state, base) = app::idle_app(store, hub.hub.clone(), None, |_| {}).await;
    let team = json!({"id": "t", "name": "T", "agents": [
        {"id": "remote", "name": "Remote", "kind": "http", "url": url}]});
    let body = json!({"task_id": "27", "team": team, "max_cost_usd": 0.1});
    let (st, v) = post_run(&base, body).await;
    assert_eq!(st, 200, "{v}");
    let id = v["branch_id"].as_str().unwrap().to_string();
    let ctx = loop {
        if let Some(ctx) = state.live.get(&id) {
            break ctx;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    ctx.budget.add("remote", 1.0);
    assert!(ctx.budget.over().is_some() && ctx.budget.forced().is_none());
    Local {
        state,
        base,
        id,
        _hub: hub,
        _clean: clean,
    }
}

/// Only the control box's word turns a stop into `budget_exceeded`: a person's stop of a local
/// run stays `stopped`, its estimate past its limit or not.
#[test]
fn a_local_stop_stays_stopped_over_its_estimate() {
    run(async {
        let go = Arc::new(tokio::sync::Notify::new());
        let url = waiting_agent(go.clone(), false).await;
        let run = over_its_estimate(&url, "stop").await;
        let stop = format!("{}/api/branches/{}/stop", run.base, run.id);
        let req = reqwest::Client::new().post(stop);
        assert_eq!(app::send(req.json(&json!({}))).await.0, 200);
        let b = live::ended(&run.state, &run.id).await;
        assert_eq!(b.status, BranchStatus::Stopped, "{:?}", b.error);
    });
}

/// A local agent's genuine infrastructure failure stays `infra_error`, its estimate past its
/// limit or not.
#[test]
fn a_local_infra_failure_stays_infra_error_over_its_estimate() {
    run(async {
        let go = Arc::new(tokio::sync::Notify::new());
        let url = waiting_agent(go.clone(), true).await;
        let run = over_its_estimate(&url, "infra").await;
        go.notify_one();
        let b = live::ended(&run.state, &run.id).await;
        assert_eq!(b.status, BranchStatus::InfraError, "{:?}", b.error);
    });
}

/// The providers: only `local:pod`, the fake server at `base`, at USD 1,000 per million tokens
/// (one call of the fake's 876 tokens costs about USD 0.88).
fn rated_pod(base: &str) -> shaked::providers::ProviderConfig {
    use shaked::providers::{Endpoint, LocalEndpoint, ProviderConfig, Rate};
    let mut providers = ProviderConfig::default();
    let rate = Some(Rate {
        input_per_mtok: 1000.0,
        output_per_mtok: 1000.0,
    });
    let endpoint = Endpoint::new(base, None);
    providers.locals.push(LocalEndpoint {
        name: "pod".into(),
        endpoint,
        rate,
    });
    providers.default = "local:pod".into();
    providers
}

type Statuses = Arc<std::sync::Mutex<Vec<u16>>>;

/// An `http` agent whose own loop calls its model through `gateway_url` with its token, up to
/// five times, until a call is refused, then says it failed: the statuses its calls got.
async fn gateway_caller(statuses: Statuses) -> String {
    let app = Router::new().route(
        "/run",
        post(move |Json(body): Json<Value>| {
            let statuses = statuses.clone();
            async move {
                let url = format!("{}/chat/completions", body["gateway_url"].as_str().unwrap());
                let call = json!({"model": "m", "messages": [{"role": "user", "content": "go"}]});
                for _ in 0..5 {
                    let req = reqwest::Client::new()
                        .post(&url)
                        .bearer_auth(body["token"].as_str().unwrap());
                    let status = req.json(&call).send().await.unwrap().status().as_u16();
                    statuses.lock().unwrap().push(status);
                    if status != 200 {
                        return Json(
                            json!({"ok": false, "error": format!("model call answered {status}")}),
                        );
                    }
                }
                Json(json!({"ok": true}))
            }
        }),
    );
    let (listener, base) = app::bind().await;
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("{base}/run")
}

/// One run of the `gateway_caller` agent on `runner`, limited to USD 0.5: the ended branch, its
/// events and the statuses the agent's model calls got.
async fn capped_run(fx: &support::AppFx, runner: &str) -> (Branch, Vec<Event>, Vec<u16>) {
    let statuses = Statuses::default();
    let url = gateway_caller(statuses.clone()).await;
    let team = json!({"id": "t", "name": "T", "agents": [
        {"id": "remote", "name": "Remote", "kind": "http", "url": url}]});
    let body = json!({"task_id": "27", "team": team, "runner": runner, "max_cost_usd": 0.5});
    let (st, v) = fx.post("/api/runs", body).await;
    assert_eq!(st, 200, "{v}");
    let id = v["branch_id"].as_str().unwrap();
    let b = live::ended(&fx.state, id).await;
    let evs = records(&fx.state.store).events(id).await.unwrap();
    let got = statuses.lock().unwrap().clone();
    (b, evs, got)
}

/// The spend limit holds an `http` agent's own model calls through the gateway, on every runner
/// that runs it (a dispatch run is the one a stepped clock needs): the call that passes the limit
/// goes through, the next is refused 402 without reaching the provider, the refusal is recorded
/// once, and the run ends `budget_exceeded`, scored as it stood.
#[test]
fn an_http_agents_gateway_calls_are_held_to_the_run_limit() {
    use support::fake_llm::{fake_llm, gpt_oss};
    run(async {
        let llm = fake_llm(vec![(200, gpt_oss("t", Some("ok")))]).await;
        let fx = support::AppFx::idle("budget", "gateway")
            .providers(rated_pod(&llm.base))
            .start()
            .await;
        for (i, runner) in ["chain", "dispatch"].into_iter().enumerate() {
            let (b, evs, statuses) = capped_run(&fx, runner).await;
            assert_eq!(
                b.status,
                BranchStatus::BudgetExceeded,
                "{runner}: {:?}",
                b.error
            );
            let why = b.error.unwrap();
            assert!(
                why.contains("passed its limit of USD 0.50"),
                "{runner}: {why}"
            );
            assert_eq!(statuses[..2], [200, 402], "{runner}");
            let upstream = llm.seen.lock().unwrap().len();
            assert_eq!(upstream, i + 1, "{runner}: a refused call never left");
            let reached = |e: &&Event| e.payload["kind"] == "limit_reached";
            assert_eq!(evs.iter().filter(reached).count(), 1, "{runner}");
            let scored = evs.iter().any(|e| e.kind == EventKind::Check);
            assert!(scored, "{runner}: scored as it stood");
        }
    });
}

/// A finished run of the `spender` agent (USD 0.25 a turn) under the limit `cap`: the branch
/// and the seq of the agent's start (where a fork reruns it).
async fn spent_run(fx: &support::AppFx, cap: Option<f64>) -> (String, i64) {
    let team = json!({"id": "t", "name": "T", "agents": [
        {"id": "remote", "name": "Remote", "kind": "http", "url": spender().await}]});
    let (st, v) = fx
        .post(
            "/api/runs",
            json!({"task_id": "27", "team": team, "max_cost_usd": cap}),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    let id = v["branch_id"].as_str().unwrap().to_string();
    live::ended(&fx.state, &id).await;
    let evs = records(&fx.state.store).events(&id).await.unwrap();
    let at = live::first_of(&evs, EventKind::AgentStart, "remote").expect("the agent started");
    (id, at)
}

/// Forks `branch` at `at` with `body` added: the new branch once it ended, and its budget as
/// `GET /api/branches/{id}` shows it.
async fn ended_fork(fx: &support::AppFx, branch: &str, at: i64, extra: Value) -> (Branch, Value) {
    let mut body = json!({"at_seq": at});
    body.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    let (st, v) = fx.fork(branch, body).await;
    assert_eq!(st, 200, "{v}");
    let id = v["branch_id"].as_str().unwrap();
    let b = live::ended(&fx.state, id).await;
    let (_, shown) = fx.get(&format!("/api/branches/{id}")).await;
    (b, shown["budget"].clone())
}

/// `b` ended over its limit of USD `limit` (as `budget` shows it), scored as it stood.
async fn assert_over(fx: &support::AppFx, b: &Branch, budget: &Value, limit: f64) {
    assert_eq!(b.status, BranchStatus::BudgetExceeded, "{:?}", b.error);
    let why = b.error.as_deref().unwrap_or_default();
    assert!(why.contains(&format!("limit of USD {limit:.2}")), "{why}");
    assert_eq!(budget["max_cost_usd"], limit);
    let evs = records(&fx.state.store).events(&b.id).await.unwrap();
    let scored = evs.iter().any(|e| e.kind == EventKind::Check);
    assert!(scored, "scored as it stood");
}

/// A fork's own limit: a bad one is refused before anything is made; a fork given USD 0.1 of a
/// run with no limit ends `budget_exceeded` on its own spend, scored; a fork of that fork, given
/// none, keeps its USD 0.1.
#[test]
fn a_fork_is_held_to_its_own_limit() {
    run(async {
        let fx = support::AppFx::idle("budget", "fork").start().await;
        let (free, at) = spent_run(&fx, None).await;
        for bad in [json!(0), json!(-1), json!("x")] {
            let body = json!({"at_seq": at, "max_cost_usd": bad});
            let (st, v) = fx.fork(&free, body).await;
            assert_eq!(st, 400, "{bad}: {v}");
        }
        let (capped, budget) = ended_fork(&fx, &free, at, json!({"max_cost_usd": 0.1})).await;
        assert_over(&fx, &capped, &budget, 0.1).await;
        let (again, budget) = ended_fork(&fx, &capped.id, at, json!({})).await;
        assert_over(&fx, &again, &budget, 0.1).await;
    });
}

/// A fork given no limit keeps its run's, shown on the fork's budget.
#[test]
fn a_fork_without_a_limit_keeps_its_runs() {
    run(async {
        let fx = support::AppFx::idle("budget", "forkkeep").start().await;
        let (limited, at) = spent_run(&fx, Some(0.3)).await;
        let (kept, budget) = ended_fork(&fx, &limited, at, json!({})).await;
        assert_ne!(
            kept.status,
            BranchStatus::BudgetExceeded,
            "{:?}",
            kept.error
        );
        assert_eq!(budget["max_cost_usd"], 0.3, "the parent's limit");
    });
}
