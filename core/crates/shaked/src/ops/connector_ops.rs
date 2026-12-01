//! Discovery sends a caller-owned credential to an explicit endpoint: an Edit, not an implicit Read.
use super::{input, schema, Access, OpCtx, OpFuture, Operation};
use crate::connectors::{self, Request};
use serde_json::Value;

pub(super) fn ops() -> Vec<Operation> {
    vec![Operation { name: "connectors.discover", area: "Connectors",
        summary: "Connects to an OpenAPI or MCP endpoint with an optional owned custom key and lists advertised operations without executing them",
        access: Access::Edit, method: "POST", path: "/api/connectors/discover", target: None,
        input_schema: schema::<Request>, run: discover }]
}

fn discover<'a>(ctx: &'a OpCtx<'a>, _: &'static Operation, value: Value) -> OpFuture<'a> {
    Box::pin(async move {
        connectors::discover(
            ctx.app("discovering connector capabilities")?,
            &ctx.caller,
            input(value)?,
        )
        .await
    })
}
