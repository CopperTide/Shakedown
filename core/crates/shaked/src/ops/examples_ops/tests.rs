//! A shipped example: what of it runs here, what is left out with a world this shaked can't run,
//! its data where runs can't take it, and that adding it never overwrites.

use std::path::Path;

use axum::http::StatusCode;
use shakedown_project::format::{Kind, WorldFile};
use shakedown_project::{Id, Project};

use super::{checked, example_files, kept, project_folders, Here};

const WORLD_A: &str = "format: shakedown-world/3\nlabel: A\npackage: listed\nconnectors:\n- {id: retail, label: R, mode: stand-in}\ndata:\n- {file: data/x.json, seeds: retail, default_state: true}\nviews: [views/v.yaml]\n";
const WORLD_B: &str = "format: shakedown-world/3\nlabel: B\npackage: elsewhere\nconnectors:\n- {id: retail, label: R, mode: stand-in}\n";

const VIEW: &str = "format: shakedown-view/1\nlabel: V\npart: retail\npanels:\n  feed: {kind: feed, kinds: [alarm]}\nscreens:\n  - {id: main, label: Main, areas: [feed]}\n";

fn scenario(world: &str) -> String {
    format!("format: shakedown-scenario/1\nlabel: S\nworld: {world}\ntask: Do it.\n")
}

fn setup() -> String {
    "format: shakedown-setup/1\nlabel: T\nteam:\n  kind: builtin\n  agents:\n  - {id: agent, model: m, tools: ['*'], role: Work.}\n".into()
}

fn experiment(world: &str, scenario: &str, setups: &[&str]) -> String {
    let setups = setups.join(", ");
    format!("format: shakedown-experiment/1\nlabel: E\nworld: {world}\nscenario: {scenario}\nsetups: [{setups}]\nrepeats: {{per_setup: 1}}\n")
}

/// An example folder: world `a` (package `listed`, a data file and a view) and world `b`
/// (package `elsewhere`), a scenario and an experiment on each, a setup both use and one only
/// `b`'s experiment uses.
fn example() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    Project::init(dir.path(), "Ex", false).unwrap();
    let files = [
        ("worlds/a/world.yaml", WORLD_A.to_string()),
        ("worlds/a/data/x.json", "{}".into()),
        ("worlds/a/views/v.yaml", VIEW.into()),
        ("worlds/b/world.yaml", WORLD_B.into()),
        ("scenarios/s-a.yaml", scenario("a")),
        ("scenarios/s-b.yaml", scenario("b")),
        ("setups/shared.yaml", setup()),
        ("setups/only-b.yaml", setup()),
        ("experiments/e-a.yaml", experiment("a", "s-a", &["shared"])),
        ("experiments/e-b.yaml", experiment("b", "s-b", &["shared", "only-b"])),
    ];
    for (path, text) in files {
        write(dir.path(), path, &text);
    }
    let project = Project::open(dir.path()).unwrap();
    assert!(project.problems.is_empty(), "{:?}", project.problems);
    (dir, project)
}

fn write(root: &Path, path: &str, text: &str) {
    let to = root.join(path);
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    std::fs::write(to, text).unwrap();
}

fn only_listed(p: &str) -> bool {
    p == "listed"
}

fn paths(files: &shakedown_project::store::Files) -> Vec<&str> {
    files.keys().map(String::as_str).collect()
}

#[test]
fn a_world_this_shaked_cant_run_is_left_out_with_what_only_it_uses() {
    let (_dir, ex) = example();
    let here = Here { listed: &only_listed, keeps_data: true };
    let kept = kept(&ex, &here);
    assert_eq!(kept.worlds, ["a"]);
    let dropped: Vec<(Kind, &str)> = kept.dropped.iter().map(|(k, i)| (*k, i.as_str())).collect();
    let want = [(Kind::World, "b"), (Kind::Scenario, "s-b"), (Kind::Setup, "only-b"), (Kind::Experiment, "e-b")];
    let mut want = want.to_vec();
    want.sort();
    assert_eq!(dropped, want);
    let files = example_files(&ex, &here).unwrap();
    let want = [
        "experiments/e-a.yaml", "scenarios/s-a.yaml", "setups/shared.yaml",
        "worlds/a/data/x.json", "worlds/a/views/v.yaml", "worlds/a/world.yaml",
    ];
    assert_eq!(paths(&files), want);
}

#[test]
fn where_runs_cant_take_a_worlds_data_its_marks_and_files_are_left_out() {
    let (_dir, ex) = example();
    let here = Here { listed: &only_listed, keeps_data: false };
    let files = example_files(&ex, &here).unwrap();
    assert!(!files.contains_key("worlds/a/data/x.json"));
    assert!(files.contains_key("worlds/a/views/v.yaml"));
    let text = std::str::from_utf8(&files["worlds/a/world.yaml"]).unwrap();
    let world: WorldFile = serde_yaml_ng::from_str(text).unwrap();
    assert!(world.data.is_empty());
    assert_eq!((world.package.as_deref(), world.views.len()), (Some("listed"), 1));
}

#[test]
fn added_to_a_project_it_has_no_problems_and_a_second_time_is_refused() {
    let (_dir, ex) = example();
    let here = Here { listed: &|_| true, keeps_data: false };
    let files = example_files(&ex, &here).unwrap();
    let target = tempfile::tempdir().unwrap();
    let mut project = Project::init(target.path(), "Mine", false).unwrap();
    let plan = checked(&project, &files).unwrap();
    assert_eq!(plan.items.len(), 8);
    project.import_files(&plan).unwrap();
    assert!(project.problems.is_empty(), "{:?}", project.problems);
    assert_eq!(project.config.name, "Mine");
    assert!(project.get(Kind::Experiment, &Id::parse("e-b").unwrap()).is_some());
    let again = checked(&project, &files);
    assert!(again.is_err_and(|e| e.status == StatusCode::CONFLICT));
}

/// An example folder named by `SHAKEDOWN_CHECK_EXAMPLE` (with `SHAKEDOWN_CHECK_LISTED`, the
/// `,`-separated packages to treat as installed) adds to an empty project without problems, as
/// hosted adds it (no data files). Skipped when unset: run it before shipping an example.
#[test]
fn a_shipped_example_adds_without_problems() {
    let Some(dir) = std::env::var_os("SHAKEDOWN_CHECK_EXAMPLE") else { return };
    let listed: Vec<String> = (std::env::var("SHAKEDOWN_CHECK_LISTED").unwrap_or_default())
        .split(',')
        .map(str::to_string)
        .collect();
    let is_listed = |p: &str| listed.iter().any(|l| l == p);
    let here = Here { listed: &is_listed, keeps_data: false };
    let example = Project::open(Path::new(&dir)).unwrap();
    let files = example_files(&example, &here).unwrap();
    let target = tempfile::tempdir().unwrap();
    let mut project = Project::init(target.path(), "Mine", false).unwrap();
    let plan = checked(&project, &files).unwrap();
    project.import_files(&plan).unwrap();
    assert!(project.problems.is_empty(), "{:?}", project.problems);
    let count = |k| project.list(k).len();
    eprintln!("added: {} worlds, {} scenarios, {} setups, {} experiments; left out {:?}",
        count(Kind::World), count(Kind::Scenario), count(Kind::Setup), count(Kind::Experiment),
        kept(&example, &here).dropped);
}

#[test]
fn an_examples_folder_is_a_project_folder_or_holds_some() {
    let (dir, _ex) = example();
    assert_eq!(project_folders(dir.path()), [dir.path().to_path_buf()]);
    let parent = tempfile::tempdir().unwrap();
    for name in ["b", "a"] {
        Project::init(&parent.path().join(name), name, false).unwrap();
    }
    std::fs::create_dir(parent.path().join("not-a-project")).unwrap();
    let found = project_folders(parent.path());
    assert_eq!(found, [parent.path().join("a"), parent.path().join("b")]);
    assert!(project_folders(&parent.path().join("missing")).is_empty());
}
