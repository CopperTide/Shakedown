//! The kit, the brief and the core tools, over the real routes: a skill is loaded by `/name`, by
//! the router or by the tool; the brief goes with a question only when the model doesn't have it;
//! saves of skills and the memory always ask and write only what was shown.

use serde_json::{json, Value};
use shaked::assistant::{self, hands::Look};
use shaked::auth::Caller;

use super::{call, calls, card, of, text, with_options, Fx};
use crate::support::{app::send, records, repo::fixture_repo, run, team_of};

const SKILL: &str = "---\nname: check-refunds\ndescription: Use when a refund run failed.\n---\n\
# Check refunds\n1. Read the refund calls.\n";
const AGENT: &str =
    "---\nname: reader\ndescription: Reads.\ntier: fast\ntools: [runs_steps]\n---\nRead it.\n";

/// The text of the last turn of the `n`th request: the question as the model got it.
fn asked(fx: &Fx, n: usize) -> String {
    let sent = fx.sent(n);
    let last = sent["messages"].as_array().unwrap().last().unwrap().clone();
    last["content"].as_str().unwrap_or_default().to_string()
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

/// Calls that can't be saved, and what each one is told.
fn refused() -> [(&'static str, Value, &'static str); 6] {
    let skill = |name: &str, text: &str| json!({"kind": "skill", "name": name, "text": text});
    let writes = AGENT.replace("runs_steps", "worlds_put");
    let agent = json!({"kind": "agent", "name": "reader", "text": writes});
    let no_file = "no assistant/skills/check-refunds/SKILL.md";
    let no_text = json!({"kind": "skill", "name": "check-refunds"});
    [
        ("kit_save", skill("diagnose-run", SKILL), "built-in"),
        ("kit_save", skill("acme:triage", SKILL), "plugin"),
        ("kit_save", skill("check-refunds", "x"), "front matter"),
        ("kit_delete", skill("check-refunds", SKILL), no_file),
        ("kit_save", no_text, "needs `text`"),
        ("kit_save", agent, "isn't a tool a subagent may use"),
    ]
}

/// Built-in and plugin skills, broken files, subagents that would write, and deletes of nothing
/// are refused without asking.
/// A save without text never deletes, and a delete with text never writes.
#[test]
fn what_can_not_be_saved_is_refused_without_asking() {
    run(async {
        let refused = refused();
        let ids = ["a", "b", "c", "d", "e", "f"];
        let all = ids.iter().zip(&refused);
        let all: Vec<_> = all
            .map(|(id, (tool, input, _))| (*id, *tool, input.clone()))
            .collect();
        let fx = Fx::new("refused", vec![calls(&all), text("Ok.")]).await;
        fx.ask("Save them").await;
        let view = fx.ended().await;
        assert_eq!(of(&view, "tool").len(), refused.len());
        for tool in of(&view, "tool") {
            assert_eq!(tool["state"], "failed", "{tool}");
            assert!(tool["approval"].is_null(), "nobody was asked: {tool}");
        }
        let told = fx.told(1);
        assert_eq!(told.len(), refused.len());
        for (told, (_, _, why)) in told.iter().zip(&refused) {
            assert!(told.contains(why), "{why}: {told}");
        }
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

/// A blind evaluation hides what the project's items say, so it gets no brief.
#[test]
fn a_blind_conversation_gets_no_brief() {
    run(async {
        let fx = Fx::new("blindbrief", vec![text("Ok.")]).await;
        let fx = with_options(fx, json!({"blind": true})).await;
        fx.ask("Why?").await;
        fx.ended().await;
        assert!(
            !asked(&fx, 0).contains("<project_brief>"),
            "{}",
            asked(&fx, 0)
        );
    });
}

/// The memory belongs to the folder itself, however its path was written.
#[test]
fn the_memory_is_kept_for_the_canonical_folder() {
    run(async {
        let fx = Fx::new("canonical", vec![]).await;
        let (_, memory) = fx.app.get("/api/assistant/memory").await;
        let real = std::fs::canonicalize(fx.dir.path()).unwrap();
        assert_eq!(memory["folder"], real.display().to_string(), "{memory}");
    });
}

/// A confirmed import whose plan nobody saw is refused without asking, directly and through
/// `use_operation`, also when it names a full commit.
#[test]
fn an_import_without_a_plan_is_not_asked_about() {
    run(async {
        let url = "https://example.com/acme/world.git";
        let commit = "0123456789abcdef0123456789abcdef01234567";
        let of_main = json!({"url": url, "ref": "main", "confirm": true});
        let of_commit = json!({"url": url, "ref": commit, "confirm": true});
        let through = json!({"name": "project.import_git", "arguments": of_main});
        let all = calls(&[
            ("a", "project_import_git", of_main),
            ("b", "project_import_git", of_commit),
            ("c", "use_operation", through),
        ]);
        let fx = Fx::new("unplanned", vec![all, text("Ok.")]).await;
        fx.let_edits_through();
        fx.ask("Import it").await;
        let view = fx.ended().await;
        for tool in of(&view, "tool") {
            assert!(tool["approval"].is_null(), "nobody was asked: {tool}");
        }
        let told = fx.told(1);
        assert_eq!(told.len(), 3);
        for told in told {
            let says = ["without `confirm`", "full commit", "`ref`"];
            assert!(says.iter().all(|s| told.contains(s)), "{told}");
        }
    });
}

/// What a model answers that plans an import, confirms it at anything but the planned commit,
/// then at that commit (`named`).
fn import_answers(url: &str, named: &Value) -> Vec<(u16, Value)> {
    let of_head = json!({"url": url, "id": "toy", "confirm": true});
    let other = json!({"url": url, "id": "toy", "ref": "0".repeat(40), "confirm": true});
    let use_it = |args: &Value| json!({"name": "project_import_git", "arguments": args});
    vec![
        call("project_import_git", json!({"url": url, "id": "toy"})),
        calls(&[
            ("a", "project_import_git", of_head),
            ("b", "use_operation", use_it(&other)),
        ]),
        call("use_operation", use_it(named)),
        text("Ok."),
    ]
}

/// After its plan, an import is asked about only at the commit the plan named. Any other ref is
/// refused, with the very call to make.
#[test]
fn an_import_is_confirmed_only_at_the_commit_its_plan_named() {
    run(async {
        let (repo, commit) = fixture_repo("pin");
        let url = repo.path().display().to_string();
        let named = json!({"url": url, "id": "toy", "ref": commit, "confirm": true});
        let answers = import_answers(&url, &named);
        let fx = Fx::new("pinned", answers).await;
        fx.ask("Import it").await;
        let plan = fx.waiting().await;
        fx.decide(&plan, true, None).await;
        fx.until("made all four calls", |v| of(v, "tool").len() == 4)
            .await;
        let item = fx.waiting().await;
        assert_eq!(item["input"]["arguments"], named, "{item}");
        fx.decide(&item, false, None).await;
        let view = fx.ended().await;
        let asked = of(&view, "tool").into_iter();
        let asked: Vec<bool> = asked.map(|t| !t["approval"].is_null()).collect();
        assert_eq!(asked, [true, false, false, true]);
        let told = fx.told(2);
        assert!(told[0].contains(&format!("\"commit\":\"{commit}\"")));
        for told in &told[1..] {
            assert!(told.contains(&named.to_string()), "{told}");
        }
    });
}

/// The brief names the five newest runs, each with its task, team and page.
#[test]
fn a_brief_names_the_newest_runs() {
    run(async {
        let fx = Fx::new("newruns", vec![text("Ok.")]).await;
        let store = records(&fx.app.state.store);
        let team = team_of(vec![]);
        let (changes, mut pages) = (json!({}), vec![]);
        for n in 0..6 {
            let run = store.create_run(&format!("task-{n}"), &team).await.unwrap();
            let made = store.create_branch(&run, None, &team, &changes, None);
            pages.push(format!("(/runs/{run}/{})", made.await.unwrap()));
        }
        fx.ask("Hi").await;
        fx.ended().await;
        let brief = asked(&fx, 0);
        assert_eq!(brief.matches("- branch ").count(), 5, "{brief}");
        assert!(!brief.contains(&pages[0]), "{brief}");
        let (first, last) = (brief.find(&pages[5]), brief.find(&pages[1]));
        assert!(first.unwrap() < last.unwrap(), "newest first: {brief}");
        assert!(brief.contains("task task-5 by"), "{brief}");
        // The Runs page has each run's first branch on top: a fork isn't "the newest run".
        let label = brief.lines().find(|l| l.starts_with("newest")).unwrap();
        assert!(label.contains("runs and forks"), "{label}");
        assert!(label.contains("isn't a fork"), "{label}");
    });
}

/// A folder that already holds as many skills as are read takes no new one: it would never load.
#[test]
fn a_full_skills_folder_takes_no_new_skill() {
    run(async {
        let save = json!({"kind": "skill", "name": "check-refunds", "text": SKILL});
        let fx = Fx::new("full", vec![call("kit_save", save), text("Ok.")]).await;
        for i in 0..50 {
            let broken = fx.dir.path().join(format!("assistant/skills/b{i:02}"));
            std::fs::create_dir_all(&broken).unwrap();
        }
        fx.ask("Remember how we check refunds").await;
        let view = fx.ended().await;
        assert!(of(&view, "tool")[0]["approval"].is_null());
        assert!(fx.told(1)[0].contains("50"), "{:?}", fx.told(1));
        assert!(!skill_file(&fx).exists());
    });
}

/// The kit the person sees has the project's `reader` beside the built-in subagents, and the
/// problem of the broken one.
fn shows_the_reader(kit: &Value) {
    let shown = kit["agents"].as_array().unwrap().iter();
    let reader = shown.clone().find(|a| a["name"] == "reader").unwrap();
    assert_eq!(reader["from"], "project");
    assert_eq!(reader["tier"], "fast");
    assert!(shown.clone().any(|a| a["name"] == "trace-investigator"));
    let problems = kit["problems"].to_string();
    assert!(
        problems.contains("assistant/agents/broken.md"),
        "{problems}"
    );
}

/// A subagent is saved like a skill, only after a yes, and is then on both sides: in the kit the
/// person sees, with the problems of broken files, and in the brief.
#[test]
fn a_subagent_is_saved_after_a_yes_and_shown_on_both_sides() {
    run(async {
        let save = json!({"kind": "agent", "name": "reader", "text": AGENT});
        let answers = vec![call("kit_save", save), text("Saved."), text("Ok.")];
        let fx = Fx::new("agents", answers).await;
        let agents = fx.dir.path().join("assistant/agents");
        std::fs::create_dir_all(&agents).unwrap();
        std::fs::write(agents.join("broken.md"), "no front matter").unwrap();
        fx.ask("Remember a reader").await;
        let item = fx.waiting().await;
        let diff = item["approval"]["diff"].as_str().unwrap();
        assert!(diff.contains("+tier: fast"), "{diff}");
        assert!(!agents.join("reader.md").exists(), "nothing before the yes");
        fx.decide(&item, true, None).await;
        fx.ended().await;
        let saved = std::fs::read_to_string(agents.join("reader.md"));
        assert_eq!(saved.unwrap(), AGENT);
        shows_the_reader(&fx.app.get("/api/assistant/kit").await.1);
        fx.ask("Hi").await;
        fx.ended().await;
        assert!(
            asked(&fx, 2).contains("- reader (fast tier): Reads."),
            "{}",
            asked(&fx, 2)
        );
    });
}
