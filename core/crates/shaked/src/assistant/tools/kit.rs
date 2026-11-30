//! The kit's tools: loading a skill, and saving or deleting the project's own skills, subagents
//! and memory. Saving and deleting are tools of the chat only, never operations of the registry:
//! there, any connected program could call them over MCP or HTTP and steer later conversations.
//! They always ask with a diff, whatever the project's edit setting says, and working out what
//! to show never writes.

use serde::Deserialize;
use serde_json::{json, Value};
use shakedown_project::store::Store;

use super::{spec, Needs, Outcome, Proposal, Stakes, Toolbox};
use crate::assistant::kit::{
    memory, parse, taken, valid_name,
    write::{self, fingerprint, Put},
    Kit, Shape, MAX_EACH, SUBAGENTS,
};
use crate::ops::{unified_diff, OpError};

#[cfg(test)]
mod tests;

pub const LOAD: &str = "load_skill";
pub const SAVE: &str = "kit_save";
pub const DELETE: &str = "kit_delete";

const LOAD_ABOUT: &str =
    "Gives the steps of a skill: how to do one kind of work well. Load one when a \
question matches its description, before you start that work.";
const SAVE_ABOUT: &str = "Saves one of the project's own skills (assistant/skills/NAME/SKILL.md), or \
the assistant's memory of this project. For a skill, `text` is the whole file: front matter with name and \
description, then Markdown. For the memory, `text` is all of it, at most 4 KB: read the memory in the \
project brief and change only what the person asked. The person always sees the change first.";
/// What the tools add about subagents, once there are some ([`SUBAGENTS`]).
const SAVE_AGENTS: &str =
    " A subagent (assistant/agents/NAME.md, kind `agent`) is saved the same way; \
its front matter also has tier and tools.";
const DELETE_ABOUT: &str =
    "Deletes one of the project's own skills. The person always sees it first. \
Built-in ones and those of plugins can't be deleted.";
const DELETE_AGENTS: &str = " Subagents are deleted the same way, with kind `agent`.";
/// What a model that asks for a subagent anyway is told.
const NO_AGENTS: &str =
    "Subagents aren't available yet, so nothing was saved. Save the steps as a skill instead.";

pub(super) fn specs() -> (Value, [Value; 2]) {
    let name = json!({"type": "string"});
    let load = spec(LOAD, LOAD_ABOUT, json!({ "name": name }), &["name"]);
    let (saved, deleted): (&[&str], &[&str]) = match SUBAGENTS {
        true => (&["skill", "agent", "memory"], &["skill", "agent"]),
        false => (&["skill", "memory"], &["skill"]),
    };
    let kind = |kinds: &[&str]| json!({"type": "string", "enum": kinds});
    let save = json!({"kind": kind(saved),
        "name": {"type": "string", "description": "For a skill: its name, such as `check-refunds`."},
        "text": {"type": "string"}});
    let delete = json!({"kind": kind(deleted), "name": name});
    let (save_about, delete_about) = (
        about(SAVE_ABOUT, SAVE_AGENTS),
        about(DELETE_ABOUT, DELETE_AGENTS),
    );
    let save = spec(SAVE, &save_about, save, &["kind", "text"]);
    let delete = spec(DELETE, &delete_about, delete, &["kind", "name"]);
    (load, [save, delete])
}

/// What a tool does, with what it does for subagents once there are some.
fn about(skills: &str, agents: &str) -> String {
    match SUBAGENTS {
        true => format!("{skills}{agents}"),
        false => skills.to_string(),
    }
}

/// What a save or a delete is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum What {
    Skill,
    Agent,
    Memory,
}

/// A save or a delete, as the model asks for it, and, once shown, what it was shown against.
#[derive(Deserialize)]
struct Asked {
    kind: What,
    #[serde(default)]
    name: Option<String>,
    /// The new text; `None` for a delete.
    #[serde(default)]
    text: Option<String>,
    /// The file's fingerprint when it was shown.
    #[serde(default)]
    seen: Option<String>,
    /// The memory's version when it was shown.
    #[serde(default)]
    version: Option<i64>,
}

/// The text of a skill, for the model.
pub(super) async fn load(tools: &Toolbox, input: &Value) -> Outcome {
    let kit = Kit::of(&tools.ctx().project).await;
    let name = input["name"].as_str().unwrap_or_default();
    let name = name.trim_start_matches('/');
    match kit.skill(name) {
        Some(skill) => Outcome {
            text: skill.given(),
            shown: json!({"name": skill.name, "from": skill.from.label()}),
            ok: true,
            usage: Default::default(),
        },
        None => {
            let names: Vec<&str> = kit.skills.iter().map(|s| s.name.as_str()).collect();
            Outcome::error(format!(
                "There is no skill {name:?}. The skills are: {}.",
                names.join(", ")
            ))
        }
    }
}

/// What a save or delete would change, shown to the person. Nothing is written finding out.
pub(super) async fn needs(tools: &Toolbox, tool: &str, input: &Value) -> Needs {
    let mut asked: Asked = match serde_json::from_value(input.clone()) {
        Ok(asked) => asked,
        Err(e) => return Needs::Refused(format!("the input doesn't fit {tool}: {e}")),
    };
    // Whether it writes or deletes is the tool's, never what else the input holds.
    match tool {
        SAVE if asked.text.is_none() => {
            return Needs::Refused("kit_save needs `text`: the whole new file or memory.".into())
        }
        SAVE => {}
        _ => asked.text = None,
    }
    let found = match (tool, asked.kind) {
        (SAVE, What::Memory) => memory_change(tools, &asked).await,
        (_, What::Memory) => Err("The memory can't be deleted; save it empty instead.".into()),
        (_, What::Skill) => file_change(tools, Shape::Skill, &asked).await,
        (_, What::Agent) if !SUBAGENTS => Err(NO_AGENTS.into()),
        (_, What::Agent) => file_change(tools, Shape::Agent, &asked).await,
    };
    match found {
        Ok(proposal) => Needs::Yes(proposal),
        Err(why) => Needs::Refused(why),
    }
}

async fn memory_change(tools: &Toolbox, asked: &Asked) -> Result<Proposal, String> {
    let text = asked.text.as_deref().unwrap_or_default();
    if let Some(why) = memory::refused(text) {
        return Err(why);
    }
    let now = memory::read(&tools.state, &tools.caller).await;
    let now = now.map_err(|e| e.message().to_string())?;
    let Some(folder) = now.folder else {
        return Err("The memory is kept for a project folder, and none is open.".into());
    };
    if now.text == text {
        return Err("The memory already says exactly this, so nothing would change.".into());
    }
    Ok(Proposal {
        access: "edit",
        diff: Some(unified_diff(&now.text, text)),
        stakes: facts(format!("Changes what the assistant remembers for {folder}")),
        input: json!({"kind": "memory", "text": text, "version": now.version}),
    })
}

fn facts(fact: String) -> Stakes {
    Stakes {
        facts: vec![fact],
        files: vec![],
    }
}

/// The change to a skill's or subagent's file: the whole new file, or (without text) none. The
/// files are read on a thread that may block, never on the async runtime's.
async fn file_change(tools: &Toolbox, shape: Shape, asked: &Asked) -> Result<Proposal, String> {
    let name = asked.name.clone().unwrap_or_default();
    named(shape, &name)?;
    let project = tools.ctx().project.current().await;
    let project = project.map_err(|e| e.to_string())?;
    let new = asked.text.clone();
    let found =
        tokio::task::spawn_blocking(move || change_of(&project, shape, &name, new.as_deref()));
    let failed = |_| Err("The project's files could not be read. Try again.".to_string());
    found.await.unwrap_or_else(failed)
}

/// What a save of `new` (or, with `None`, a delete) would change in `project`.
fn change_of(
    project: &shakedown_project::Project,
    shape: Shape,
    name: &str,
    new: Option<&str>,
) -> Result<Proposal, String> {
    let store = &**project.store();
    let now = write::current(store, shape, name)?;
    let (file, _) = write::path(shape, name);
    match new {
        Some(text) => checked(store, shape, name, text, now.is_none())?,
        None if now.is_none() => return Err(format!("There is no {file} to delete.")),
        None => {}
    }
    if now.as_deref() == new {
        return Err(format!(
            "{file} already says exactly this, so nothing would change."
        ));
    }
    let change = Change {
        shape,
        name,
        file: &file,
    };
    Ok(change.proposal(now.as_deref(), new))
}

/// A file a save or a delete changes.
struct Change<'a> {
    shape: Shape,
    name: &'a str,
    file: &'a str,
}

impl Change<'_> {
    /// What the person is asked: the file going from `now` to `new` (`None`: none).
    fn proposal(&self, now: Option<&str>, new: Option<&str>) -> Proposal {
        let file = self.file;
        let (access, fact) = match new {
            Some(_) => ("edit", format!("Writes {file} in the project")),
            None => ("delete", format!("Deletes {file} from the project")),
        };
        let seen = fingerprint(now);
        let mut input = json!({"kind": self.shape.as_str(), "name": self.name, "seen": seen});
        if let Some(text) = new {
            input["text"] = json!(text);
        }
        let diff = unified_diff(now.unwrap_or_default(), new.unwrap_or_default());
        Proposal {
            access,
            diff: Some(diff),
            stakes: facts(fact),
            input,
        }
    }
}

/// Why `name` can't be a project's own skill or subagent, if it can't.
fn named(shape: Shape, name: &str) -> Result<(), String> {
    let kind = shape.as_str();
    let built_in = match shape {
        Shape::Skill => Kit::built_in().skill(name).is_some(),
        Shape::Agent => Kit::built_in().agent(name).is_some(),
    };
    match () {
        _ if !valid_name(name) => Err(format!(
            "A {kind}'s name is 1 to 40 lowercase letters, digits and dashes (a plugin's can't be \
             written here); {name:?} isn't."
        )),
        _ if built_in => Err(format!(
            "{name:?} is a built-in {kind}, which can't be changed. Save the project's own \
             under another name."
        )),
        _ => Ok(()),
    }
}

/// Why `text` can't be saved, if it can't: it must pass the rules a loaded file must pass, and
/// a new file must fit in the number the reader reads, which counts every entry of the folder,
/// broken ones too.
fn checked(
    store: &dyn Store,
    shape: Shape,
    name: &str,
    text: &str,
    new: bool,
) -> Result<(), String> {
    let parsed = parse(text, shape, name);
    parsed.map_err(|why| format!("Nothing was saved: {why}."))?;
    let (_, folders) = write::path(shape, name);
    let folder = &folders[1];
    match new && taken(store, folder) >= MAX_EACH {
        true => Err(format!(
            "{folder} holds {MAX_EACH} entries already, the most that are read, so a new one \
             would never load. Remove one first."
        )),
        false => Ok(()),
    }
}

/// Saves or deletes the file of `shape` that `asked` names.
async fn put(tools: &Toolbox, shape: Shape, asked: Asked) -> Result<Value, OpError> {
    let what = match asked.text {
        Some(_) => "saved",
        None => "deleted",
    };
    let put = Put {
        shape,
        name: asked.name.unwrap_or_default(),
        text: asked.text,
        seen: asked.seen.unwrap_or_default(),
    };
    let file = write::put(tools.ctx().project, put).await?;
    Ok(json!({ what: file }))
}

/// Saves or deletes exactly what the person agreed to.
pub(super) async fn run(tools: &Toolbox, tool: &str, input: Value) -> Outcome {
    let asked: Asked = match serde_json::from_value(input) {
        Ok(asked) => asked,
        Err(e) => return Outcome::error(format!("the input doesn't fit {tool}: {e}")),
    };
    let done = match (asked.kind, asked.seen.as_deref(), asked.version) {
        (What::Memory, _, Some(version)) => {
            let text = asked.text.unwrap_or_default();
            let kept = memory::write(&tools.state, &tools.caller, &text, version).await;
            kept.map(|m| json!({"remembered": m.text, "version": m.version}))
        }
        (What::Skill, Some(_), _) => put(tools, Shape::Skill, asked).await,
        (What::Agent, Some(_), _) => put(tools, Shape::Agent, asked).await,
        _ => return Outcome::error("Nothing was saved: the person must see this first."),
    };
    Outcome::of(done.map_err(|e| e.message().to_string()))
}
