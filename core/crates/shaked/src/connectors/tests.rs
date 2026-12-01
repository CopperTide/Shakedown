use super::*;
use serde_json::json;

#[test]
fn openapi_reads_only_methods_and_keeps_permission_metadata() {
    let got = schema::openapi(json!({"openapi":"3.0.0","paths":{"/orders":{
        "parameters":[],"get":{"summary":"List orders","security":[{"oauth":["orders:read"]}]},
        "post":{"operationId":"createOrder"}}}}))
    .unwrap()
    .0;
    assert_eq!(got.len(), 2);
    assert_eq!(got[0]["name"], "GET /orders");
    assert_eq!(
        got[0]["schema"]["operation"]["security"][0]["oauth"][0],
        "orders:read"
    );
    assert!(schema::openapi(json!({"message":"logged in"})).is_err());
}

#[test]
fn sse_ignores_notifications_and_incomplete_frames() {
    let frames = b"data: {\"jsonrpc\":\"2.0\",\"method\":\"ping\"}\r\n\r\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{}}\r\n\r\n";
    let response = mcp::sse_result(frames, 2).unwrap();
    assert!(mcp::rpc_result(response, 2).is_ok());
    assert!(mcp::sse_result(&frames[..frames.len() - 2], 2).is_none());
    assert!(mcp::rpc_result(json!({"jsonrpc":"2.0","id":3,"result":{}}), 2).is_err());
}

#[test]
fn remote_errors_never_echo_credentials_or_bodies() {
    let error = mcp::rpc_result(
        json!({"jsonrpc":"2.0","id":2,"error":{"message":"Bearer private-token"}}),
        2,
    )
    .unwrap_err();
    assert!(!error.to_string().contains("private-token"));
}

#[test]
fn hosted_discovery_rejects_private_and_credential_urls() {
    let policy = crate::layer::Policy {
        serves_others: true,
        private_model_urls: false,
        runs_packages_here: false,
        environment_keys: false,
    };
    for url in [
        "http://example.com",
        "https://127.0.0.1",
        "https://169.254.169.254",
        "https://user:secret@example.com",
    ] {
        assert!(http::Client::new(url, &policy).is_err());
    }
}
