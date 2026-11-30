//! The built-in skills are the product: each names only tools, fields and pages that exist, and
//! every file it shows passes the same checks a real file does.

use std::collections::BTreeSet;

use serde_json::Value;
use shakedown_project::format::{parse, ExperimentFile, ScenarioFile, SetupFile, WorldFile};

use super::super::{specs_of, Options};
use crate::assistant::kit::{self, Kit, Shape};
use crate::ops::{self, mcp};

/// A skill's text as written: what it puts in backticks, and its fenced blocks by language.
struct Quoted<'a> {
    inline: Vec<&'a str>,
    blocks: Vec<(&'a str, String)>,
}

fn quoted(text: &str) -> Quoted<'_> {
    let (mut inline, mut blocks) = (vec![], vec![]);
    let mut open: Option<(&str, String)> = None;
    for line in text.lines() {
        match (line.strip_prefix("```"), open.take()) {
            (Some(lang), None) => open = Some((lang, String::new())),
            (Some(_), Some(block)) => blocks.push(block),
            (None, Some((lang, mut block))) => {
                block.push_str(line);
                block.push('\n');
                open = Some((lang, block));
            }
            (None, None) => inline.extend(line.split('`').skip(1).step_by(2)),
        }
    }
    Quoted { inline, blocks }
}

/// Every property name in `value`, a schema, however deep.
fn properties(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            if let Some(Value::Object(props)) = map.get("properties") {
                out.extend(props.keys().cloned());
            }
            map.values().for_each(|v| properties(v, out));
        }
        Value::Array(all) => all.iter().for_each(|v| properties(v, out)),
        _ => {}
    }
}

/// The tools the model is offered, every operation, and every field of their inputs.
fn known() -> BTreeSet<String> {
    let specs = specs_of(&Options::default());
    let mut out: BTreeSet<String> = specs
        .iter()
        .map(|s| s["name"].as_str().unwrap().into())
        .collect();
    out.extend(ops::all().iter().map(mcp::tool_name));
    specs.iter().for_each(|s| properties(s, &mut out));
    ops::all()
        .iter()
        .for_each(|op| properties(&(op.input_schema)(), &mut out));
    out
}

/// The app's pages, as its router names them (`/runs/:runId/:branchId`).
fn pages() -> Vec<String> {
    let ui = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../ui/src");
    let named = |file: &str, before: &str, end: char| -> Vec<String> {
        let text = std::fs::read_to_string(format!("{ui}/{file}"));
        let text = text.expect("the UI's pages are next to the core");
        let after = text.split(before).skip(1);
        let names = after.filter_map(|rest| rest.split(end).next());
        names.map(String::from).collect()
    };
    let mut pages = named("App.tsx", "path=\"", '"');
    // Get started is drawn without the rest of the app, so only the navigation names it.
    pages.extend(named("features/shell/nav.ts", "to: '", '\''));
    pages
}

/// True when `path` (query left out) is a page of the app.
fn is_page(path: &str, pages: &[String]) -> bool {
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let parts: Vec<&str> = path.split('/').collect();
    pages.iter().any(|page| {
        let pattern: Vec<&str> = page.split('/').collect();
        pattern.len() == parts.len()
            && (pattern.iter().zip(&parts))
                .all(|(p, s)| p == s || (p.starts_with(':') && !s.is_empty()))
    })
}

/// A fenced YAML block passes the checks of the file format it names.
fn parses_as_its_format(yaml: &str) -> Result<(), String> {
    let format = yaml.lines().find_map(|l| l.strip_prefix("format: "));
    let checked = match format.unwrap_or_default() {
        "shakedown-world/3" => parse::<WorldFile>("world.yaml", yaml).map(drop),
        "shakedown-scenario/1" => parse::<ScenarioFile>("scenario.yaml", yaml).map(drop),
        "shakedown-setup/1" => parse::<SetupFile>("setup.yaml", yaml).map(drop),
        "shakedown-experiment/1" => parse::<ExperimentFile>("experiment.yaml", yaml).map(drop),
        other => return Err(format!("a YAML block of no file format: {other:?}")),
    };
    checked.map_err(|e| e.to_string())
}

/// A fenced Markdown block with front matter is a kit file that loads.
fn loads_as_a_kit_file(text: &str) -> Result<(), String> {
    let name = text.lines().find_map(|l| l.strip_prefix("name: "));
    let shape = match text.contains("\ntier: ") {
        true => Shape::Agent,
        false => Shape::Skill,
    };
    kit::parse(text, shape, name.unwrap_or_default()).map(drop)
}

#[test]
fn the_built_in_skills_name_only_what_exists() {
    let (known, pages) = (known(), pages());
    for skill in &Kit::built_in().skills {
        // Its front matter is four lines.
        let lines = skill.body.lines().count() + 4;
        assert!((40..=90).contains(&lines), "{}: {lines} lines", skill.name);
        names_only_what_exists(&skill.name, &skill.body, &known, &pages);
    }
}

/// A subagent's role names only what exists too, and it has only tools it may use.
#[test]
fn the_built_in_subagents_name_only_what_exists() {
    let (known, pages) = (known(), pages());
    let reads = kit::agent_tools();
    for agent in &Kit::built_in().agents {
        names_only_what_exists(&agent.doc.name, &agent.doc.body, &known, &pages);
        for tool in &agent.tools {
            assert!(reads.contains(tool), "{}: {tool}", agent.doc.name);
            assert!(
                agent.doc.body.contains(&format!("`{tool}`")),
                "{}: says nothing of {tool}",
                agent.doc.name
            );
        }
    }
}

/// Every tool, field and page that `body` (of `name`) quotes exists, and its blocks load.
fn names_only_what_exists(name: &str, body: &str, known: &BTreeSet<String>, pages: &[String]) {
    let quoted = quoted(body);
    for word in quoted.inline {
        let snake = word.contains('_') && word.chars().all(|c| c.is_ascii_lowercase() || c == '_');
        assert!(
            !snake || known.contains(word),
            "{name}: no tool or field {word}"
        );
        assert!(
            !word.starts_with('/') || is_page(word, pages),
            "{name}: no page {word}"
        );
    }
    for (lang, block) in quoted.blocks {
        let checked = match lang {
            "yaml" => parses_as_its_format(&block),
            "markdown" => loads_as_a_kit_file(&block),
            other => Err(format!("a block in {other:?}")),
        };
        checked.unwrap_or_else(|why| panic!("{name}: {why}\n{block}"));
    }
}

/// The addresses in the instructions on using the app are pages that exist.
#[test]
fn the_instructions_name_only_pages_that_exist() {
    let pages = pages();
    let system = crate::assistant::prompt::SYSTEM;
    let (_, part) = system.split_once("# Using the app").unwrap();
    let (part, _) = part.split_once("\n# ").unwrap();
    let named = quoted(part).inline;
    let named: Vec<_> = named.iter().filter(|w| w.starts_with('/')).collect();
    assert!(named.len() > 10, "{named:?}");
    for address in named {
        assert!(is_page(address, &pages), "no page {address}");
    }
}

#[test]
fn the_check_finds_what_does_not_exist() {
    let (known, pages) = (known(), pages());
    for real in [
        "runs_overview",
        "kit_save",
        "per_setup",
        "add_to_prompt",
        "runtimes_install",
    ] {
        assert!(known.contains(real), "{real}");
    }
    assert!(!known.contains("runs_rewind") && !known.contains("per_team"));
    assert!(is_page("/runs/RUN/BRANCH?step=4", &pages) && is_page("/settings/models", &pages));
    assert!(!is_page("/get-help", &pages) && !is_page("/runs/a/b/c", &pages));
    assert!(
        parses_as_its_format("format: shakedown-setup/1\nlabel: x\nteam: {kind: codex}\n").is_ok()
    );
    assert!(parses_as_its_format("format: shakedown-setup/1\nlabel: x\nteams: []\n").is_err());
}
