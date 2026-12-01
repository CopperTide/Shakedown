//! Real HTTP discovery against a local scripted service. No vendor accounts or model calls.
mod support;
use axum::{
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use shaked::vault::Vault;
use std::sync::Arc;
use support::{run, AppFx};

struct Server {
    url: String,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}
async fn server() -> Server {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let app = Router::new()
        .route("/schema", get(schema))
        .route("/mcp", post(mcp))
        .route(
            "/redirect",
            get(|| async { axum::response::Redirect::temporary("/schema") }),
        )
        .route("/huge", get(|| async { "x".repeat(2 * 1024 * 1024 + 1) }));
    let task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    Server { url, task }
}
async fn schema(headers: HeaderMap) -> Response {
    if headers.get("authorization").and_then(|h| h.to_str().ok()) != Some("Bearer fixture-secret") {
        return (StatusCode::UNAUTHORIZED, "do not echo private-account-data").into_response();
    }
    assert!(headers["accept"]
        .to_str()
        .unwrap()
        .contains("application/swagger+json"));
    Json(
        json!({"openapi":"3.0.0","paths":{"/orders":{"get":{"summary":"List orders"}}},
        "components":{"schemas":{"Order":{"type":"object"}}}}),
    )
    .into_response()
}
async fn mcp(headers: HeaderMap, Json(v): Json<Value>) -> Response {
    if v["method"] == "initialize" {
        return ([("mcp-session-id", "fixture-session")], Json(json!({"jsonrpc":"2.0","id":v["id"],"result":{"protocolVersion":"2025-11-25","capabilities":{"tools":{}}}}))).into_response();
    }
    assert_eq!(headers["mcp-session-id"], "fixture-session");
    assert_eq!(headers["mcp-protocol-version"], "2025-11-25");
    if v["method"] == "notifications/initialized" {
        return StatusCode::ACCEPTED.into_response();
    }
    assert_eq!(
        v["method"], "tools/list",
        "discovery must never call a tool"
    );
    let mut result = json!({"tools":[{"name":"list_orders","inputSchema":{"type":"object"}}]});
    if v["params"]["cursor"].is_null() {
        result["nextCursor"] = json!("second");
    } else {
        result["tools"][0]["name"] = json!("get_order");
    }
    let frame = format!(
        "data: {}\n\n",
        json!({"jsonrpc":"2.0","id":v["id"],"result":result})
    );
    ([("content-type", "text/event-stream")], frame).into_response()
}
async fn app(tag: &str) -> AppFx {
    let fx = AppFx::idle("connectors", tag).start().await;
    fx.state
        .vault
        .set(Arc::new(
            Vault::from_hex("0001020304050607080910111213141516171819202122232425262728293031")
                .unwrap(),
        ))
        .ok();
    fx
}
async fn discover(
    fx: &AppFx,
    server: &Server,
    path: &str,
    protocol: &str,
    key: Option<&str>,
) -> (u16, Value) {
    let (status, body) = fx
        .post(
            "/api/connectors/discover",
            json!({"url":format!("{}{path}",server.url),"protocol":protocol,"key":key}),
        )
        .await;
    (status, body)
}

#[test]
fn stored_token_authenticates_schema_and_never_appears_in_discovery() {
    run(async {
        let server = server().await;
        let fx = app("schema").await;
        let made = fx.post("/api/models/keys", json!({"name":"erp","kind":"custom","secret":"fixture-secret","base_url":server.url})).await;
        assert_eq!(made.0, 200);
        let (status, body) = discover(&fx, &server, "/schema", "openapi", Some("erp")).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["operations"][0]["name"], "GET /orders");
        assert_eq!(
            body["schema_context"]["components"]["schemas"]["Order"]["type"],
            "object"
        );
        assert!(!body.to_string().contains("fixture-secret"));
        let (status, body) = discover(&fx, &server, "/schema", "openapi", None).await;
        assert_eq!(status, 400);
        assert!(!body.to_string().contains("private-account-data"));
    });
}

#[test]
fn mcp_initializes_keeps_session_and_reads_all_sse_pages() {
    run(async {
        let server = server().await;
        let fx = app("mcp").await;
        let (status, body) = discover(&fx, &server, "/mcp", "mcp", None).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["operations"].as_array().unwrap().len(), 2);
        assert_eq!(body["operations"][1]["name"], "get_order");
    });
}

#[test]
fn refuses_missing_keys_redirects_and_oversized_documents() {
    run(async {
        let server = server().await;
        let fx = app("limits").await;
        for (path, key) in [
            ("/schema", Some("missing")),
            ("/redirect", None),
            ("/huge", None),
        ] {
            let (status, _) = discover(&fx, &server, path, "openapi", key).await;
            assert_eq!(status, 400);
        }
    });
}

#[test]
fn discovery_refuses_shared_keys_and_raw_secrets() {
    run(async {
        let server = server().await;
        let fx = AppFx::idle("connectors", "ownership")
            .layer(Arc::new(shaked::harness::SpyLayer::new().sharing_keys()))
            .start()
            .await;
        fx.state
            .vault
            .set(Arc::new(
                Vault::from_hex("0001020304050607080910111213141516171819202122232425262728293031")
                    .unwrap(),
            ))
            .ok();
        let made = fx.post("/api/models/keys", json!({"name":"shared","kind":"custom","secret":"fixture-secret","base_url":server.url})).await;
        assert_eq!(made.0, 200);
        let (status, body) = discover(&fx, &server, "/schema", "openapi", Some("shared")).await;
        assert_eq!(status, 400);
        assert!(body["error"].as_str().unwrap().contains("shared"));
        let result = fx
            .post(
                "/api/connectors/discover",
                json!({"url":server.url,"protocol":"openapi","secret":"fixture-secret"}),
            )
            .await;
        assert_eq!(result.0, 400);
    });
}
