//! Searching and reading Shakedown's documentation ([`crate::library`]).

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{input, number, schema, Access, OpCtx, OpError, OpFn, OpFuture, Operation};
use crate::library::{Library, MAX_LINES};
use crate::text::cut;

/// How many sections a search gives unless it asks for another number, and the most it may.
const HITS: i64 = 5;
const MAX_HITS: i64 = 12;
/// How much of each section a search shows.
const MAX_SECTION: usize = 3_000;

pub(super) fn ops() -> Vec<Operation> {
    let op = |name, summary, path, input_schema, run| Operation {
        name,
        area: "Docs",
        summary,
        access: Access::Read,
        method: "GET",
        path,
        target: None,
        input_schema,
        run,
    };
    vec![
        op("docs.search", "Searches Shakedown's documentation (building worlds, connecting agents, model providers, the API, the protocol, example worlds). Gives the best sections with their file and lines, to cite",
            "/api/docs/search", schema::<SearchInput>, search as OpFn),
        op("docs.read", "Reads lines of a documentation file that a search named, when a section alone isn't enough",
            "/api/docs/read", schema::<ReadInput>, read),
    ]
}

/// What to look for.
#[derive(Deserialize, JsonSchema)]
struct SearchInput {
    /// Words the answer would use, such as "add a model provider key".
    query: String,
    /// How many sections, from 1 to 12 (5 when missing).
    #[serde(default, deserialize_with = "number")]
    #[schemars(with = "Option<i64>")]
    limit: Option<i64>,
}

/// Which lines to read.
#[derive(Deserialize, JsonSchema)]
struct ReadInput {
    /// The file as a search named it, such as `shakedown/docs/agents.md`.
    file: String,
    /// The first line (1 when missing).
    #[serde(default, deserialize_with = "number")]
    #[schemars(with = "Option<i64>")]
    from: Option<i64>,
    /// How many lines, at most 250.
    #[serde(default, deserialize_with = "number")]
    #[schemars(with = "Option<i64>")]
    lines: Option<i64>,
}

fn search<'a>(_: &'a OpCtx<'a>, _: &'static Operation, value: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let i: SearchInput = input(value)?;
        let limit = i.limit.unwrap_or(HITS).clamp(1, MAX_HITS) as usize;
        let mut hits = library().await?.search(&i.query, limit);
        for hit in &mut hits {
            hit.text = cut(&hit.text, MAX_SECTION);
        }
        Ok(json!({ "sections": hits }))
    })
}

fn read<'a>(_: &'a OpCtx<'a>, _: &'static Operation, value: Value) -> OpFuture<'a> {
    Box::pin(async move {
        let i: ReadInput = input(value)?;
        let from = i.from.unwrap_or(1).max(1) as usize;
        let count = i.lines.unwrap_or(MAX_LINES as i64).max(1) as usize;
        let excerpt = library().await?.read(&i.file, from, count);
        let excerpt = excerpt.ok_or_else(|| OpError::missing("documentation file", &i.file))?;
        Ok(json!(excerpt))
    })
}

/// The library; its first use reads files, so it is done off the async threads.
pub(crate) async fn library() -> Result<&'static Library, OpError> {
    let read = tokio::task::spawn_blocking(Library::shared).await;
    read.map_err(|e| OpError::internal(e.into()))
}
