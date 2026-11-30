//! The operations that aren't tools of their own: found by what they do, then called by name.

use std::sync::OnceLock;

use serde_json::{json, Value};
use shakedown_project::format::EditPolicy;

use super::{direct, spec, stakes, Needs, Proposal, Stakes, FIND, USE};
use crate::{
    assistant::options::Options,
    library::Index,
    ops::{self, delete_ops, mcp, Access, OpCtx, Operation},
};

/// The edits a project may let through without asking (`edit: apply_then_tell`): changes to one
/// of its own files. Never its settings, which hold that permission, and never anything that
/// brings in code.
const PLAIN: [&str; 5] = [
    "worlds.put",
    "scenarios.put",
    "setups.put",
    "experiments.put",
    "worlds.rename_group",
];

/// The edits that can be previewed before the person is asked, because a preview only reads the
/// project (and, for the example, the caller's own keys). Others may fetch from an address the
/// model chose, so even their plan waits for a yes.
const LOCAL: [&str; 8] = [
    "worlds.put",
    "scenarios.put",
    "setups.put",
    "experiments.put",
    "worlds.rename_group",
    "project.update",
    "project.restore",
    "project.example",
];

/// How many operations a search gives, each with its input schema.
const FOUND: usize = 4;

pub(super) fn specs() -> Vec<Value> {
    let find = "Finds operations by what they do and gives their names and input schemas: list, read, \
create, change or delete worlds, scenarios, agent setups and experiments; deploy an experiment; import \
from git; runtimes; analytics; project settings. Use it before use_operation unless you already have the \
schema.";
    let call = "Calls an operation that find_operations gave. Whatever changes files, starts runs, spends \
money or deletes is shown to the person first, and runs only if they agree. For a change, send the whole \
new item (read it first) and don't set `confirm`. To import or install something, first call without \
`confirm` to get the plan, then again with `confirm: true`. An import from git is then confirmed only with \
the plan's full `commit` as `ref`.";
    vec![
        spec(
            FIND,
            find,
            json!({"query": {"type": "string",
                "description": "What to do, such as \"change an agent setup\"."}}),
            &["query"],
        ),
        spec(
            USE,
            call,
            json!({
                "name": {"type": "string", "description": "Its name, such as `setups_put`."},
                "arguments": {"type": "object", "description": "Its input."}}),
            &["name", "arguments"],
        ),
    ]
}

/// The operations it covers under `options`, and their search index: every operation that isn't
/// a tool of its own.
struct Covered {
    ops: Vec<&'static Operation>,
    index: Index,
}

fn covered(options: &Options) -> &'static Covered {
    static ALL: OnceLock<Covered> = OnceLock::new();
    static FIRST: OnceLock<Covered> = OnceLock::new();
    let direct = direct(options);
    let once = match direct.len() == ops::CORE_FIRST {
        true => &FIRST,
        false => &ALL,
    };
    once.get_or_init(|| {
        let ops: Vec<&Operation> = (ops::all().iter())
            .filter(|op| !direct.contains(&op.name))
            .collect();
        let about = |op: &&Operation| {
            let (name, means) = (mcp::tool_name(op), meaning(op));
            format!("{name} {} {} {means}", op.area, op.summary)
        };
        let index = Index::of(ops.iter().map(about));
        Covered { ops, index }
    })
}

/// The operations that do what `input.query` says best.
pub(super) fn find(options: &Options, input: &Value) -> Value {
    let covered = covered(options);
    let query = input["query"].as_str().unwrap_or_default();
    let found = covered.index.search(query, FOUND);
    let ops = found.into_iter().map(|i| covered.ops[i]).map(
        |op| json!({"name": mcp::tool_name(op), "does": op.summary, "input": (op.input_schema)()}),
    );
    let ops: Vec<Value> = ops.collect();
    match ops.is_empty() {
        false => json!({ "operations": ops }),
        true => json!({ "operations": [], "all": names(covered) }),
    }
}

/// Words people use for what `op` does that its name doesn't have.
fn meaning(op: &Operation) -> &'static str {
    match op.name.rsplit('.').next() {
        Some("put") => "create add new change edit update save write",
        Some("get") => "read open show",
        Some("list") => "all show which",
        Some("delete") => "remove",
        Some("deploy") => "run start",
        _ => "",
    }
}

fn names(covered: &Covered) -> Vec<String> {
    covered.ops.iter().map(|op| mcp::tool_name(op)).collect()
}

/// The operation a `use_operation` call names (with its dot or without), and its arguments.
/// `None` also for arguments that aren't an object: nothing may be run or changed on a guess.
pub(super) fn called(input: &Value) -> Option<(&'static Operation, Value)> {
    let name = input["name"].as_str()?.replace('.', "_");
    Some((mcp::by_tool(&name)?, arguments(input)?))
}

/// A call's arguments: an object, or the text of one, which some models send instead.
fn arguments(input: &Value) -> Option<Value> {
    let args = match &input["arguments"] {
        Value::Null => json!({}),
        Value::String(text) => serde_json::from_str(text).ok()?,
        args => args.clone(),
    };
    args.is_object().then_some(args)
}

/// Why a call to something that doesn't exist failed.
pub(super) fn unknown(name: &str, input: &Value) -> String {
    match (name, input["name"].as_str()) {
        (USE, Some(_)) if arguments(input).is_none() => "arguments must be a JSON object".into(),
        (USE, Some(op)) => format!("there is no operation {op:?}; use find_operations"),
        _ => format!("there is no tool {name:?}"),
    }
}

/// What `op` needs before it runs on `args`. An edit that can show its change first is asked to,
/// which changes nothing; the person then decides on exactly that change.
pub(super) async fn needs(ctx: &OpCtx<'_>, op: &'static Operation, args: Value) -> Needs {
    match op.access {
        Access::Read => Needs::Nothing,
        Access::Spend => spending(ctx, op, args).await,
        Access::Delete => match still_used(ctx, op, &args).await {
            Some(why) => Needs::Refused(why),
            None => yes("delete", None, alone(args)),
        },
        Access::Edit if !previews(op) => yes("edit", None, args),
        Access::Edit if !LOCAL.contains(&op.name) => yes("edit", None, args),
        Access::Edit if PLAIN.contains(&op.name) && !asks_first(ctx).await => Needs::Nothing,
        Access::Edit => match preview(ctx, op, &args).await {
            Err(why) => Needs::Refused(why),
            Ok(shown) => previewed(args, &shown),
        },
    }
}

/// What the person is asked about an edit that showed what it would do: the items it adds, a
/// line each, else its change.
fn previewed(args: Value, shown: &Value) -> Needs {
    let facts = shown["items"]
        .as_array()
        .map(|items| items.iter().map(adds).collect());
    let (diff, facts) = match facts {
        Some(facts) => (None, facts),
        None => (Some(diff_of(shown)), vec![]),
    };
    Needs::Yes(Proposal {
        access: "edit",
        diff,
        stakes: Stakes {
            facts,
            files: vec![],
        },
        input: agreed(args, shown),
        sends: None,
    })
}

/// A line on an item an edit adds.
fn adds(item: &Value) -> String {
    let text = |key: &str| item[key].as_str().unwrap_or_default().to_string();
    format!("Adds {} {} ({})", text("kind"), text("id"), text("label"))
}

fn yes(access: &'static str, diff: Option<String>, input: Value) -> Needs {
    Needs::Yes(Proposal {
        access,
        diff,
        stakes: Stakes::default(),
        input,
        sends: None,
    })
}

/// Asks about a call that spends money, with what it would use.
async fn spending(ctx: &OpCtx<'_>, op: &'static Operation, input: Value) -> Needs {
    match stakes::of(ctx, op.name, &input).await {
        Err(why) => Needs::Refused(why),
        Ok(stakes) => Needs::Yes(Proposal {
            access: "spend",
            diff: None,
            stakes,
            input,
            sends: None,
        }),
    }
}

/// The input that makes the change that was `shown`: confirmed, and pinned to what the preview
/// was pinned to (the delete a restore takes back), so a later one can't take its place.
fn agreed(mut args: Value, shown: &Value) -> Value {
    if let Some(map) = args.as_object_mut() {
        map.insert("confirm".into(), json!(true));
        if let Some(trash) = shown.get("trash") {
            map.insert("trash".into(), trash.clone());
        }
    }
    args
}

/// The change a preview shows: its diff, else all it says.
fn diff_of(shown: &Value) -> String {
    match shown["diff"].as_str() {
        Some(diff) => diff.to_string(),
        None => serde_json::to_string_pretty(shown).unwrap_or_default(),
    }
}

/// Why an item can't be deleted yet, so that the person isn't asked about a delete that would fail.
async fn still_used(ctx: &OpCtx<'_>, op: &'static Operation, args: &Value) -> Option<String> {
    match delete_ops::used_by(ctx, op, args).await {
        Err(e) => Some(e.message().to_string()),
        Ok(users) if users.is_empty() => None,
        Ok(users) => Some(format!(
            "It is still used by: {}. Here each item is deleted by itself, and each delete is \
             shown to the person. If they asked for these to go too, delete them first; \
             otherwise tell them what uses it.",
            users.join(", ")
        )),
    }
}

/// A delete of the item alone: what else uses it is never deleted with it from a chat. Refused
/// by the operation while something does, which the model is told.
fn alone(mut args: Value) -> Value {
    if let Some(map) = args.as_object_mut() {
        for chosen in ["cascade", "expect"] {
            map.remove(chosen);
        }
        map.insert("confirm".into(), json!(true));
    }
    args
}

/// True for an operation that shows what it would change until it is sent `confirm: true`.
fn previews(op: &Operation) -> bool {
    (op.input_schema)()["properties"].get("confirm").is_some()
}

/// Whether the project shows a change before it makes it; another has said to make it at once.
/// A project that can't be read is treated as one that asks.
async fn asks_first(ctx: &OpCtx<'_>) -> bool {
    let project = ctx.project.current().await;
    project.map_or(true, |p| p.config.permissions.edit == EditPolicy::DiffFirst)
}

/// What `op` says it would change, or why it can't. Nothing is written, whatever the project
/// says about edits.
async fn preview(ctx: &OpCtx<'_>, op: &'static Operation, args: &Value) -> Result<Value, String> {
    let ctx = &OpCtx {
        project: ctx.project.clone(),
        app: ctx.app,
        caller: ctx.caller.clone(),
        blind: ctx.blind,
        preview: true,
        agreed: None,
    };
    let mut args = args.clone();
    args["confirm"] = json!(false);
    let shown = (op.run)(ctx, op, args).await;
    shown.map_err(|e| e.message().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operations_are_found_by_what_they_do() {
        let first_only = Options {
            core: false,
            ..Options::default()
        };
        for (query, want) in [
            ("change an agent setup", "setups_put"),
            ("delete a scenario", "scenarios_delete"),
            ("import worlds from a git repository", "project_import_git"),
        ] {
            let found = find(&first_only, &json!({ "query": query })).to_string();
            assert!(found.contains(want), "{query}: {found:.300}");
        }
        let found = find(&Options::default(), &json!({"query": "delete a scenario"}));
        assert!(found.to_string().contains("scenarios_delete"));
        let all = find(&Options::default(), &json!({"query": "zzz"}))["all"].clone();
        let all = all.as_array().unwrap();
        assert!(all.len() > 20 && !all.contains(&json!("setups_put")));
    }

    /// The example's card lists what it adds, one line each.
    #[test]
    fn a_previewed_example_lists_its_items() {
        let shown = json!({"proposed": true, "items": [
            {"kind": "world", "id": "order-desk", "label": "Order desk"}]});
        let Needs::Yes(asked) = previewed(json!({}), &shown) else {
            panic!("an edit that previewed asks");
        };
        assert_eq!(asked.stakes.facts, ["Adds world order-desk (Order desk)"]);
        assert_eq!(asked.diff, None);
        assert_eq!(asked.input["confirm"], true);
    }

    #[test]
    fn a_name_is_taken_with_its_dot_or_without() {
        for name in ["setups.put", "setups_put"] {
            let (op, args) = called(&json!({ "name": name })).unwrap();
            assert_eq!((op.name, args), ("setups.put", json!({})));
        }
        assert!(called(&json!({"name": "nope"})).is_none());
    }

    /// A restore takes back the delete that was shown, even if another came after it.
    #[test]
    fn an_edit_is_pinned_to_what_was_shown() {
        let shown = json!({"proposed": true, "trash": "t1", "files": ["a"]});
        assert_eq!(
            agreed(json!({"id": "x"}), &shown),
            json!({"id": "x", "confirm": true, "trash": "t1"})
        );
        assert!(diff_of(&shown).contains("files"));
        assert_eq!(diff_of(&json!({"diff": "+a"})), "+a");
    }

    /// Text in a run could ask for these. None may run because edits are let through, and none
    /// may reach an address before a yes.
    #[test]
    fn code_and_permissions_are_never_let_through() {
        for name in [
            "runtimes.install",
            "runtimes.check",
            "project.import",
            "project.import_git",
            "project.update",
            "project.example",
        ] {
            assert!(ops::find(name).is_some(), "no operation {name}");
            assert!(!PLAIN.contains(&name), "{name}");
        }
        for name in ["runtimes.install", "project.import_git", "project.import"] {
            assert!(!LOCAL.contains(&name), "{name}");
        }
        for name in PLAIN.iter().chain(&LOCAL) {
            let op = ops::find(name).unwrap_or_else(|| panic!("no operation {name}"));
            assert!(op.access == Access::Edit && previews(op), "{name}");
        }
    }

    #[test]
    fn arguments_are_an_object_or_nothing_runs() {
        let of = |args: Value| called(&json!({"name": "setups.put", "arguments": args}));
        assert_eq!(of(json!("{\"id\": \"x\"}")).unwrap().1, json!({"id": "x"}));
        for bad in [json!([1]), json!("not json"), json!("[1]"), json!(3)] {
            assert!(of(bad.clone()).is_none(), "{bad}");
            let why = unknown(USE, &json!({"name": "setups.put", "arguments": bad}));
            assert!(why.contains("JSON object"), "{why}");
        }
    }

    /// A chat never deletes more than the item it names.
    #[test]
    fn a_delete_takes_nothing_else_along() {
        let args = alone(json!({"id": "x", "cascade": true, "expect": []}));
        assert_eq!(args, json!({"id": "x", "confirm": true}));
    }
}
