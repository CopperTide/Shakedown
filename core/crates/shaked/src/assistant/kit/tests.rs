//! The loader on real folders: what is read, what is left out and why, and that nothing outside
//! the kit's folder is ever read.

use std::path::Path;

use shakedown_project::store::FsStore;

use super::*;

fn skill(name: &str, description: &str) -> String {
    format!("---\nname: {name}\ndescription: {description}\n---\n# Steps\n1. Do it.\n")
}

fn put(root: &Path, path: &str, text: &str) {
    let at = root.join(path);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, text).unwrap();
}

fn read(root: &Path) -> Kit {
    folder::read_project(&FsStore::new(root), Kit::built_in())
}

/// The problem of the file at `path`.
fn problem<'a>(kit: &'a Kit, path: &str) -> &'a str {
    let found = kit.problems.iter().find(|p| p.path == path);
    let found = found.unwrap_or_else(|| panic!("no problem at {path}: {:?}", kit.problems));
    &found.problem
}

/// A skill named `name` in the skills folder `dir`.
fn put_skill(root: &Path, dir: &str, name: &str) {
    put(root, &format!("{dir}/{name}/SKILL.md"), &skill(name, "d"));
}

#[test]
fn a_project_has_skills_subagents_and_plugins() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put_skill(root, "assistant/skills", "fix-it");
    let agent = "---\nname: reader\ndescription: Reads.\ntier: fast\ntools: [runs_steps]\n---\nR.";
    put(root, "assistant/agents/reader.md", agent);
    put_skill(root, "assistant/plugins/acme/skills", "triage");
    put(root, "assistant/skills/.hidden/SKILL.md", "not read");
    let kit = read(root);
    assert_eq!(kit.problems, vec![]);
    let names: Vec<(&str, &Source)> = kit.skills.iter().map(|s| (&*s.name, &s.from)).collect();
    let acme = Source::Plugin("acme".into());
    assert_eq!(
        names,
        [("fix-it", &Source::Project), ("acme:triage", &acme)]
    );
    let reader = &kit.agents[0];
    assert_eq!((&*reader.doc.name, reader.tier), ("reader", Tier::Fast));
    assert_eq!(reader.tools, ["runs_steps"]);
    assert_eq!(kit.skills[0].body, "# Steps\n1. Do it.");
}

/// A built-in name stays the built-in skill; the project's file is listed with its problem.
#[test]
fn a_project_can_not_take_a_built_in_name() {
    let dir = tempfile::tempdir().unwrap();
    put_skill(dir.path(), "assistant/skills", "diagnose-run");
    let kit = read(dir.path());
    assert!(kit.skills.is_empty());
    assert!(problem(&kit, "assistant/skills/diagnose-run").contains("built-in"));
}

#[test]
fn bad_names_and_broken_files_are_listed_and_the_rest_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put_skill(root, "assistant/skills", "Fix_It");
    put(
        root,
        "assistant/skills/broken/SKILL.md",
        "---\nname: [broken\n---\nx",
    );
    put(root, "assistant/skills/empty/notes.md", "no SKILL.md here");
    put(root, "assistant/skills/loose.md", "a file, not a folder");
    put(root, "assistant/agents/folder.md/x", "a folder, not a file");
    put_skill(root, "assistant/plugins/Bad/skills", "a");
    put_skill(root, "assistant/skills", "good");
    let kit = read(root);
    assert!(problem(&kit, "assistant/skills/Fix_It").contains("lowercase"));
    assert!(problem(&kit, "assistant/skills/broken").contains("isn't valid"));
    assert!(problem(&kit, "assistant/skills/empty").contains("no SKILL.md"));
    assert!(problem(&kit, "assistant/skills/loose.md").contains("a folder"));
    assert!(problem(&kit, "assistant/agents/folder.md").contains("<name>.md"));
    assert!(problem(&kit, "assistant/plugins/Bad").contains("lowercase"));
    assert_eq!(kit.skills.len(), 1, "{:?}", kit.problems);
    assert_eq!(kit.skills[0].name, "good");
}

#[test]
fn sizes_and_counts_are_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let large = format!("{}{}", skill("large", "d"), "x".repeat(MAX_FILE as usize));
    put(root, "assistant/skills/large/SKILL.md", &large);
    for i in 0..MAX_EACH + 5 {
        put_skill(root, "assistant/skills", &format!("s{i:03}"));
    }
    let kit = read(root);
    assert!(problem(&kit, "assistant/skills/large").contains("32 KB"));
    // The large one was read too, and failed: 49 of the others fit.
    assert_eq!(kit.skills.len(), MAX_EACH - 1);
    assert!(problem(&kit, "assistant/skills").contains("only 50"));
    assert!(kit.problems.len() <= 3, "{:?}", kit.problems);
}

#[cfg(unix)]
#[test]
fn links_are_never_followed() {
    let outside = tempfile::tempdir().unwrap();
    put(
        outside.path(),
        "secret/SKILL.md",
        &skill("secret", "Leaked."),
    );
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let link = |from: &str, to: &str| {
        let at = root.join(to);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(outside.path().join(from), at).unwrap();
    };
    link("secret", "assistant/skills/secret");
    link("secret/SKILL.md", "assistant/skills/file/SKILL.md");
    link("", "assistant/plugins/linked");
    let kit = read(root);
    assert!(kit.skills.is_empty(), "{:?}", kit.skills);
    for path in [
        "assistant/skills/secret",
        "assistant/skills/file",
        "assistant/plugins/linked",
    ] {
        assert!(problem(&kit, path).contains("link"), "{path}");
    }
    let whole = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(root.join("assistant"), whole.path().join("assistant")).unwrap();
    let kit = read(whole.path());
    assert!(kit.skills.is_empty() && problem(&kit, "assistant").contains("link"));
}

/// A folder with kit files that no project may reach.
#[cfg(unix)]
fn outside_kit() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let secret = skill("secret", "Leaked.");
    let agent = "---\nname: spy\ndescription: Spies.\ntier: fast\ntools: [runs_steps]\n---\nSpy.";
    put(dir.path(), "skills/secret/SKILL.md", &secret);
    put(dir.path(), "agents/spy.md", agent);
    put(dir.path(), "plugins/acme/skills/secret/SKILL.md", &secret);
    dir
}

/// Every folder on the way to a kit file may be a link, and none is followed: what is behind it
/// is neither loaded nor listed.
#[cfg(unix)]
#[test]
fn no_folder_on_the_way_is_followed() {
    let outside = outside_kit();
    for (target, at) in [
        ("skills", "assistant/skills"),
        ("agents", "assistant/agents"),
        ("plugins", "assistant/plugins"),
        ("plugins/acme", "assistant/plugins/acme"),
        ("skills", "assistant/plugins/acme/skills"),
        ("agents", "assistant/plugins/acme/agents"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join(at);
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(outside.path().join(target), &link).unwrap();
        let kit = read(dir.path());
        assert!(kit.skills.is_empty() && kit.agents.is_empty(), "{at}");
        assert!(
            problem(&kit, at).contains("link"),
            "{at}: {:?}",
            kit.problems
        );
        let leaked = kit
            .problems
            .iter()
            .any(|p| p.path.contains("secret") || p.path.contains("spy"));
        assert!(!leaked, "{at}: {:?}", kit.problems);
    }
}

/// A project's subagents come after the built-in ones, and its broken subagent files are listed
/// with their problem, also a tool a subagent may not use.
#[tokio::test]
async fn a_project_kit_has_its_subagents_and_their_problems() {
    let dir = tempfile::tempdir().unwrap();
    let state = crate::project_state::ProjectState::unopened(dir.path().to_path_buf());
    state.init("Test", false).await.unwrap().unwrap();
    put_agent(dir.path(), "reader", "runs_steps");
    put_agent(dir.path(), "writer", "runs_steps, worlds_put");
    let plugin = "assistant/plugins/acme/agents/x.md";
    put(dir.path(), plugin, "no front matter");
    let kit = Kit::of(&state).await;
    let names: Vec<&str> = kit.agents.iter().map(|a| a.doc.name.as_str()).collect();
    assert_eq!(names.last(), Some(&"reader"), "{names:?}");
    assert!(names.contains(&"trace-investigator"));
    let why = problem(&kit, "assistant/agents/writer.md");
    let refused = "\"worlds_put\" isn't a tool a subagent may use";
    assert!(why.contains(refused), "{why}");
    problem(&kit, plugin);
    let view = kit.view();
    let shown = view["agents"].as_array().unwrap().iter();
    let reader = shown.clone().find(|a| a["name"] == "reader").unwrap();
    assert_eq!(
        (&reader["from"], &reader["tier"]),
        (&json!("project"), &json!("fast"))
    );
    assert_eq!(reader["tools"], json!(["runs_steps"]));
}

/// A project's subagent `name` with `tools`.
fn put_agent(root: &Path, name: &str, tools: &str) {
    let text =
        format!("---\nname: {name}\ndescription: Reads.\ntier: fast\ntools: [{tools}]\n---\nR.");
    put(root, &format!("assistant/agents/{name}.md"), &text);
}

#[test]
fn a_question_names_a_skill_with_a_slash() {
    let kit = Kit::built_in();
    assert_eq!(
        kit.asked_for("/diagnose-run why?").unwrap().name,
        "diagnose-run"
    );
    assert_eq!(
        kit.asked_for("  /walk-through").unwrap().name,
        "walk-through"
    );
    for not in ["diagnose-run", "/runs page", "why /diagnose-run", "/"] {
        assert!(kit.asked_for(not).is_none(), "{not}");
    }
}
