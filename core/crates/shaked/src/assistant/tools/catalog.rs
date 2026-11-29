//! The operations that aren't tools of their own: found by what they do, then called by name.

use std::sync::OnceLock;

use serde_json::{json, Value};
use shakedown_project::format::EditPolicy;

use super::{spec, Needs, DIRECT, FIND, USE};
use crate::{
    library::Index,
    ops::{self, mcp, Access, OpCtx, Operation},
};

/// How many operations a search gives, each with its input schema.
const FOUND: usize = 4;

pub(super) fn specs() -> Vec<Value> {
    let find = "Finds operations by what they do and gives their names and input schemas: list, read, \
create, change or delete worlds, scenarios, agent setups and experiments; deploy an experiment; import \
from git; runtimes; analytics; project settings. Use it before use_operation unless you already have the \
schema.";
    let call = "Calls an operation that find_operations gave. Whatever changes files, starts runs, spends \
money or deletes is shown to the person first, and runs only if they agree. For a change, send the whole \
new item (read it first) and don't set `confirm`.";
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

/// The operations it covers.
fn covered() -> &'static [&'static Operation] {
    static COVERED: OnceLock<Vec<&Operation>> = OnceLock::new();
    COVERED.get_or_init(|| {
        let all = ops::all().iter();
        all.filter(|op| !DIRECT.contains(&op.name)).collect()
    })
}

/// The operations that do what `input.query` says best.
pub(super) fn find(input: &Value) -> Value {
    static INDEX: OnceLock<Index> = OnceLock::new();
    let about = |op: &&Operation| {
        let (name, means) = (mcp::tool_name(op), meaning(op));
        format!("{name} {} {} {means}", op.area, op.summary)
    };
    let index = INDEX.get_or_init(|| Index::of(covered().iter().map(about)));
    let query = input["query"].as_str().unwrap_or_default();
    let found = index.search(query, FOUND);
    let ops = found.into_iter().map(|i| covered()[i]).map(
        |op| json!({"name": mcp::tool_name(op), "does": op.summary, "input": (op.input_schema)()}),
    );
    let ops: Vec<Value> = ops.collect();
    match ops.is_empty() {
        false => json!({ "operations": ops }),
        true => json!({ "operations": [], "all": names() }),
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

fn names() -> Vec<String> {
    covered().iter().map(|op| mcp::tool_name(op)).collect()
}

/// The operation a `use_operation` call names (with its dot or without), and its arguments.
pub(super) fn called(input: &Value) -> Option<(&'static Operation, Value)> {
    let name = input["name"].as_str()?.replace('.', "_");
    let args = match &input["arguments"] {
        Value::Null => json!({}),
        args => args.clone(),
    };
    Some((mcp::by_tool(&name)?, args))
}

/// Why a call to something that doesn't exist failed.
pub(super) fn unknown(name: &str, input: &Value) -> String {
    match (name, input["name"].as_str()) {
        (USE, Some(op)) => format!("there is no operation {op:?}; use find_operations"),
        _ => format!("there is no tool {name:?}"),
    }
}

/// What `op` needs before it runs on `args`. An edit that can show its change first is asked to,
/// which changes nothing; the person then decides on exactly that change.
pub(super) async fn needs(ctx: &OpCtx<'_>, op: &'static Operation, args: Value) -> Needs {
    let yes = |access, diff, input| Needs::Yes {
        access,
        diff,
        input,
    };
    match op.access {
        Access::Read => Needs::Nothing,
        Access::Spend => yes("spend", None, args),
        Access::Delete => yes("delete", None, alone(args)),
        Access::Edit if !previews(op) => yes("edit", None, args),
        Access::Edit if !asks_first(ctx).await => Needs::Nothing,
        Access::Edit => match preview(ctx, op, &args).await {
            Err(why) => Needs::Refused(why),
            Ok(shown) => yes("edit", Some(diff_of(&shown)), agreed(args, &shown)),
        },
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

/// What `op` says it would change, or why it can't. Only for a project that [`asks_first`]: any
/// other would make the change.
async fn preview(ctx: &OpCtx<'_>, op: &'static Operation, args: &Value) -> Result<Value, String> {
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
        for (query, want) in [
            ("change an agent setup", "setups_put"),
            ("delete a scenario", "scenarios_delete"),
            ("import worlds from a git repository", "project_import_git"),
        ] {
            let found = find(&json!({ "query": query })).to_string();
            assert!(found.contains(want), "{query}: {found:.300}");
        }
        assert!(
            find(&json!({"query": "zzz"}))["all"]
                .as_array()
                .unwrap()
                .len()
                > 20
        );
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

    /// A chat never deletes more than the item it names.
    #[test]
    fn a_delete_takes_nothing_else_along() {
        let args = alone(json!({"id": "x", "cascade": true, "expect": []}));
        assert_eq!(args, json!({"id": "x", "confirm": true}));
    }
}
