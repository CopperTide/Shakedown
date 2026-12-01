//! Read-only connector discovery. Never calls a business operation or stores a credential.
mod http;
mod mcp;
mod schema;
#[cfg(test)]
mod tests;

use crate::{agents::endpoint_auth, app::AppState, auth::Caller, model::AuthRef, ops::OpError};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Openapi,
    Mcp,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub url: String,
    pub protocol: Protocol,
    /// A custom key owned by the caller, used as a Bearer token. Never a raw secret.
    pub key: Option<String>,
}

pub async fn discover(app: &AppState, caller: &Caller, request: Request) -> Result<Value, OpError> {
    let policy = app.store.layer().policy();
    let client = http::Client::new(&request.url, policy)?;
    let token = match request.key.filter(|k| !k.is_empty()) {
        Some(key) => Some(
            endpoint_auth::resolve(app, caller, &AuthRef::Key(key))
                .await
                .map_err(OpError::bad_request)?,
        ),
        None => None,
    };
    let result = tokio::time::timeout(std::time::Duration::from_secs(30), async {
        match request.protocol {
            Protocol::Openapi => schema::openapi(client.openapi(token.as_deref()).await?),
            Protocol::Mcp => mcp::discover(&client, token.as_deref())
                .await
                .map(|tools| (tools, Value::Null)),
        }
    })
    .await
    .map_err(|_| OpError::bad_request("Discovery timed out; narrow the schema or retry."))??;
    Ok(
        json!({"checked_at": chrono::Utc::now(), "operations": result.0, "schema_context": result.1,
        "scope": "Advertised capabilities only; operation permissions and deployment readiness are not verified."}),
    )
}
