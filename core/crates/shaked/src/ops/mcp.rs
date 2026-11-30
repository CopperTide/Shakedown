//! The control MCP server: every registry operation as a tool, or only the core ones
//! ([`super::CORE`]), and the assistant's skills as prompts. Served at `POST /mcp` for agents
//! with an API token, and over stdio by `shaked mcp` for agents on this machine.

use std::sync::Arc;

use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{all, http::row, Access, OpCtx, Operation, CORE};
use crate::{
    app::AppState,
    assistant::kit::Kit,
    auth::{Caller, CallerKind, Who},
    jsonrpc::{ok, rpc_error, tool_result},
};

/// Which operations a server offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Offered {
    /// Every operation.
    #[default]
    All,
    /// Only the core operations, for an agent that needs a short list.
    Core,
}

impl Offered {
    fn has(self, op: &Operation) -> bool {
        self == Offered::All || CORE.contains(&op.name)
    }

    /// The operations offered, in the registry's order or, for the core, in [`CORE`]'s.
    fn ops(self) -> Vec<&'static Operation> {
        match self {
            Offered::All => all().iter().collect(),
            Offered::Core => CORE.iter().filter_map(|name| super::find(name)).collect(),
        }
    }
}

/// What `POST /mcp` takes in its query: `?tools=core`.
#[derive(Debug, Default, Deserialize)]
pub struct ToolsQuery {
    #[serde(default)]
    tools: Offered,
}

/// The MCP protocol version this server speaks.
pub const PROTOCOL: &str = "2025-06-18";

/// JSON-RPC: unknown tool or bad arguments.
const INVALID_PARAMS: i64 = -32602;
/// JSON-RPC (server range): the caller may not call this tool.
const NOT_ALLOWED: i64 = -32001;

/// Who is calling: the person at this machine over stdio, or an authenticated HTTP caller.
pub enum Asker<'a> {
    /// `shaked mcp`: the process runs as the person at this machine.
    Local,
    /// An HTTP caller, checked per tool call like an API request.
    Caller(&'a Caller),
}

/// `POST /mcp`, and `POST /mcp?tools=core` for the core operations only.
pub async fn serve(
    State(state): State<Arc<AppState>>,
    Who(caller): Who,
    Query(asked): Query<ToolsQuery>,
    Json(req): Json<Value>,
) -> Response {
    let ctx = OpCtx::as_caller(&state, caller.clone());
    match handle(&ctx, &Asker::Caller(&caller), asked.tools, &req).await {
        Some(reply) => Json(reply).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

/// The reply to one JSON-RPC message; `None` for a notification.
pub async fn handle(
    ctx: &OpCtx<'_>,
    asker: &Asker<'_>,
    offered: Offered,
    req: &Value,
) -> Option<Value> {
    let id = req.get("id").cloned()?;
    let params = req.get("params").cloned().unwrap_or(Value::Null);
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let done = match method {
        "initialize" => Ok(initialize()),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools(offered) })),
        "tools/call" => call(ctx, asker, offered, &params).await,
        "prompts/list" => Ok(prompts(&kit(ctx, asker).await)),
        "prompts/get" => prompt(&kit(ctx, asker).await, &params),
        other => Err((-32601, format!("unknown method {other}"))),
    };
    Some(match done {
        Ok(result) => ok(id, result),
        Err((code, message)) => rpc_error(id, code, &message),
    })
}

fn initialize() -> Value {
    json!({
        "protocolVersion": PROTOCOL,
        "capabilities": { "tools": {}, "prompts": {} },
        "serverInfo": { "name": "shakedown", "version": env!("CARGO_PKG_VERSION") },
    })
}

/// The skills a caller may read: a project's own are for a person (on this machine, or over
/// HTTP without a token); anyone else gets the built-in ones.
async fn kit(ctx: &OpCtx<'_>, asker: &Asker<'_>) -> Kit {
    match asker {
        Asker::Caller(c) if c.kind != CallerKind::Person => Kit::built_in().clone(),
        _ => Kit::of(&ctx.project).await,
    }
}

/// Each skill as a prompt with no arguments.
fn prompts(kit: &Kit) -> Value {
    let one =
        |s: &crate::assistant::kit::Doc| json!({"name": s.name, "description": s.description});
    json!({ "prompts": kit.skills.iter().map(one).collect::<Vec<_>>() })
}

/// A skill's text, as a message from the user.
fn prompt(kit: &Kit, params: &Value) -> Result<Value, (i64, String)> {
    let name = params["name"].as_str().unwrap_or_default();
    let skill = kit.skill(name).ok_or_else(|| {
        let names: Vec<&str> = kit.skills.iter().map(|s| s.name.as_str()).collect();
        let why = format!("no prompt named {name:?}; there are: {}", names.join(", "));
        (INVALID_PARAMS, why)
    })?;
    Ok(json!({
        "description": skill.description,
        "messages": [{"role": "user", "content": {"type": "text", "text": skill.given()}}],
    }))
}

/// An operation's tool name: MCP clients reject dots, so `scenarios.put` is `scenarios_put`.
pub fn tool_name(op: &Operation) -> String {
    op.name.replace('.', "_")
}

/// The operation whose tool name is `name`.
pub fn by_tool(name: &str) -> Option<&'static Operation> {
    all().iter().find(|op| tool_name(op) == name)
}

fn tools(offered: Offered) -> Vec<Value> {
    (offered.ops().into_iter())
        .map(|op| {
            json!({
                "name": tool_name(op),
                "description": op.summary,
                "inputSchema": (op.input_schema)(),
                "annotations": { "readOnlyHint": op.access == Access::Read },
            })
        })
        .collect()
}

async fn call(
    ctx: &OpCtx<'_>,
    asker: &Asker<'_>,
    offered: Offered,
    params: &Value,
) -> Result<Value, (i64, String)> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let op = by_tool(name).filter(|op| offered.has(op));
    let op = op.ok_or_else(|| (INVALID_PARAMS, format!("no tool named {name}")))?;
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    allowed(ctx, asker, op, &args)
        .await
        .map_err(|m| (NOT_ALLOWED, m))?;
    let res = (op.run)(ctx, op, args).await.map_err(|e| e.message);
    Ok(tool_result(res))
}

/// Checks an HTTP caller exactly as the operation's HTTP route would be checked.
pub(crate) async fn allowed(
    ctx: &OpCtx<'_>,
    asker: &Asker<'_>,
    op: &Operation,
    args: &Value,
) -> Result<(), String> {
    let Asker::Caller(caller) = asker else {
        return Ok(());
    };
    let app = ctx.app.ok_or("this server cannot check callers")?;
    let id = args.get("id").and_then(Value::as_str).unwrap_or_default();
    crate::api::routes::ask(app, caller, &row(op), id)
        .await
        .map_err(|e| e.message().to_string())
}
