//! The project itself: its status, and creating one.

use std::ops::ControlFlow;

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};
use shakedown_project::format::{parse, to_yaml, Kind, ProjectFile};
use shakedown_project::Project;

use super::{as_yaml, flag, input, schema, view, Access, OpCtx, OpError, OpFuture, Operation};

pub(super) fn ops() -> Vec<Operation> {
    vec![
        project_op("project.status", Access::Read, "GET", schema::<NoInput>, status,
            "The project's name, settings, how many of each item it holds, and any problems in its files"),
        project_op("project.init", Access::Edit, "POST", schema::<InitInput>, init,
            "Creates a project in the configured folder"),
        project_op("project.update", Access::Edit, "PUT", schema::<UpdateSchema>, update,
            "Changes the project's settings: its name, the assistant's model and what agents may do without asking"),
    ]
}

/// An operation on the project itself, at `/api/project`.
fn project_op(
    name: &'static str,
    access: Access,
    method: &'static str,
    input_schema: fn() -> Value,
    run: super::OpFn,
    summary: &'static str,
) -> Operation {
    Operation {
        name,
        area: "Project",
        summary,
        access,
        method,
        path: "/api/project",
        target: None,
        input_schema,
        run,
    }
}

/// What `project.update` takes.
#[derive(Deserialize)]
struct UpdateInput {
    body: Value,
    revision: Option<i64>,
    #[serde(default, deserialize_with = "flag")]
    confirm: bool,
}

/// The schema of `project.update`'s input, with the body typed as the project file.
#[derive(JsonSchema)]
#[allow(dead_code)]
struct UpdateSchema {
    /// The whole project file.
    body: shakedown_project::format::ProjectFile,
    /// Revision returned by project.status for a typed home.
    revision: Option<i64>,
    /// Write now, without showing a diff first.
    confirm: Option<bool>,
}

/// No input.
#[derive(Deserialize, JsonSchema)]
pub(super) struct NoInput {}

/// What `project.init` takes.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct InitInput {
    /// The project's name.
    name: String,
    /// Track the folder with git.
    #[serde(default)]
    git: bool,
}

/// The project's status; with none open, the 409 also says whether a project made here is a
/// folder on disk (`folder`), which git tracking needs.
fn status<'a>(ctx: &'a OpCtx<'a>, _: &'static Operation, _: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let folder = ctx.project.root().is_some();
        match ctx.project.current().await {
            Ok(project) => Ok(status_of(&project)),
            Err(e) => Err(OpError::from(e).with("folder", json!(folder))),
        }
    })
}

fn init<'a>(ctx: &'a OpCtx<'a>, _: &'static Operation, value: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let InitInput { name, git } = input(value)?;
        let project = ctx.project.init(&name, git).await??;
        Ok(status_of(&project))
    })
}

fn update<'a>(ctx: &'a OpCtx<'a>, _: &'static Operation, value: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let UpdateInput {
            body,
            confirm,
            revision,
        } = input(value)?;
        let config: ProjectFile = parse("shakedown.yaml", &as_yaml(&body)?)?;
        let project = ctx.project.current().await?;
        let (old, new) = (to_yaml(&project.config)?, to_yaml(&config)?);
        let shown = ctx.diff_first(&project, (&old, &new), confirm)?;
        if let ControlFlow::Break(proposal) = shown {
            return Ok(proposal);
        }
        let as_seen = |p: &Project| to_yaml(&p.config).is_ok_and(|now| now == old);
        ctx.change_seen(as_seen, |p| update_at(p, config, revision))
            .await?;
        Ok(status_of(&ctx.project.current().await?))
    })
}

fn status_of(project: &Project) -> Value {
    let count = |kind: Kind| project.list(kind).len();
    let problems: Vec<Value> = project.problems.iter().map(view::problem).collect();
    let mut out = json!({
        "name": project.config.name,
        "counts": {
            "worlds": count(Kind::World),
            "scenarios": count(Kind::Scenario),
            "setups": count(Kind::Setup),
            "experiments": count(Kind::Experiment),
        },
        "problems": problems,
        "settings": project.config,
        "root": project.root().map(|r| r.display().to_string()),
        "imports": project.root().map(crate::git_import::listed).unwrap_or_default(),
    });
    if let Some(revision) = project.project_revision() {
        out["revision"] = json!(revision);
    }
    out
}

fn update_at(
    project: &mut Project,
    config: ProjectFile,
    revision: Option<i64>,
) -> Result<(), shakedown_project::ProjectError> {
    if let Some(based_on) =
        revision.filter(|r| project.project_revision().is_some_and(|now| now != *r))
    {
        return Err(shakedown_project::ProjectError::Changed {
            kind: "project",
            id: config.name,
            based_on,
            current: project.project_revision(),
        });
    }
    project.set_config(config)
}
