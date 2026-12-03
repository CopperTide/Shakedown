//! `examples.list` and `examples.add`: example projects shipped beside shaked, added to
//! the project when someone asks. `SHAKEDOWN_EXAMPLES` names their project folders, or folders
//! holding project folders (hosted ships CopperTide/ops-desks in one); an example's id is its
//! folder's name. Adding one writes its
//! worlds, scenarios, setups and experiments as one change ([`Project::import_files`]); its
//! packages must be installed here already. A world whose package this shaked doesn't list is left
//! out, with the scenarios and experiments on it and the setups only they use. Where runs go to
//! sandboxes, which can't take a world's data files yet, each world's data marks and files are left
//! out too: its runs start from the data its package brings. Without `confirm` it answers what it
//! would write; it never overwrites an item (a taken id is 409).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use axum::http::StatusCode;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};
use shakedown_project::export::{Action, ImportPlan};
use shakedown_project::format::{to_yaml, ExperimentFile, Kind, ScenarioFile, WorldFile};
use shakedown_project::store::Files;
use shakedown_project::{item_file, kind_name, Id, Project};

use super::{flag, input, schema, Access, OpCtx, OpError, OpFuture, Operation};
use crate::app::AppState;

#[cfg(test)]
mod tests;

/// An example's own settings and ignore file: never added (the project keeps its own).
const PROJECT_FILES: [&str; 2] = ["shakedown.yaml", ".gitignore"];

pub(super) fn ops() -> Vec<Operation> {
    let list = Operation {
        name: "examples.list",
        area: "Project",
        summary: "Lists the example projects shipped with this shaked and the worlds each would add",
        access: Access::Read,
        method: "GET",
        path: "/api/project/examples",
        target: None,
        input_schema: schema::<super::project_ops::NoInput>,
        run: list,
    };
    let add = Operation {
        name: "examples.add",
        area: "Project",
        summary: "Adds a shipped example project's worlds, scenarios, setups and experiments; shows what it would write first",
        access: Access::Edit,
        method: "POST",
        path: "/api/project/examples",
        target: None,
        input_schema: schema::<AddInput>,
        run: add,
    };
    vec![list, add]
}

/// What `examples.add` takes.
#[derive(Deserialize, JsonSchema)]
struct AddInput {
    /// The example's id, from `examples.list`.
    id: String,
    /// Write now; without it, nothing is written and what would be is answered.
    #[serde(default, deserialize_with = "flag")]
    #[schemars(with = "bool")]
    confirm: bool,
}

/// What this shaked can run of a shipped example: which packages it lists, and whether a world's
/// data files reach its runs.
pub(crate) struct Here<'a> {
    pub listed: &'a (dyn Fn(&str) -> bool + Sync),
    pub keeps_data: bool,
}

/// The shipped examples: each folder of `SHAKEDOWN_EXAMPLES` that opens as a project, by id.
fn shipped() -> Vec<(String, Project)> {
    (examples_from_env().iter())
        .filter_map(|dir| Some((folder_id(dir)?, Project::open(dir).ok()?)))
        .collect()
}

fn folder_id(dir: &Path) -> Option<String> {
    Some(dir.file_name()?.to_string_lossy().into_owned())
}

fn here(app: &AppState) -> (impl Fn(&str) -> bool + Sync + '_, bool) {
    let listed = |p: &str| app.hub.registry().get(p).is_some();
    (listed, !app.store.layer().policy().serves_others)
}

fn list<'a>(ctx: &'a OpCtx<'a>, _: &'static Operation, _: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let app = ctx.app("listing examples")?;
        let (listed, keeps_data) = here(app);
        let here = Here { listed: &listed, keeps_data };
        let examples: Vec<Value> = (shipped().iter())
            .map(|(id, p)| json!({"id": id, "name": p.config.name, "worlds": kept(p, &here).worlds}))
            .collect();
        Ok(json!({ "examples": examples }))
    })
}

fn add<'a>(ctx: &'a OpCtx<'a>, _: &'static Operation, value: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let AddInput { id, confirm } = input(value)?;
        let app = ctx.app("adding an example")?;
        let (listed, keeps_data) = here(app);
        let here = Here { listed: &listed, keeps_data };
        let shipped = shipped();
        let (_, example) = (shipped.iter().find(|(i, _)| *i == id))
            .ok_or_else(|| OpError::new(StatusCode::NOT_FOUND, format!("no example {id} here")))?;
        let files = example_files(example, &here).map_err(|e| OpError::bad_request(e.to_string()))?;
        let plan = checked(&ctx.project.current().await?, &files)?;
        let items = listed_items(&plan);
        if !confirm {
            return Ok(json!({ "proposed": true, "id": id, "items": items }));
        }
        ctx.project.change(|p| p.import_files(&plan)).await??;
        Ok(json!({ "written": items, "id": id }))
    })
}

/// What adding `files` to `project` does: refused when a file can't be read (422) or an item's id
/// is taken (409, nothing written).
fn checked(project: &Project, files: &Files) -> Result<ImportPlan, OpError> {
    let plan = project.plan_import(files);
    if let Some(p) = plan.problems.first() {
        let why = format!("the example has a file that can't be read: {}", p.message);
        return Err(OpError::new(StatusCode::UNPROCESSABLE_ENTITY, why));
    }
    let taken: Vec<String> = (plan.items.iter())
        .filter(|i| i.action == Action::Replaced)
        .map(|i| format!("{} {}", kind_name(i.kind), i.id))
        .collect();
    if !taken.is_empty() {
        let why = format!("already in this project: {}", taken.join(", "));
        return Err(OpError::new(StatusCode::CONFLICT, why));
    }
    // Items already there unchanged are left out of the plan: all of them means it was added.
    if plan.items.is_empty() {
        let why = "this example is in the project already".to_string();
        return Err(OpError::new(StatusCode::CONFLICT, why));
    }
    Ok(plan)
}

fn listed_items(plan: &ImportPlan) -> Vec<Value> {
    (plan.items.iter())
        .map(|i| json!({"kind": kind_name(i.kind), "id": i.id.as_str(), "label": i.body.label()}))
        .collect()
}

/// The ids of what an example brings here: its runnable worlds, and the scenarios, experiments
/// and setups left out with the others.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Kept {
    pub worlds: Vec<String>,
    pub dropped: BTreeSet<(Kind, String)>,
}

/// What of `example` runs `here`: the worlds whose package is listed (or that name none), and
/// what is left out with the others.
pub(crate) fn kept(example: &Project, here: &Here<'_>) -> Kept {
    let mut out = Kept::default();
    for item in example.list(Kind::World) {
        let package = (example.body::<WorldFile>(&item.id)).and_then(|w| w.package.clone());
        match package.is_none_or(|p| (here.listed)(&p)) {
            true => out.worlds.push(item.id.to_string()),
            false => drop_item(&mut out, Kind::World, &item.id),
        }
    }
    let gone = |out: &Kept, k: Kind, id: &str| out.dropped.contains(&(k, id.to_string()));
    for item in example.list(Kind::Scenario) {
        let s = example.body::<ScenarioFile>(&item.id);
        if s.is_some_and(|s| gone(&out, Kind::World, &s.world)) {
            drop_item(&mut out, Kind::Scenario, &item.id);
        }
    }
    drop_experiments_and_their_setups(example, &mut out);
    out
}

fn drop_item(out: &mut Kept, kind: Kind, id: &Id) {
    out.dropped.insert((kind, id.to_string()));
}

/// Leaves out the experiments on a world or scenario left out, then the setups only they use.
fn drop_experiments_and_their_setups(example: &Project, out: &mut Kept) {
    let experiments: Vec<(Id, &ExperimentFile)> = (example.list(Kind::Experiment).iter())
        .filter_map(|i| Some((i.id.clone(), example.body::<ExperimentFile>(&i.id)?)))
        .collect();
    let mut used_by_kept = BTreeSet::new();
    let mut used_by_dropped = BTreeSet::new();
    for (id, e) in &experiments {
        let on_gone = out.dropped.contains(&(Kind::World, e.world.clone()))
            || out.dropped.contains(&(Kind::Scenario, e.scenario.clone()));
        match on_gone {
            true => drop_item(out, Kind::Experiment, id),
            false => used_by_kept.extend(e.setups.iter().cloned()),
        }
        if on_gone {
            used_by_dropped.extend(e.setups.iter().cloned());
        }
    }
    for setup in used_by_dropped.difference(&used_by_kept) {
        out.dropped.insert((Kind::Setup, setup.clone()));
    }
}

/// `example`'s files as a project folder holds them, without its settings and what [`kept`]
/// leaves out; without data marks and data files where `here` doesn't keep a world's data.
pub(crate) fn example_files(example: &Project, here: &Here<'_>) -> anyhow::Result<Files> {
    let kept = kept(example, here);
    let mut files = example.export()?;
    for path in PROJECT_FILES {
        files.remove(path);
    }
    for (kind, id) in &kept.dropped {
        let path = item_file(*kind, &Id::parse(id)?);
        match kind {
            Kind::World => files.retain(|p, _| !p.starts_with(&format!("worlds/{id}/"))),
            _ => {
                files.remove(&path);
            }
        }
    }
    if !here.keeps_data {
        for id in &kept.worlds {
            without_data(example, &Id::parse(id)?, &mut files)?;
        }
    }
    Ok(files)
}

/// World `id` without its data marks, and its data files left out.
fn without_data(example: &Project, id: &Id, files: &mut Files) -> anyhow::Result<()> {
    let Some(world) = example.body::<WorldFile>(id) else {
        return Ok(());
    };
    if world.data.is_empty() {
        return Ok(());
    }
    for file in world.data.iter().filter_map(|d| d.file.as_deref()) {
        files.remove(&format!("worlds/{id}/{file}"));
    }
    let bare = WorldFile { data: vec![], ..world.clone() };
    let path = item_file(Kind::World, id);
    files.insert(path, to_yaml(&bare)?.into_bytes().into());
    Ok(())
}

/// `SHAKEDOWN_EXAMPLES`: the example project folders shipped beside shaked (none when unset).
fn examples_from_env() -> Vec<PathBuf> {
    let listed = parts::settings::var_os("SHAKEDOWN_EXAMPLES")
        .map(|v| std::env::split_paths(&v).collect::<Vec<_>>())
        .unwrap_or_default();
    listed.iter().flat_map(|d| project_folders(d)).collect()
}

/// `dir` when it is a project folder (it has `shakedown.yaml`), else the project folders in it.
pub(crate) fn project_folders(dir: &Path) -> Vec<PathBuf> {
    let is_project = |d: &Path| d.join(PROJECT_FILES[0]).is_file();
    if is_project(dir) {
        return vec![dir.to_path_buf()];
    }
    let mut found: Vec<PathBuf> = (std::fs::read_dir(dir).into_iter().flatten().flatten())
        .map(|e| e.path())
        .filter(|d| is_project(d))
        .collect();
    found.sort();
    found
}
