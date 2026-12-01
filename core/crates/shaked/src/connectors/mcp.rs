//! MCP 2025 Streamable HTTP discovery, including SSE responses and paginated tool lists.
use super::http::{self, Client};
use crate::ops::OpError;
use reqwest::header::{HeaderMap, HeaderValue};
use serde_json::{json, Value};

const VERSION: &str = "2025-11-25";

pub(super) async fn discover(client: &Client, token: Option<&str>) -> Result<Vec<Value>, OpError> {
    let mut headers = HeaderMap::new();
    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":VERSION,"capabilities":{},"clientInfo":{"name":"CopperTide discovery","version":"1"}}});
    let response = client.rpc(token, headers.clone(), &init).await?;
    if let Some(session) = response.headers().get("mcp-session-id") {
        headers.insert("mcp-session-id", session.clone());
    }
    let initialized = answer(response, 1).await?;
    let version = initialized["protocolVersion"].as_str().unwrap_or("");
    if ![VERSION, "2025-06-18", "2025-03-26"].contains(&version) {
        return Err(OpError::bad_request(
            "This MCP endpoint does not support a 2025 Streamable HTTP protocol version.",
        ));
    }
    headers.insert(
        "mcp-protocol-version",
        HeaderValue::from_str(version).expect("validated protocol version"),
    );
    client
        .rpc(
            token,
            headers.clone(),
            &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        )
        .await?;
    list(client, token, headers).await
}

async fn list(
    client: &Client,
    token: Option<&str>,
    headers: HeaderMap,
) -> Result<Vec<Value>, OpError> {
    let mut tools = vec![];
    let mut cursor = Value::Null;
    let mut seen = std::collections::HashSet::new();
    let mut size = 0;
    for id in 2..52 {
        let page = page(client, token, &headers, &cursor, id).await?;
        size += page.to_string().len();
        if size > http::LIMIT {
            return Err(OpError::bad_request("Tool catalog exceeds 2 MB."));
        }
        tools.extend(tools_of(&page)?);
        cursor = page["nextCursor"].clone();
        if cursor.is_null() {
            return Ok(tools);
        }
        let next = cursor
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| OpError::bad_request("MCP returned an invalid cursor."))?;
        if !seen.insert(next.to_owned()) {
            return Err(OpError::bad_request("MCP repeated its pagination cursor."));
        }
    }
    Err(OpError::bad_request("Tool catalog exceeds 50 pages."))
}

async fn page(
    client: &Client,
    token: Option<&str>,
    headers: &HeaderMap,
    cursor: &Value,
    id: i32,
) -> Result<Value, OpError> {
    let params = if cursor.is_null() {
        json!({})
    } else {
        json!({"cursor":cursor})
    };
    let request = json!({"jsonrpc":"2.0","id":id,"method":"tools/list","params":params});
    answer(client.rpc(token, headers.clone(), &request).await?, id).await
}

fn tools_of(page: &Value) -> Result<Vec<Value>, OpError> {
    let mut tools = vec![];
    for tool in page["tools"]
        .as_array()
        .ok_or_else(|| OpError::bad_request("MCP response has no tools list."))?
    {
        let name = tool["name"]
            .as_str()
            .filter(|n| !n.is_empty())
            .ok_or_else(|| OpError::bad_request("MCP tool has no name."))?;
        if !tool["inputSchema"].is_object() {
            return Err(OpError::bad_request("MCP tool has no input schema."));
        }
        tools.push(json!({"name":name,"description":tool["description"].as_str().unwrap_or(""),"schema":tool["inputSchema"]}));
    }
    Ok(tools)
}

pub(super) fn rpc_result(value: Value, id: i32) -> Result<Value, OpError> {
    if value["id"] != id || value["jsonrpc"] != "2.0" {
        return Err(OpError::bad_request(
            "MCP response ID or version did not match.",
        ));
    }
    if value.get("error").is_some() {
        return Err(OpError::bad_request(
            "MCP rejected discovery; check endpoint permissions and protocol support.",
        ));
    }
    value
        .get("result")
        .filter(|v| v.is_object())
        .cloned()
        .ok_or_else(|| OpError::bad_request("MCP response has no result."))
}

async fn answer(mut response: reqwest::Response, id: i32) -> Result<Value, OpError> {
    let sse = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/event-stream"));
    if !sse {
        let value = serde_json::from_slice(&http::body(response).await?)
            .map_err(|_| OpError::bad_request("MCP response is not JSON."))?;
        return rpc_result(value, id);
    }
    let mut bytes = vec![];
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| OpError::bad_request("MCP stream could not be read."))?
    {
        if bytes.len() + chunk.len() > http::LIMIT {
            return Err(OpError::bad_request("MCP response exceeds 2 MB."));
        }
        bytes.extend_from_slice(&chunk);
        if let Some(value) = sse_result(&bytes, id) {
            return rpc_result(value, id);
        }
    }
    Err(OpError::bad_request(
        "MCP stream ended without a matching response.",
    ))
}

pub(super) fn sse_result(bytes: &[u8], id: i32) -> Option<Value> {
    let text = std::str::from_utf8(bytes).ok()?.replace("\r\n", "\n");
    let mut frames = text.split("\n\n").collect::<Vec<_>>();
    frames.pop(); // Only completed events; chunks can split anywhere, including UTF-8.
    frames.into_iter().find_map(|frame| {
        let data = frame
            .lines()
            .filter_map(|line| {
                line.strip_prefix("data:")
                    .map(|s| s.strip_prefix(' ').unwrap_or(s))
            })
            .collect::<Vec<_>>()
            .join("\n");
        let value: Value = serde_json::from_str(&data).ok()?;
        (value["id"] == id).then_some(value)
    })
}
