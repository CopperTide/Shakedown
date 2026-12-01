//! A web page on another origin changes nothing in a local Shakedown: every `/api` request that
//! isn't a `GET` is refused 403 before anything else, whatever its content type. Programs, which
//! send no `Origin`, and shaked's own pages are served as before.

use serde_json::{json, Value};
use support::{run, AppFx};

mod support;

/// A POST as a page may send it: its body is JSON whatever its headers say.
async fn post_as(fx: &AppFx, path: &str, headers: &[(&str, &str)], body: &Value) -> (u16, String) {
    let url = format!("{}{path}", fx.base);
    let req = fx.http.post(url).body(body.to_string());
    let req = (headers.iter()).fold(req, |req, (name, value)| req.header(*name, *value));
    let answer = req.send().await.unwrap();
    (answer.status().as_u16(), answer.text().await.unwrap())
}

/// What a page can send without a CORS preflight.
const SIMPLE: [(&str, &str); 2] = [
    ("origin", "http://evil.test"),
    ("content-type", "text/plain"),
];

#[test]
fn a_web_page_elsewhere_changes_nothing() {
    run(async {
        let fx = AppFx::idle("origins", "elsewhere").start().await;
        for (path, body) in [
            ("/api/runs", json!({"task_id": "27"})),
            (
                "/api/experiments",
                json!({"task": "27", "runs": 1, "setups": []}),
            ),
            ("/api/branches/x/fork", json!({"at_step": 1})),
            ("/api/branches/x/stop", json!({})),
            ("/api/models/keys", json!({"name": "x"})),
            ("/api/tokens", json!({"name": "x", "scopes": ["read"]})),
            ("/api/gc", json!({})),
        ] {
            let (status, why) = post_as(&fx, path, &SIMPLE, &body).await;
            assert_eq!(status, 403, "{path}: {why}");
            assert!(why.contains("http://evil.test can't change"), "{why}");
        }
    })
}

#[test]
fn a_page_that_hides_its_origin_changes_nothing_and_mcp_takes_json_only() {
    run(async {
        let fx = AppFx::idle("origins", "hidden").start().await;
        let hidden = [("origin", "null"), ("content-type", "text/plain")];
        let tokens = json!({"name": "x", "scopes": ["read"]});
        let (status, _) = post_as(&fx, "/api/tokens", &hidden, &tokens).await;
        assert_eq!(status, 403, "a page that hides its origin");
        assert_eq!(
            fx.get("/api/tokens").await.1,
            json!([]),
            "no token was made"
        );
        let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"});
        let (status, _) = post_as(&fx, "/mcp", &SIMPLE, &ping).await;
        assert_eq!(status, 415, "MCP takes JSON only");
    })
}

#[test]
fn programs_and_shakeds_own_pages_still_make_changes() {
    run(async {
        let fx = AppFx::idle("origins", "ownpages").start().await;
        let tokens = json!({"name": "x", "scopes": ["read"]});
        let proxied = ("origin", "https://box.example");
        for headers in [
            vec![],
            vec![("origin", "http://localhost:4520")],
            vec![("origin", "http://127.0.0.1:4510")],
            vec![proxied, ("sec-fetch-site", "same-origin")],
        ] {
            let made = post_as(&fx, "/api/tokens", &headers, &tokens).await;
            assert_eq!(made.0, 200, "{headers:?}: {}", made.1);
        }
        let cross = [proxied, ("sec-fetch-site", "cross-site")];
        assert_eq!(post_as(&fx, "/api/tokens", &cross, &tokens).await.0, 403);
        let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"});
        let json = [("content-type", "application/json")];
        assert_eq!(post_as(&fx, "/mcp", &json, &ping).await.0, 200);
    })
}
