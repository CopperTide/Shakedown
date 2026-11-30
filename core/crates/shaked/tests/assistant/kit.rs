//! The kit, the brief and the core tools, over the real routes: a skill is loaded by `/name`, by
//! the router or by the tool; the brief goes with a question only when the model doesn't have it;
//! saves of skills and the memory always ask and write only what was shown.

use serde_json::{json, Value};
use shaked::assistant::{self, hands::Look};
use shaked::auth::Caller;

use super::{call, calls, card, of, text, Fx};
use crate::support::{app::send, run};

const SKILL: &str = "---\nname: check-refunds\ndescription: Use when a refund run failed.\n---\n\
# Check refunds\n1. Read the refund calls.\n";

/// The text of the last turn of the `n`th request: the question as the model got it.
fn asked(fx: &Fx, n: usize) -> String {
    let sent = fx.sent(n);
    let last = sent["messages"].as_array().unwrap().last().unwrap().clone();
    last["content"].as_str().unwrap_or_default().to_string()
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

async fn remember(fx: &Fx, text: &str, version: i64) -> (u16, Value) {
    let url = format!("{}/api/assistant/memory", fx.app.base);
    let body = json!({"text": text, "version": version});
    send(fx.app.http.put(url).json(&body)).await
}

fn skill_file(fx: &Fx) -> std::path::PathBuf {
    fx.dir
        .path()
        .join("assistant/skills/check-refunds/SKILL.md")
}

#[test]
fn a_brief_is_sent_once_and_again_when_it_changed() {
    run(async {
        let fx = Fx::new("brief", vec![text("One."), text("Two."), text("Three.")]).await;
        fx.ask("First?").await;
        fx.ended().await;
        fx.ask("Second?").await;
        fx.ended().await;
        assert_eq!(remember(&fx, "Answer in German.", 0).await.0, 200);
        fx.ask("Third?").await;
        fx.ended().await;
        let first = asked(&fx, 0);
        assert!(first.starts_with("<project_brief>"), "{first}");
        assert!(
            first.contains("larkspur-plant") && first.contains("newest runs"),
            "{first}"
        );
        assert!(
            !asked(&fx, 1).contains("<project_brief>"),
            "unchanged, so not again"
        );
        let third = asked(&fx, 2);
        assert!(third.contains("<project_brief>"), "{third}");
        assert!(
            third.contains("<memory>\nAnswer in German.\n</memory>"),
            "{third}"
        );
    });
}

#[test]
fn the_memory_is_versioned_and_kept_for_the_folder() {
    run(async {
        let fx = Fx::new("memory", vec![]).await;
        let (_, empty) = fx.app.get("/api/assistant/memory").await;
        assert_eq!(
            (empty["text"].as_str(), empty["version"].as_i64()),
            (Some(""), Some(0))
        );
        assert!(empty["folder"].is_string(), "{empty}");
        assert_eq!(remember(&fx, "Be brief.", 0).await.1["version"], 1);
        let (status, stale) = remember(&fx, "Be long.", 0).await;
        assert_eq!(status, 409, "based on an old version: {stale}");
        assert_eq!(remember(&fx, &"x".repeat(5_000), 1).await.0, 400);
        let (_, kept) = fx.app.get("/api/assistant/memory").await;
        assert_eq!(kept["text"], "Be brief.");
    });
}

/// After a summary the model has neither the brief nor the last look, so both are sent again.
#[test]
fn after_a_summary_the_brief_and_the_look_are_sent_again() {
    run(async {
        let answers = vec![text("One."), text("A summary."), text("Two.")];
        let fx = Fx::new("summary", answers).await;
        fx.ask("First?").await;
        fx.ended().await;
        let session = assistant::find(&fx.app.state, &Caller::person(), &fx.id).await;
        let session = session.unwrap();
        let look = Look {
            path: "/runs".into(),
            ..Look::default()
        };
        session.give_look(look, false);
        let long = json!({"type": "text", "text": "x".repeat(500_000)});
        session.push("user", vec![long]);
        fx.ask("Second?").await;
        fx.ended().await;
        let summary = fx.sent(1)["messages"].to_string();
        assert!(summary.contains("summarize"), "the second call summarizes");
        let second = asked(&fx, 2);
        assert!(second.contains("<project_brief>"), "{second:.300}");
        assert!(fx.sent(2)["messages"].to_string().contains("<summary>"));
        assert_eq!(session.last_look(), None);
    });
}

#[test]
fn a_skill_named_after_a_slash_is_loaded_for_the_question() {
    run(async {
        let fx = Fx::new("slash", vec![text("Done.")]).await;
        fx.ask("/diagnose-run why did it fail?").await;
        let view = fx.ended().await;
        assert_eq!(of(&view, "plan")[0]["skill"], "diagnose-run");
        let question = asked(&fx, 0);
        assert!(
            question.contains("<skill>\nSkill diagnose-run: "),
            "{question:.500}"
        );
        assert!(question.ends_with("/diagnose-run why did it fail?"));
    });
}

/// The router picks from the skills in its question; its instructions and tool stay the same.
#[test]
fn the_router_picks_a_skill() {
    run(async {
        let route = json!({"tier": "main", "read_first": [], "docs_query": "",
            "skill": "improve-team"});
        let fx = Fx::new("routed", vec![call("route", route), text("Ok.")]).await;
        let fx = with_options(fx, json!({"fast_router": true})).await;
        fx.ask("How can the team pass more often?").await;
        let view = fx.ended().await;
        let plan = of(&view, "plan")[0];
        assert_eq!(plan["skill"], "improve-team", "{plan}");
        let routed = fx.sent(0)["messages"].to_string();
        assert!(
            routed.contains("<skills>") && routed.contains("- improve-team: "),
            "{routed:.400}"
        );
        assert!(asked(&fx, 1).contains("<skill>\nSkill improve-team: "));
    });
}

#[test]
fn a_skill_is_loaded_by_the_tool() {
    run(async {
        let both = calls(&[
            ("a", "load_skill", json!({"name": "walk-through"})),
            ("b", "load_skill", json!({"name": "no-such-skill"})),
        ]);
        let fx = Fx::new("load", vec![both, text("Ok.")]).await;
        fx.ask("Show me around").await;
        fx.ended().await;
        let told = fx.told(1);
        assert!(
            told[0].starts_with("Skill walk-through: "),
            "{:.200}",
            told[0]
        );
        assert!(told[1].contains("There is no skill") && told[1].contains("diagnose-run"));
    });
}

/// A project that lets edits through still sees every save of its kit first.
#[test]
fn saving_a_skill_always_asks_and_writes_what_was_shown() {
    run(async {
        let save = json!({"kind": "skill", "name": "check-refunds", "text": SKILL});
        let fx = Fx::new("save", vec![call("kit_save", save), text("Saved.")]).await;
        fx.let_edits_through();
        fx.ask("Remember how we check refunds").await;
        let item = fx.waiting().await;
        assert_eq!(item["approval"]["access"], "edit");
        let diff = item["approval"]["diff"].as_str().unwrap();
        assert!(diff.contains("+name: check-refunds"), "{diff}");
        assert!(
            !skill_file(&fx).exists(),
            "nothing is written before the yes"
        );
        fx.decide(&item, true, None).await;
        fx.ended().await;
        assert_eq!(std::fs::read_to_string(skill_file(&fx)).unwrap(), SKILL);
        assert!(fx.told(1)[0].starts_with("The person agreed"));
        let (_, kit) = fx.app.get("/api/assistant/kit").await;
        let skills = kit["skills"].as_array().unwrap();
        let ours = skills
            .iter()
            .find(|s| s["name"] == "check-refunds")
            .unwrap();
        assert_eq!(ours["from"], "project");
    });
}

#[test]
fn a_file_changed_after_it_was_shown_is_not_overwritten() {
    run(async {
        let save = json!({"kind": "skill", "name": "check-refunds", "text": SKILL});
        let fx = Fx::new("changed", vec![call("kit_save", save), text("Ok.")]).await;
        fx.ask("Remember how we check refunds").await;
        let item = fx.waiting().await;
        let file = skill_file(&fx);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "written by hand").unwrap();
        fx.decide(&item, true, None).await;
        fx.ended().await;
        assert!(
            fx.told(1)[0].contains("changed after it was shown"),
            "{:?}",
            fx.told(1)
        );
        assert_eq!(std::fs::read_to_string(file).unwrap(), "written by hand");
    });
}

#[test]
fn the_memory_is_saved_only_after_a_yes() {
    run(async {
        let save = json!({"kind": "memory", "text": "Answer briefly."});
        let fx = Fx::new("remember", vec![call("kit_save", save), text("Ok.")]).await;
        fx.ask("Remember to answer briefly").await;
        let item = fx.waiting().await;
        assert!(item["approval"]["diff"]
            .as_str()
            .unwrap()
            .contains("+Answer briefly."));
        assert_eq!(fx.app.get("/api/assistant/memory").await.1["text"], "");
        fx.decide(&item, true, None).await;
        fx.ended().await;
        let (_, kept) = fx.app.get("/api/assistant/memory").await;
        assert_eq!(
            (kept["text"].as_str(), kept["version"].as_i64()),
            (Some("Answer briefly."), Some(1))
        );
    });
}

/// Built-in and plugin skills, broken files and deletes of nothing are refused without asking.
/// A save without text never deletes, and a delete with text never writes.
#[test]
fn what_can_not_be_saved_is_refused_without_asking() {
    run(async {
        let skill = |name: &str, text: &str| json!({"kind": "skill", "name": name, "text": text});
        let all = calls(&[
            ("a", "kit_save", skill("diagnose-run", SKILL)),
            ("b", "kit_save", skill("acme:triage", SKILL)),
            ("c", "kit_save", skill("check-refunds", "no front matter")),
            ("d", "kit_delete", skill("check-refunds", SKILL)),
            (
                "e",
                "kit_save",
                json!({"kind": "skill", "name": "check-refunds"}),
            ),
        ]);
        let fx = Fx::new("refused", vec![all, text("Ok.")]).await;
        fx.ask("Save them").await;
        let view = fx.ended().await;
        for tool in of(&view, "tool") {
            assert_eq!(tool["state"], "failed", "{tool}");
            assert!(tool["approval"].is_null(), "nobody was asked: {tool}");
        }
        let told = fx.told(1);
        assert!(told[0].contains("built-in"), "{}", told[0]);
        assert!(told[1].contains("plugin"), "{}", told[1]);
        assert!(told[2].contains("front matter"), "{}", told[2]);
        assert!(
            told[3].contains("no assistant/skills/check-refunds/SKILL.md"),
            "{}",
            told[3]
        );
        assert!(told[4].contains("needs `text`"), "{}", told[4]);
        assert!(!fx.dir.path().join("assistant").exists());
    });
}

#[test]
fn core_false_offers_only_the_first_tools() {
    run(async {
        let fx = Fx::new("core", vec![text("Ok.")]).await;
        fx.ask("Hi").await;
        fx.ended().await;
        let tools = fx.sent(0)["tools"].to_string();
        assert!(tools.contains("\"worlds_put\"") && tools.contains("\"runs_control\""));
        let fx = with_options(fx, json!({"core": false})).await;
        fx.ask("Hi").await;
        fx.ended().await;
        let first_only = fx.sent(1)["tools"].to_string();
        assert!(!first_only.contains("\"worlds_put\"") && !first_only.contains("runs_control"));
        assert!(first_only.contains("\"runs_steps\"") && first_only.contains("find_operations"));
    });
}

/// Pausing or stopping a run changes something that spends money: its card names the run, how
/// it stands, what is done to it and its limit.
#[test]
fn a_run_control_card_names_the_run_and_its_limit() {
    run(async {
        let action = json!({"action": "stop"});
        let [branch, facts] = card("control", ("runs_control", "id"), action, Some(2.0)).await;
        let named = format!("Stops, unscored, the run of task 27 by The team (branch {branch})");
        assert!(facts.contains(&named), "{facts}");
        assert!(
            facts.contains("which is running now") && facts.contains("$2.00"),
            "{facts}"
        );
    });
}

#[test]
fn the_example_card_lists_what_it_adds() {
    run(async {
        let fx = Fx::new(
            "example",
            vec![call("project_example", json!({})), text("Ok.")],
        )
        .await;
        fx.ask("Add the example").await;
        let item = fx.waiting().await;
        let facts = item["approval"]["facts"].to_string();
        assert!(facts.contains("Adds world order-desk"), "{item}");
        assert!(
            facts.contains("Adds experiment order-desk-first-run"),
            "{facts}"
        );
        fx.decide(&item, false, None).await;
        fx.ended().await;
        assert!(!fx.dir.path().join("worlds/order-desk").exists());
    });
}
