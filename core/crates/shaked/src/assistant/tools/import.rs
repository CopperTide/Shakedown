//! Importing from git installs and runs the repo's code, so a yes to it must be for what the
//! person could see: the plan of one commit. A branch can move after its plan was shown, and a
//! commit's content can't. So a confirmed import is refused, without asking, unless it names the
//! full commit of the plan this conversation showed. The import then takes exactly that commit
//! (`git_import::fetch`).

use serde_json::{json, Value};

use crate::{
    assistant::session::{Planned, Session},
    git_import::default_id,
    ops::Operation,
};

const IMPORT: &str = "project.import_git";

/// What a confirmed import without a plan is told.
const NO_PLAN: &str = "Nothing was imported, and the person wasn't asked: they must see the plan \
first. Call project_import_git with the same `url` and `id`, without `confirm`. Its plan names the \
full commit in `commit`. Show the person the plan. Then make the call again with `confirm: true` and \
that full commit as `ref`.";

/// What names an import: its URL and its id, which is the repo's name unless one is given.
fn named(args: &Value) -> Option<(&str, String)> {
    let url = args["url"].as_str()?;
    let id = args["id"].as_str();
    Some((url, id.map_or_else(|| default_id(url), String::from)))
}

/// Why `op` with `args` can't be asked about, if it is an import confirmed for anything but the
/// commit its plan named: what to call instead. An input without a URL fails by itself.
pub(super) fn refused(session: &Session, op: &Operation, args: &Value) -> Option<String> {
    if op.name != IMPORT || args["confirm"] != true {
        return None;
    }
    let (url, id) = named(args)?;
    let Some(commit) = session.planned_commit(url, &id) else {
        return Some(NO_PLAN.into());
    };
    if args["ref"] == commit.as_str() {
        return None;
    }
    let input = json!({"url": url, "id": id, "ref": commit, "confirm": true});
    Some(format!(
        "Nothing was imported, and the person wasn't asked: a yes is for the full commit that the \
         last plan of this import named. To import that commit, call project_import_git with \
         {input}. For another one, first call it without `confirm` and with that `ref`, to get \
         its plan."
    ))
}

/// Keeps the plan that `op` answered, if it answered one, so its commit can be confirmed.
pub(super) fn keep_plan(session: &Session, op: &Operation, args: &Value, answer: &Value) {
    let commit = answer["commit"].as_str();
    if let (IMPORT, Value::Bool(true), Some(commit), Some((url, id))) =
        (op.name, &answer["proposed"], commit, named(args))
    {
        session.plan_import(Planned {
            url: url.into(),
            id,
            commit: commit.into(),
        });
    }
}
