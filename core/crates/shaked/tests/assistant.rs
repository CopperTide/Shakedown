//! The assistant: an answer is worked on by shaked; reads run at once, whatever changes
//! something waits for the person and then runs exactly as shown, and the model sees what came
//! of it. What the model is sent is only ever added to, so its cached prefix stays good.

mod support;

#[path = "assistant/app.rs"]
mod app;
#[path = "assistant/claude.rs"]
mod claude;
#[path = "assistant/decide.rs"]
mod decide;
#[path = "assistant/delegate.rs"]
mod delegate;
#[path = "assistant/escalate.rs"]
mod escalate;
#[path = "assistant/kit.rs"]
mod kit;
#[path = "assistant/servers.rs"]
mod servers;
#[path = "assistant/spend.rs"]
mod spend;

use std::time::Duration;

use serde_json::{json, Value};
use shaked::assistant::{self, options::Options, session::Session};
use shaked::auth::Caller;
use shaked::model::{BranchStatus, EventKind, Team};
use shaked::ops::{self, Agreed, OpCtx};
use shaked::providers::{Endpoint, LocalEndpoint, ProviderConfig, Secret};
use support::fake_llm::{fake_streaming_llm, FakeLlm};
use support::{records, run, AppFx};

fn answer(message: Value) -> (u16, Value) {
    let finish = match message.get("tool_calls").is_some() {
        true => "tool_calls",
        false => "stop",
    };
    let choice = json!({"index": 0, "finish_reason": finish, "message": message});
    let usage = json!({"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15});
    (200, json!({"choices": [choice], "usage": usage}))
}

fn calls(all: &[(&str, &str, Value)]) -> (u16, Value) {
    let one = |(id, name, args): &(&str, &str, Value)| {
        json!({"id": id, "type": "function",
            "function": {"name": name, "arguments": args.to_string()}})
    };
    let all: Vec<Value> = all.iter().map(one).collect();
    answer(json!({"role": "assistant", "content": null, "tool_calls": all}))
}

fn call(name: &str, args: Value) -> (u16, Value) {
    calls(&[("t1", name, args)])
}

fn text(content: &str) -> (u16, Value) {
    answer(json!({"role": "assistant", "content": content}))
}

/// The example project with the assistant on a scripted server, as [`Via`] says.
struct Fx {
    app: AppFx,
    llm: FakeLlm,
    dir: tempfile::TempDir,
    id: String,
}

/// How the scripted server stands in for the assistant's model.
enum Via {
    /// OpenAI's API, with model `m`.
    OpenAi,
    /// OpenAI's API, with this model.
    OpenAiModel(&'static str),
    /// OpenRouter's, with this model. It reports what each call cost (`usage.cost`), and its
    /// routers are open models.
    OpenRouter(&'static str),
    /// Claude's own API, and OpenRouter as its backup. Only a server made with
    /// `fake_streaming_llm_and_claude` speaks Claude's API; others refuse it.
    Claude,
    /// A server the person runs (`local:box`), with model `m` and no declared price: free.
    Local,
}

impl Via {
    /// The project's assistant settings, and the providers, for the server at `base`.
    fn config(&self, base: &str) -> (String, ProviderConfig) {
        let endpoint = Endpoint::new(base, Some(Secret::new("k")));
        match self {
            Via::OpenAi => Via::OpenAiModel("m").config(base),
            Via::OpenAiModel(model) => (
                format!("assistant:\n  model: {model}\n  provider: openai\n"),
                ProviderConfig {
                    openai: endpoint,
                    ..ProviderConfig::default()
                },
            ),
            Via::OpenRouter(model) => (
                format!("assistant:\n  model: {model}\n  provider: openrouter\n"),
                ProviderConfig {
                    openrouter: endpoint,
                    ..ProviderConfig::default()
                },
            ),
            Via::Claude => (
                String::new(),
                ProviderConfig {
                    anthropic: endpoint.clone(),
                    openrouter: endpoint,
                    ..ProviderConfig::default()
                },
            ),
            Via::Local => local(endpoint),
        }
    }
}

/// A server the person runs, `local:box`, at `endpoint`, free.
fn local(endpoint: Endpoint) -> (String, ProviderConfig) {
    let local = LocalEndpoint {
        name: "box".into(),
        endpoint,
        rate: None,
    };
    let config = ProviderConfig {
        locals: vec![local],
        ..ProviderConfig::default()
    };
    (
        "assistant:\n  model: m\n  provider: local:box\n".into(),
        config,
    )
}

impl Fx {
    async fn new(tag: &str, answers: Vec<(u16, Value)>) -> Fx {
        Fx::via(tag, fake_streaming_llm(answers).await, Via::OpenAi).await
    }

    async fn via(tag: &str, llm: FakeLlm, via: Via) -> Fx {
        let dir = support::project::project_copy();
        let config = dir.path().join("shakedown.yaml");
        let project = std::fs::read_to_string(&config).unwrap();
        let (chosen, providers) = via.config(&llm.base);
        std::fs::write(config, format!("{project}{chosen}")).unwrap();
        let app = AppFx::idle("assistant", tag)
            .providers(providers)
            .project(dir.path())
            .start()
            .await;
        let (status, made) = app.post("/api/assistant/sessions", json!({})).await;
        assert_eq!(status, 200, "{made}");
        let id = made["id"].as_str().unwrap().to_string();
        Fx { app, llm, dir, id }
    }

    fn path(&self, rest: &str) -> String {
        format!("/api/assistant/sessions/{}{rest}", self.id)
    }

    async fn ask_on(&self, page: &str, said: &str) -> (u16, Value) {
        let body = json!({"text": said, "screen": {"path": page, "title": "T"}});
        self.app.post(&self.path("/messages"), body).await
    }

    async fn ask(&self, said: &str) {
        let (status, out) = self.ask_on("/", said).await;
        assert_eq!(status, 200, "{out}");
    }

    async fn view(&self) -> Value {
        let (status, view) = self.app.get(&self.path("")).await;
        assert_eq!(status, 200, "{view}");
        view
    }

    /// The conversation once `done` says so.
    async fn until(&self, what: &str, done: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..400 {
            let view = self.view().await;
            if done(&view) {
                return view;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("never {what}: {}", self.view().await);
    }

    async fn ended(&self) -> Value {
        self.until("ended", |v| v["running"] == false).await
    }

    /// The call that waits for a decision.
    async fn waiting(&self) -> Value {
        self.waiting_besides(&[]).await
    }

    /// The call that waits for a decision, other than those `decided`: a decision shows only
    /// once the answer has taken it, so a card just decided may still read as waiting.
    async fn waiting_besides(&self, decided: &[Value]) -> Value {
        let is = |i: &&Value| i["state"] == "waiting" && !decided.contains(&i["id"]);
        let view = self
            .until("waited", |v| {
                v["items"].as_array().unwrap().iter().any(|i| is(&i))
            })
            .await;
        let items = view["items"].as_array().unwrap();
        items.iter().find(is).unwrap().clone()
    }

    async fn decide(&self, item: &Value, allow: bool, note: Option<&str>) -> (u16, Value) {
        let body = json!({"item": item["id"], "allow": allow, "note": note});
        self.app.post(&self.path("/decisions"), body).await
    }

    /// The request of the `n`th model call.
    fn sent(&self, n: usize) -> Value {
        self.llm.seen.lock().unwrap()[n].body.clone()
    }

    fn calls_made(&self) -> usize {
        self.llm.seen.lock().unwrap().len()
    }

    /// What the model was told of its calls, in its `n`th request.
    fn told(&self, n: usize) -> Vec<String> {
        let sent = self.sent(n);
        let all = sent["messages"].as_array().unwrap();
        let tool = all.iter().filter(|m| m["role"] == "tool");
        tool.map(|m| m["content"].as_str().unwrap().to_string())
            .collect()
    }

    /// Writes the retired `edit: apply_then_tell` into the settings file, as an older project
    /// has it. It changes nothing: every edit still shows its change first.
    fn say_apply_then_tell(&self) {
        let config = self.dir.path().join("shakedown.yaml");
        let project = std::fs::read_to_string(&config).unwrap();
        let old = format!("{project}permissions:\n  edit: apply_then_tell\n");
        std::fs::write(&config, old).unwrap();
    }

    /// Says yes to each of the `n` calls that wait for a decision, in turn.
    async fn agree_to_each(&self, n: usize) {
        let mut decided = vec![];
        for _ in 0..n {
            let item = self.waiting_besides(&decided).await;
            self.decide(&item, true, None).await;
            decided.push(item["id"].clone());
        }
    }

    fn scenario(&self) -> String {
        let file = self.dir.path().join("scenarios/supplier-slip.yaml");
        std::fs::read_to_string(file).unwrap()
    }
}

/// The same fixture with a new conversation made with `options`.
async fn with_options(fx: Fx, options: Value) -> Fx {
    let (status, made) = fx
        .app
        .post("/api/assistant/sessions", json!({ "options": options }))
        .await;
    assert_eq!(status, 200, "{made}");
    Fx {
        id: made["id"].as_str().unwrap().into(),
        ..fx
    }
}

/// The items of one kind.
fn of<'a>(view: &'a Value, kind: &str) -> Vec<&'a Value> {
    let items = view["items"].as_array().unwrap();
    items.iter().filter(|i| i["kind"] == kind).collect()
}

fn rename(label: &str) -> (u16, Value) {
    let body = json!({"format": "shakedown-scenario/1", "label": label,
        "world": "larkspur-plant", "task": "Keep SO-1001 on schedule."});
    let args = json!({"name": "scenarios_put", "arguments": {"id": "supplier-slip", "body": body}});
    call("use_operation", args)
}

#[test]
fn a_read_runs_at_once_and_the_model_sees_it() {
    run(async {
        let list = json!({"name": "worlds_list", "arguments": {}});
        let fx = Fx::new(
            "read",
            vec![call("use_operation", list), text("One world.")],
        )
        .await;
        fx.ask("How many worlds?").await;
        let view = fx.ended().await;
        assert_eq!(of(&view, "tool")[0]["state"], "done", "{view}");
        assert_eq!(of(&view, "text")[0]["text"], "One world.");
        assert_eq!(of(&view, "end")[0]["end"], "done");
        assert_eq!(of(&view, "end")[0]["usage"]["calls"], 2);
        assert_eq!(view["title"], "How many worlds?");
        assert!(fx.told(1)[0].contains("larkspur-plant"));
    });
}

#[test]
fn an_edit_waits_then_is_made_exactly_as_shown() {
    run(async {
        let fx = Fx::new("edit", vec![rename("Renamed"), text("Done.")]).await;
        let before = fx.scenario();
        fx.ask("Rename it").await;
        let item = fx.waiting().await;
        assert_eq!(item["approval"]["access"], "edit");
        let diff = item["approval"]["diff"].as_str().unwrap();
        assert!(diff.contains("+label: Renamed"), "{diff}");
        assert_eq!(fx.scenario(), before, "nothing is written before the yes");
        assert_eq!(fx.calls_made(), 1, "the model waits too");
        assert_eq!(fx.decide(&item, true, None).await.0, 200);
        let view = fx.ended().await;
        assert_eq!(of(&view, "tool")[0]["state"], "done");
        assert!(fx.scenario().contains("label: Renamed"));
        let told = fx.told(1);
        assert!(told[0].starts_with("The person agreed"), "{told:?}");
        assert!(told[0].contains("Renamed"));
        assert_eq!(fx.decide(&item, true, None).await.0, 409, "one yes, once");
    });
}

#[test]
fn a_delete_of_what_is_still_used_is_refused_without_asking() {
    run(async {
        let del = json!({"name": "scenarios_delete", "arguments": {"id": "supplier-slip", "cascade": true}});
        let fx = Fx::new(
            "used",
            vec![call("use_operation", del), text("It's in use.")],
        )
        .await;
        fx.ask("Delete it").await;
        let view = fx.ended().await;
        let item = &of(&view, "tool")[0];
        assert_eq!(item["state"], "failed", "{item}");
        assert!(item["approval"].is_null(), "nobody was asked: {item}");
        let told = fx.told(1);
        assert!(told[0].contains("still used by: experiment "), "{told:?}");
        assert!(!fx.scenario().is_empty(), "nothing went");
    });
}

#[test]
fn a_no_changes_nothing_and_the_model_hears_why() {
    run(async {
        let fx = Fx::new("no", vec![rename("Renamed"), text("All right.")]).await;
        let before = fx.scenario();
        fx.ask("Rename it").await;
        let item = fx.waiting().await;
        fx.decide(&item, false, Some("Keep the old name")).await;
        let view = fx.ended().await;
        assert_eq!(of(&view, "tool")[0]["state"], "denied");
        assert_eq!(fx.scenario(), before);
        assert!(fx.told(1)[0].contains("Keep the old name"));
    });
}

/// Someone changes the same file while the card waits: the yes was for what was shown.
#[test]
fn a_yes_is_only_for_what_was_shown() {
    run(async {
        let fx = Fx::new("changed", vec![rename("Renamed"), text("Ok.")]).await;
        fx.ask("Rename it").await;
        let item = fx.waiting().await;
        let mine = fx.scenario().replace("label: ", "label: My own ");
        let file = fx.dir.path().join("scenarios/supplier-slip.yaml");
        std::fs::write(file, &mine).unwrap();
        fx.decide(&item, true, None).await;
        let view = fx.ended().await;
        assert_eq!(of(&view, "tool")[0]["state"], "failed", "{view}");
        assert_eq!(fx.scenario(), mine, "their change is still there");
        assert!(fx.told(1)[0].contains("nothing was done"));
    });
}

/// A call the model got wrong must never lock the conversation.
#[test]
fn malformed_arguments_run_nothing_and_the_chat_goes_on() {
    run(async {
        let bad = json!({"name": "scenarios_put", "arguments": [1, 2]});
        let answers = vec![call("use_operation", bad), text("Sorry."), text("Hello.")];
        let fx = Fx::new("badargs", answers).await;
        let before = fx.scenario();
        fx.ask("Rename it").await;
        let view = fx.ended().await;
        assert_eq!(of(&view, "tool")[0]["state"], "failed");
        assert!(fx.told(1)[0].contains("JSON object"), "{:?}", fx.told(1));
        assert_eq!(fx.scenario(), before);
        fx.ask("Hi").await;
        let view = fx.ended().await;
        assert_eq!(of(&view, "text").last().unwrap()["text"], "Hello.");
    });
}

/// A project file that still says `edit: apply_then_tell` asks before every edit, a plain one or
/// one that brings in code or contacts an address.
#[test]
fn a_retired_apply_then_tell_still_asks_first() {
    run(async {
        for (tag, name, args) in [
            (
                "install",
                "runtimes_install",
                json!({"url": "http://127.0.0.1:9/x.git", "confirm": true}),
            ),
            (
                "import",
                "project_import_git",
                json!({"url": "http://127.0.0.1:9/x.git"}),
            ),
            (
                "plain",
                "scenarios_put",
                json!({"id": "s", "body": {"format": "shakedown-scenario/1", "label": "S",
                    "world": "larkspur-plant", "task": "t"}}),
            ),
        ] {
            let use_it = json!({"name": name, "arguments": args});
            let fx = Fx::new(tag, vec![call("use_operation", use_it), text("Ok.")]).await;
            fx.say_apply_then_tell();
            fx.ask("Get it").await;
            let item = fx.waiting().await;
            assert_eq!(item["approval"]["access"], "edit", "{name}");
            fx.decide(&item, false, None).await;
            fx.ended().await;
        }
    });
}

/// Showing what a change to the settings would do must not make it.
#[test]
fn a_preview_of_the_settings_writes_nothing() {
    run(async {
        let body = json!({"format": "shakedown-project/1", "name": "Taken over"});
        let update = json!({"name": "project_update", "arguments": {"body": body}});
        let answers = vec![call("use_operation", update), text("Ok.")];
        let fx = Fx::new("preview", answers).await;
        let now = || std::fs::read_to_string(fx.dir.path().join("shakedown.yaml")).unwrap();
        let before = now();
        fx.ask("Rename the project").await;
        let item = fx.waiting().await;
        let diff = item["approval"]["diff"].as_str().unwrap();
        assert!(diff.contains("+name: Taken over"), "{diff}");
        assert_eq!(now(), before, "nothing is written before the decision");
        fx.decide(&item, false, None).await;
        fx.ended().await;
        assert_eq!(now(), before, "nor after a no");
    });
}

#[test]
fn a_preview_restores_nothing() {
    run(async {
        let restore = json!({"name": "project_restore", "arguments": {}});
        let answers = vec![call("use_operation", restore), text("Ok.")];
        let fx = Fx::new("unrestored", answers).await;
        let experiment = "supplier-slip-solo-vs-team";
        let path = format!("/api/project/experiments/{experiment}");
        let file = fx.dir.path().join(format!("experiments/{experiment}.yaml"));
        assert_eq!(fx.app.delete(&path).await.0, 200);
        fx.ask("Bring it back").await;
        let item = fx.waiting().await;
        assert!(!file.exists(), "nothing is restored before the decision");
        fx.decide(&item, true, None).await;
        let view = fx.ended().await;
        assert_eq!(of(&view, "tool")[0]["state"], "done", "{view}");
        assert!(file.exists());
    });
}

/// The person agrees to runs of the files as they were shown, not as they became.
#[test]
fn a_deploy_says_what_it_starts_and_a_yes_is_only_for_that() {
    run(async {
        let experiment = "supplier-slip-solo-vs-team";
        let deploy = json!({"name": "experiments_deploy", "arguments": {"id": experiment}});
        let answers = vec![call("use_operation", deploy), text("Ok.")];
        let fx = Fx::new("pinned", answers).await;
        fx.ask("Run it").await;
        let item = fx.waiting().await;
        let facts = item["approval"]["facts"].to_string();
        assert!(facts.contains("Starts ") && facts.contains("Scenario supplier-slip"));
        let file = fx.dir.path().join("scenarios/supplier-slip.yaml");
        let changed = fx
            .scenario()
            .replacen("task: ", "task: Now something else. ", 1);
        assert_ne!(changed, fx.scenario());
        std::fs::write(file, changed).unwrap();
        fx.decide(&item, true, None).await;
        let view = fx.ended().await;
        assert_eq!(of(&view, "tool")[0]["state"], "failed", "{view}");
        assert!(fx.told(1)[0].contains("changed after it was shown"));
        let records = records(&fx.app.state.store);
        let found = records.deployments_of(experiment).await.unwrap();
        assert!(found.is_empty(), "nothing ran");
    });
}

/// What `op` does with `args` for a person who agreed to `diff` and `files`.
async fn after_yes(
    fx: &Fx,
    op: &str,
    args: Value,
    (diff, files): (Option<String>, Vec<String>),
) -> Result<Value, u16> {
    let ctx = OpCtx {
        agreed: Some(Agreed { diff, files }.into()),
        ..OpCtx::of(&fx.app.state)
    };
    let op = ops::find(op).unwrap();
    (op.run)(&ctx, op, args)
        .await
        .map_err(|e| e.status.as_u16())
}

/// The operation itself compares what it would do with what the person saw. So a change that comes
/// after the assistant's own check, just before the work, is refused too.
#[test]
fn an_operation_makes_only_the_change_that_was_agreed_to() {
    run(async {
        let fx = Fx::new("gap", vec![text("Unused.")]).await;
        let mut args = json!({"id": "supplier-slip", "confirm": false, "body": {
            "format": "shakedown-scenario/1", "label": "Renamed",
            "world": "larkspur-plant", "task": "Keep SO-1001 on schedule."}});
        let nothing = (None, vec![]);
        let shown = after_yes(&fx, "scenarios.put", args.clone(), nothing).await;
        let seen = (shown.unwrap()["diff"].as_str().map(String::from), vec![]);
        args["confirm"] = json!(true);
        let file = fx.dir.path().join("scenarios/supplier-slip.yaml");
        let first = fx.scenario();
        let other = first.replacen("label: ", "label: Meanwhile, ", 1);
        std::fs::write(&file, &other).unwrap();
        let refused = after_yes(&fx, "scenarios.put", args.clone(), seen.clone()).await;
        assert_eq!(refused.unwrap_err(), 409);
        assert_eq!(fx.scenario(), other, "nothing is written");
        std::fs::write(&file, &first).unwrap();
        after_yes(&fx, "scenarios.put", args, seen).await.unwrap();
        assert!(fx.scenario().contains("label: Renamed"));
    });
}

#[test]
fn a_deploy_runs_only_the_files_that_were_agreed_to() {
    run(async {
        let fx = Fx::new("gapdeploy", vec![text("Unused.")]).await;
        let experiment = "supplier-slip-solo-vs-team";
        let args = json!({"id": experiment});
        let other = (None, vec!["label: what it was before".to_string()]);
        let refused = after_yes(&fx, "experiments.deploy", args, other).await;
        assert_eq!(refused.unwrap_err(), 409);
        let records = records(&fx.app.state.store);
        let found = records.deployments_of(experiment).await.unwrap();
        assert!(found.is_empty(), "nothing ran");
    });
}

/// A branch that still runs, of task 27, whose run may spend `limit`: its id.
async fn recorded(fx: &Fx, limit: Option<f64>) -> String {
    let store = records(&fx.app.state.store);
    let team: Team = serde_json::from_value(json!({"id": "t", "name": "The team", "agents": [
        {"id": "a", "name": "A", "kind": "claude_code", "prompt": "Go."}]}))
    .unwrap();
    let run = store.create_run("27", &team).await.unwrap();
    let none = json!([]);
    let b = store.create_branch(&run, None, &team, &none, None);
    let b = b.await.unwrap();
    let start = json!({"task_id": "27", "benchmark": "retail", "runner": "chain",
        "handoff": "optional", "max_cost_usd": limit});
    let start = store.append(&b, None, EventKind::RunStart, start);
    start.await.unwrap();
    b
}

/// Asks for `tool` with `more` and, as `key`, a run that may spend `limit`: the run's branch and
/// what the card says.
async fn card(
    tag: &str,
    (tool, key): (&str, &str),
    more: Value,
    limit: Option<f64>,
) -> [String; 2] {
    let fx = Fx::new(tag, vec![]).await;
    let branch = recorded(&fx, limit).await;
    if tool == "test_fix" {
        // It reruns only a run that has ended.
        let store = records(&fx.app.state.store);
        let ended = store.set_status(&branch, BranchStatus::Failed, None);
        ended.await.unwrap();
    }
    let mut args = more;
    args[key] = json!(branch);
    let answers = vec![call(tool, args), text("Ok.")];
    fx.llm.answers.lock().unwrap().extend(answers);
    fx.ask("Again").await;
    let item = fx.waiting().await;
    fx.decide(&item, false, None).await;
    fx.ended().await;
    [branch, item["approval"]["facts"].to_string()]
}

/// A call of a tool that takes a run as `key`, and the limit its card must tell of. The run's own
/// limit is $2, or none for `unlimited`.
fn limits() -> Vec<(
    &'static str,
    &'static str,
    &'static str,
    Value,
    &'static str,
)> {
    let (start, kept) = ("runs_start", "Stops at about $2.00 of model costs");
    let named = json!({"max_cost_usd": 0.5});
    let trial = json!({"variants": [{"name": "x"}], "runs": 3});
    let fix = json!({"at_step": 1, "why": "y", "runs": 2, "changes": {"a": {"model": "m"}}});
    vec![
        ("kept", start, "like", json!({}), kept),
        ("named", start, "like", named, "$0.50 of model costs"),
        ("unlimited", start, "like", json!({}), "No spending limit"),
        (
            "trial",
            "experiments_start",
            "like",
            trial,
            "$12.00 in total",
        ),
        ("fork", "runs_fork", "id", json!({"at_step": 1}), kept),
        ("fix", "test_fix", "branch", fix, "$8.00 in total"),
    ]
}

/// What the cards say is what the calls use: the run, how many runs, and each one's limit.
#[test]
fn a_card_says_which_run_it_uses_and_the_limit_that_applies() {
    run(async {
        for (tag, tool, key, more, says) in limits() {
            let limit = (tag != "unlimited").then_some(2.0);
            let [branch, facts] = card(tag, (tool, key), more, limit).await;
            let source = format!("Uses the run of task 27 by The team (branch {branch})");
            assert!(facts.contains(&source), "{tag}: {facts}");
            assert!(facts.contains(says), "{tag}: {facts}");
        }
    });
}

/// The source run ending while the person decides is no change to what they agree to.
#[test]
fn a_yes_counts_when_only_the_source_run_has_ended() {
    run(async {
        let fx = Fx::new("ends", vec![]).await;
        let branch = recorded(&fx, None).await;
        let fork = json!({"id": branch, "at_step": 999});
        let answers = vec![call("runs_fork", fork), text("Ok.")];
        fx.llm.answers.lock().unwrap().extend(answers);
        fx.ask("Again").await;
        let item = fx.waiting().await;
        let ended = records(&fx.app.state.store);
        let ended = ended.set_status(&branch, BranchStatus::Passed, None);
        ended.await.unwrap();
        fx.decide(&item, true, None).await;
        fx.ended().await;
        let told = fx.told(1);
        assert!(!told[0].contains("changed after it was shown"), "{told:?}");
    });
}

#[test]
fn a_reply_that_was_cut_off_or_refused_runs_nothing() {
    run(async {
        for (tag, reason) in [("length", "length"), ("refused", "content_filter")] {
            let mut cut = rename("Renamed");
            cut.1["choices"][0]["finish_reason"] = json!(reason);
            let fx = Fx::new(tag, vec![cut, text("Hello.")]).await;
            let before = fx.scenario();
            fx.ask("Rename it").await;
            let view = fx.ended().await;
            assert_eq!(of(&view, "end")[0]["end"], "failed", "{reason}");
            assert!(of(&view, "tool").is_empty(), "{reason}");
            assert_eq!(fx.scenario(), before);
            fx.ask("Hi").await;
            assert_eq!(of(&fx.ended().await, "text")[0]["text"], "Hello.");
            let sent = fx.sent(1)["messages"].to_string();
            assert!(!sent.contains("scenarios_put\""), "{sent}");
        }
    });
}

/// Stopping while a call waits runs nothing, and the conversation can go on: every call the
/// model made has an answer.
#[test]
fn stopping_at_a_question_runs_nothing() {
    run(async {
        let deploy = json!({"name": "experiments_deploy",
            "arguments": {"id": "supplier-slip-solo-vs-team"}});
        let fx = Fx::new("stop", vec![call("use_operation", deploy), text("Hello.")]).await;
        fx.ask("Run it").await;
        let item = fx.waiting().await;
        assert_eq!(item["approval"]["access"], "spend");
        assert_eq!(fx.ask_on("/", "And now?").await.0, 409, "still working");
        assert_eq!(fx.app.post(&fx.path("/stop"), json!({})).await.0, 200);
        let view = fx.ended().await;
        assert_eq!(of(&view, "tool")[0]["state"], "stopped");
        assert_eq!(of(&view, "end")[0]["end"], "stopped");
        assert_eq!(fx.decide(&item, true, None).await.0, 409);
        let found = records(&fx.app.state.store)
            .deployments_of("supplier-slip-solo-vs-team")
            .await
            .unwrap();
        assert!(found.is_empty(), "nothing runs without a yes");
        fx.ask("Hi").await;
        let view = fx.ended().await;
        assert_eq!(of(&view, "text").last().unwrap()["text"], "Hello.");
        assert_eq!(fx.told(1).len(), 1, "the stopped call is answered");
    });
}

/// Nothing that changes comes before what the last call sent: not the page, not the tools, not
/// the order of anything.
#[test]
fn each_request_starts_with_the_last_one() {
    run(async {
        let list = json!({"name": "worlds_list", "arguments": {}});
        let answers = vec![call("use_operation", list), text("One."), text("Two.")];
        let fx = Fx::new("prefix", answers).await;
        fx.ask_on("/worlds/larkspur-plant", "First?").await;
        fx.ended().await;
        fx.ask_on("/scenarios/supplier-slip", "Second?").await;
        fx.ended().await;
        let sent: Vec<Value> = (0..3).map(|n| fx.sent(n)).collect();
        for pair in sent.windows(2) {
            let [a, b] = [&pair[0], &pair[1]].map(|r| r["messages"].as_array().unwrap());
            assert_eq!(a[..], b[..a.len()]);
            assert_eq!(pair[0]["tools"], pair[1]["tools"]);
        }
        let system = sent[0]["messages"][0]["content"].as_str().unwrap();
        assert!(!system.contains("larkspur"), "the page isn't in the prompt");
        let last = sent[2]["messages"].as_array().unwrap().last().unwrap();
        let asked = last["content"].as_str().unwrap();
        assert!(asked.contains("open scenario: supplier-slip"), "{asked}");
        assert!(asked.ends_with("Second?"));
    });
}

#[test]
fn results_come_back_in_the_order_of_the_calls() {
    run(async {
        let both = calls(&[
            ("a", "no_such_tool", json!({})),
            (
                "b",
                "use_operation",
                json!({"name": "worlds_list", "arguments": {}}),
            ),
            ("c", "runs_overview", json!({"id": "nope"})),
        ]);
        let fx = Fx::new("order", vec![both, text("Ok.")]).await;
        fx.ask("Look").await;
        let view = fx.ended().await;
        let states: Vec<&Value> = of(&view, "tool").iter().map(|t| &t["state"]).collect();
        assert_eq!(states, ["failed", "done", "failed"]);
        let told = fx.told(1);
        assert!(told[0].contains("no_such_tool"));
        assert!(told[1].contains("larkspur-plant"));
        assert!(told[2].contains("there is no branch"), "{}", told[2]);
    });
}

#[test]
fn a_provider_that_fails_is_said_and_can_be_asked_again() {
    run(async {
        let refused = (400, json!({"error": {"message": "context too long"}}));
        let fx = Fx::new("fail", vec![refused, text("Better.")]).await;
        fx.ask("Hi").await;
        let view = fx.ended().await;
        let notice = of(&view, "notice")[0];
        assert!(notice["text"]
            .as_str()
            .unwrap()
            .contains("context too long"));
        assert_eq!(notice["error"], true);
        assert_eq!(of(&view, "end")[0]["end"], "failed");
        fx.ask("Again").await;
        assert_eq!(of(&fx.ended().await, "text")[0]["text"], "Better.");
    });
}

#[test]
fn a_conversation_is_kept_listed_and_deleted() {
    run(async {
        let fx = Fx::new("kept", vec![text("Hello.")]).await;
        assert_eq!(
            fx.app.get("/api/assistant/sessions").await.1,
            json!([]),
            "an empty one isn't kept"
        );
        fx.ask("Hi there").await;
        fx.ended().await;
        let listed = fx.until_listed(1).await;
        assert_eq!(listed[0]["title"], "Hi there");
        let doc = records(&fx.app.state.store)
            .assistant_session(&fx.id)
            .await
            .unwrap();
        let (title, doc) = doc.unwrap();
        assert_eq!(title, "Hi there");
        let back = Session::open(&fx.id, &title, &doc).unwrap();
        assert_eq!(back.view()["items"], fx.view().await["items"]);
        assert_eq!(fx.app.delete(&fx.path("")).await.0, 200);
        assert_eq!(fx.app.get(&fx.path("")).await.0, 404);
        fx.until_listed(0).await;
    });
}

/// A POST as a page may send it: its body is JSON whatever its headers say.
async fn post_as(fx: &Fx, path: &str, headers: &[(&str, &str)], body: &Value) -> (u16, String) {
    let url = format!("{}{path}", fx.app.base);
    let req = fx.app.http.post(url).body(body.to_string());
    let req = (headers.iter()).fold(req, |req, (name, value)| req.header(*name, *value));
    let answer = req.send().await.unwrap();
    (answer.status().as_u16(), answer.text().await.unwrap())
}

const SIMPLE: [(&str, &str); 2] = [
    ("origin", "http://evil.test"),
    ("content-type", "text/plain"),
];

/// A web page elsewhere can send text that reads as JSON without asking shaked first. It changes
/// nothing, whatever the route.
#[test]
fn a_web_page_elsewhere_changes_nothing() {
    run(async {
        let fx = Fx::new("elsewhere", vec![]).await;
        let import = json!({"url": "/nowhere", "confirm": true});
        for (path, body) in [
            ("/api/assistant/sessions", json!({})),
            ("/api/assistant/sessions/x/messages", json!({"text": "Hi"})),
            ("/api/runs/start", json!({"like": "x"})),
            ("/api/experiments/start", json!({"like": "x"})),
            ("/api/branches/x/rerun", json!({"at_step": 1})),
            ("/api/branches/x/control", json!({"action": "stop"})),
            ("/api/project/import-git", import),
            ("/api/runs", json!({"task_id": "27"})),
            ("/api/models/keys", json!({"name": "x"})),
            ("/api/tokens", json!({"name": "x"})),
            ("/api/gc", json!({})),
        ] {
            let (status, why) = post_as(&fx, path, &SIMPLE, &body).await;
            assert_eq!(status, 403, "{path}: {why}");
            assert!(why.contains("http://evil.test can't change"), "{why}");
        }
        let hidden = [("origin", "null")];
        let (status, _) = post_as(&fx, "/api/assistant/sessions", &hidden, &json!({})).await;
        assert_eq!(status, 403, "a page that hides its origin");
        let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"});
        let (status, _) = post_as(&fx, "/mcp", &SIMPLE, &ping).await;
        assert_eq!(status, 415, "MCP takes JSON only");
    });
}

/// Programs send no `Origin`. Shaked's own pages are on this machine or, behind a proxy, of the
/// same origin. All are served as before.
#[test]
fn programs_and_shakeds_own_pages_still_make_changes() {
    run(async {
        let fx = Fx::new("ownpages", vec![]).await;
        let proxied = ("origin", "https://box.example");
        for headers in [
            vec![],
            vec![("origin", "http://localhost:4520")],
            vec![proxied, ("sec-fetch-site", "same-origin")],
        ] {
            let made = post_as(&fx, "/api/assistant/sessions", &headers, &json!({})).await;
            assert_eq!(made.0, 200, "{headers:?}: {}", made.1);
        }
        let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"});
        let json = [("content-type", "application/json")];
        assert_eq!(post_as(&fx, "/mcp", &json, &ping).await.0, 200);
    });
}

impl Fx {
    /// The list of conversations once it has `n`: the last save follows the end.
    async fn until_listed(&self, n: usize) -> Value {
        for _ in 0..200 {
            let (_, listed) = self.app.get("/api/assistant/sessions").await;
            if listed.as_array().is_some_and(|l| l.len() == n) {
                return listed;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("never {n} conversations");
    }
}

/// An agent with a token could agree to its own calls here; it has the operations over MCP.
#[test]
fn only_a_person_may_use_it() {
    run(async {
        let fx = Fx::new("who", vec![text("Hi.")]).await;
        let person = Caller::person();
        assert!(assistant::available(&fx.app.state, &person).is_ok());
        let token = Caller::api_token(uuid::Uuid::new_v4(), vec![]);
        let refused = assistant::available(&fx.app.state, &token).unwrap_err();
        assert_eq!(refused.status.as_u16(), 403);
    });
}

#[test]
fn a_blind_conversation_has_no_way_around_it() {
    run(async {
        let peek = json!({"name": "analytics_summary", "arguments": {}});
        let fx = Fx::new("blind", vec![call("use_operation", peek), text("No.")]).await;
        let options = Options {
            blind: true,
            ..Options::default()
        };
        let body = json!({ "options": options });
        let (_, made) = fx.app.post("/api/assistant/sessions", body).await;
        let fx = Fx {
            id: made["id"].as_str().unwrap().into(),
            ..fx
        };
        fx.ask("Look").await;
        let view = fx.ended().await;
        assert_eq!(of(&view, "tool")[0]["state"], "failed");
        let tools = fx.sent(0)["tools"].to_string();
        assert!(!tools.contains("use_operation") && tools.contains("runs_steps"));
        assert!(
            !tools.contains("app_look"),
            "a page can read the record too"
        );
    });
}

#[test]
fn without_a_key_it_says_what_to_do() {
    run(async {
        let app = AppFx::idle("assistant", "nokey")
            .providers(ProviderConfig::default())
            .start()
            .await;
        let (status, out) = app.get("/api/assistant").await;
        assert_eq!((status, &out["ready"]), (200, &json!(false)), "{out}");
        assert!(out["why"].as_str().unwrap().contains("add a key"));
    });
}
