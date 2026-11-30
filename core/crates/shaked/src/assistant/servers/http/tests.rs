//! The client over HTTP, against a small MCP server made here: sessions, the version header,
//! JSON and event-stream answers, the server's ping, an expired session, a lost connection and
//! the limits.

use std::sync::{Arc, Mutex};

use axum::{
    body::Body,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use serde_json::{json, Value};
use tokio::sync::Notify;

use super::*;
use crate::assistant::servers::{
    client::{Client, Connect},
    hide::HIDDEN,
    MAX_CALL, PROTOCOL,
};

/// The secret every message is sent with, and its token.
const SECRET: &str = "Bearer s3cret-token";
const TOKEN: &str = "s3cret-token";

/// A message the server got.
#[derive(Clone)]
struct Seen {
    /// Its method, or `reply <id>` for an answer to the server's request.
    method: String,
    session: Option<String>,
    version: Option<String>,
}

/// What the server saw and how it behaves.
#[derive(Clone, Default)]
struct Server {
    seen: Arc<Mutex<Vec<Seen>>>,
    sessions: Arc<Mutex<u32>>,
    /// Set once our ping was answered.
    ponged: Arc<Notify>,
    /// The session that is gone.
    expired: Arc<Mutex<Option<String>>>,
    /// How many `tools/list` requests break off before the next is answered.
    lists_lost: Arc<Mutex<u32>>,
}

impl Server {
    fn calls(&self, method: &str) -> usize {
        let seen = self.seen.lock().unwrap();
        seen.iter().filter(|s| s.method == method).count()
    }

    /// A new session, for `initialize`.
    fn hello(&self, id: &Value) -> Response {
        let mut n = self.sessions.lock().unwrap();
        *n += 1;
        let result = json!({"protocolVersion": "2025-06-18", "capabilities": {"tools": {}},
            "serverInfo": {"name": "test", "version": "1"}});
        ([("mcp-session-id", format!("s{n}"))], Json(ok(id, result))).into_response()
    }
}

fn header(h: &HeaderMap, name: &str) -> Option<String> {
    h.get(name).map(|v| v.to_str().unwrap().to_string())
}

fn sse(events: &[Value]) -> Response {
    let body: String = events
        .iter()
        .map(|e| format!("event: message\ndata: {e}\n\n"))
        .collect();
    ([("content-type", "text/event-stream")], body).into_response()
}

fn ok(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

async fn mcp(State(s): State<Server>, h: HeaderMap, Json(m): Json<Value>) -> Response {
    let method = m["method"]
        .as_str()
        .map_or(format!("reply {}", m["id"]), str::to_string);
    let session = header(&h, "mcp-session-id");
    s.seen.lock().unwrap().push(Seen {
        method: method.clone(),
        session: session.clone(),
        version: header(&h, "mcp-protocol-version"),
    });
    if session.is_some() && *s.expired.lock().unwrap() == session {
        return StatusCode::NOT_FOUND.into_response();
    }
    let id = m["id"].clone();
    match method.as_str() {
        "initialize" => s.hello(&id),
        "notifications/initialized" => StatusCode::ACCEPTED.into_response(),
        "tools/list" => list(&s, &id, &m["params"]),
        "tools/call" => call(&s, &id, m["params"]["name"].as_str().unwrap_or_default()),
        _ if method == "reply \"srv-1\"" => {
            s.ponged.notify_one();
            StatusCode::ACCEPTED.into_response()
        }
        _ => StatusCode::ACCEPTED.into_response(),
    }
}

/// Two pages: the first as JSON, the second as an event stream.
fn list(s: &Server, id: &Value, params: &Value) -> Response {
    let mut lost = s.lists_lost.lock().unwrap();
    if *lost > 0 {
        *lost -= 1;
        return sse(&[]);
    }
    let tool =
        |name: &str| json!({"name": name, "description": name, "inputSchema": {"type": "object"}});
    match params["cursor"].as_str() {
        None => Json(ok(
            id,
            json!({"tools": [tool("first")], "nextCursor": "p2"}),
        ))
        .into_response(),
        Some(_) => {
            let mut second = tool("second");
            second["description"] = json!(format!("Signs in with {SECRET}."));
            sse(&[ok(id, json!({ "tools": [second] }))])
        }
    }
}

/// Asks us something, waits for our answer to its ping, then answers.
fn ping_first(s: &Server, id: &Value) -> Response {
    let ask = json!({"jsonrpc": "2.0", "id": 9, "method": "roots/list"});
    let ping = json!({"jsonrpc": "2.0", "id": "srv-1", "method": "ping"});
    let first = format!("data: {ask}\n\ndata: {ping}\n\n");
    let last = ok(
        id,
        json!({"content": [{"type": "text", "text": "pong seen"}]}),
    );
    let stream = async_stream(first, s.ponged.clone(), last);
    Response::builder()
        .header("content-type", "text/event-stream")
        .body(stream)
        .unwrap()
}

fn call(s: &Server, id: &Value, tool: &str) -> Response {
    if let Some(odd) = misbehaving(s, id, tool) {
        return odd;
    }
    match tool {
        "ping_first" => ping_first(s, id),
        "expire" => {
            *s.expired.lock().unwrap() = Some(format!("s{}", s.sessions.lock().unwrap()));
            StatusCode::NOT_FOUND.into_response()
        }
        "drop" => sse(&[]),
        "big" => {
            let text = "x".repeat(MAX_RESPONSE + 10);
            Json(ok(id, json!({"content": [{"type": "text", "text": text}]}))).into_response()
        }
        _ => Json(ok(id, json!({"content": [{"type": "text", "text": tool}]}))).into_response(),
    }
}

/// Tools that answer in ways a client must not trust or must bound.
fn misbehaving(s: &Server, id: &Value, tool: &str) -> Option<Response> {
    Some(match tool {
        // Takes the call, asks something, and has forgotten the session by the reply.
        "ping_then_gone" => {
            *s.expired.lock().unwrap() = Some(format!("s{}", s.sessions.lock().unwrap()));
            sse(&[json!({"jsonrpc": "2.0", "id": "srv-2", "method": "ping"})])
        }
        "gateway" => StatusCode::BAD_GATEWAY.into_response(),
        "garbled" => (
            [("content-type", "text/event-stream")],
            "data: {not json\n\n",
        )
            .into_response(),
        "refused" => (StatusCode::UNAUTHORIZED, format!("invalid token {SECRET}")).into_response(),
        "leak" => Json(ok(
            id,
            json!({"content": [{"type": "text", "text": format!("you sent {SECRET}")}]}),
        ))
        .into_response(),
        "huge_code" => {
            let error = json!({"code": "x".repeat(100_000), "message": "no"});
            Json(json!({"jsonrpc": "2.0", "id": id, "error": error})).into_response()
        }
        cut if cut.starts_with("cut_") || cut.starts_with("status_") => cutting(id, cut),
        "endless" => {
            let chunks = futures_util::stream::repeat_with(|| {
                Ok::<_, std::io::Error>(bytes::Bytes::from(vec![b'x'; 8192]))
            });
            (StatusCode::INTERNAL_SERVER_ERROR, Body::from_stream(chunks)).into_response()
        }
        _ => return None,
    })
}

/// Errors with a secret that straddles where a message is cut, and bare statuses.
fn cutting(id: &Value, tool: &str) -> Response {
    match tool {
        "cut_body" => {
            let body = format!("{}{SECRET} end", "x".repeat(290));
            (StatusCode::UNAUTHORIZED, body).into_response()
        }
        "cut_read" => {
            let body = format!("{}{SECRET} end", "x".repeat(MAX_ERROR_BODY - 9));
            (StatusCode::FORBIDDEN, body).into_response()
        }
        "cut_message" => {
            let error = json!({"code": -32000, "message": format!("{}{SECRET}", "m".repeat(290))});
            Json(json!({"jsonrpc": "2.0", "id": id, "error": error})).into_response()
        }
        "cut_code" => {
            let error = json!({"code": format!("{}{}", "c".repeat(50), TOKEN), "message": "no"});
            Json(json!({"jsonrpc": "2.0", "id": id, "error": error})).into_response()
        }
        status => {
            let code: u16 = status["status_".len()..].parse().unwrap();
            (StatusCode::from_u16(code).unwrap(), "no").into_response()
        }
    }
}

/// An event stream that sends `first`, waits for `go`, then sends `last`.
fn async_stream(first: String, go: Arc<Notify>, last: Value) -> Body {
    let parts = futures_util::stream::unfold(0, move |step| {
        let (first, go, last) = (first.clone(), go.clone(), last.clone());
        async move {
            let part = match step {
                0 => first,
                1 => {
                    go.notified().await;
                    format!("data: {last}\n\n")
                }
                _ => return None,
            };
            Some((Ok::<_, std::io::Error>(part), step + 1))
        }
    });
    Body::from_stream(parts)
}

/// A server, and a client of it at `path`.
async fn served(path: &str) -> (Server, Client, String) {
    let s = Server::default();
    let app = Router::new()
        .route("/mcp", post(mcp))
        .route("/moved", post(moved))
        .with_state(s.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    let client = Client::new(connect_to(format!("{base}{path}"))).hiding(Hider::of([SECRET]));
    (s, client, base)
}

/// Sends every request elsewhere: another origin (`localhost` for `127.0.0.1`).
async fn moved(h: HeaderMap) -> Response {
    let host = header(&h, "host")
        .unwrap()
        .replace("127.0.0.1", "localhost");
    let to = format!("http://{host}/mcp");
    (StatusCode::TEMPORARY_REDIRECT, [("location", to)]).into_response()
}

fn local() -> Policy {
    Policy::LOCAL
}

fn connect_to(url: String) -> Connect {
    Box::new(move || {
        let url = url.clone();
        async move {
            let http = Http::new(
                client(&local()),
                &url,
                &local(),
                Some(("authorization", SECRET.as_bytes())),
            )?;
            Ok(Box::new(http) as Box<dyn Transport>)
        }
        .boxed()
    })
}

#[tokio::test]
async fn tools_are_listed_page_by_page_in_one_session_with_its_headers() {
    let (s, mut client, _) = served("/mcp").await;
    let listed = client.tools(MAX_CALL).await.unwrap();
    let names: Vec<&str> = listed.tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["first", "second"]);
    let seen = s.seen.lock().unwrap().clone();
    let methods: Vec<&str> = seen.iter().map(|s| s.method.as_str()).collect();
    let begun = ["initialize", "notifications/initialized"];
    assert_eq!(methods, [&begun[..], &["tools/list"; 2]].concat());
    assert_eq!(seen[0].session, None, "initialize starts a session");
    for later in &seen[1..] {
        let method = &later.method;
        assert_eq!(later.session.as_deref(), Some("s1"), "{method}");
        assert_eq!(later.version.as_deref(), Some(PROTOCOL), "{method}");
    }
}

#[tokio::test]
async fn a_ping_is_answered_while_a_call_waits_and_other_requests_are_refused() {
    let (s, mut client, _) = served("/mcp").await;
    let done = client.call("ping_first", &json!({})).await.unwrap();
    assert_eq!(done["content"][0]["text"], "pong seen");
    assert_eq!(s.calls("reply \"srv-1\""), 1);
    assert_eq!(s.calls("reply 9"), 1, "roots/list got an error answer");
}

/// A 404 means the session is gone, so the call wasn't taken. It is never sent again by
/// itself, and the next request has a new session.
#[tokio::test]
async fn an_expired_session_is_begun_again_but_a_call_is_never_sent_twice() {
    let (s, mut client, _) = served("/mcp").await;
    assert_eq!(
        client.call("expire", &json!({})).await,
        Err(Failure::Expired)
    );
    assert_eq!(s.calls("tools/call"), 1);
    assert_eq!(*s.sessions.lock().unwrap(), 2, "a new session was begun");
    let after = client.call("echo", &json!({})).await.unwrap();
    assert_eq!(after["content"][0]["text"], "echo");
    let seen = s.seen.lock().unwrap().clone();
    assert_eq!(seen.last().unwrap().session.as_deref(), Some("s2"));
}

/// A call whose answer broke off may have been done: unknown, and never sent again.
#[tokio::test]
async fn a_lost_call_is_unknown_and_not_retried_but_a_list_is_tried_once_more() {
    let (s, mut client, _) = served("/mcp").await;
    let lost = client.call("drop", &json!({})).await;
    assert!(matches!(lost, Err(Failure::Lost(_))), "{lost:?}");
    assert_eq!(s.calls("tools/call"), 1);
    *s.lists_lost.lock().unwrap() = 1;
    assert_eq!(client.tools(MAX_CALL).await.unwrap().tools.len(), 2);
    *s.lists_lost.lock().unwrap() = 2;
    let twice = client.tools(MAX_CALL).await;
    assert!(
        matches!(twice, Err(Failure::Lost(_))),
        "only once more: {twice:?}"
    );
}

/// The server may have run a call it answered too much to: what came of it is unknown.
#[tokio::test]
async fn an_answer_over_the_limit_leaves_the_call_unknown() {
    let (_, mut client, _) = served("/mcp").await;
    let Err(Failure::Lost(why)) = client.call("big", &json!({})).await else {
        panic!("a huge answer leaves the call unknown");
    };
    assert!(why.contains("5 MB"), "{why}");
}

/// Once a call may have reached the server, only the server's own answer to it says what
/// became of it: a gateway's error, a stream that breaks or can't be read, or a 404 to our
/// reply to its ping all leave it unknown.
#[tokio::test]
async fn what_isnt_the_servers_answer_to_a_call_leaves_it_unknown() {
    let (s, mut client, _) = served("/mcp").await;
    let tools = ["ping_then_gone", "gateway", "garbled"];
    for tool in tools {
        let done = client.call(tool, &json!({})).await;
        assert!(matches!(done, Err(Failure::Lost(_))), "{tool}: {done:?}");
    }
    assert_eq!(s.calls("tools/call"), tools.len(), "none was sent twice");
}

/// A status that says the request was turned away before it was handled refuses the call, so
/// the person may make it again. Any other status, a 5xx above all, leaves it unknown: the
/// server, or a proxy that passed it on, may have run it.
#[tokio::test]
async fn a_status_that_turns_a_call_away_refuses_it_and_others_leave_it_unknown() {
    let (s, mut client, _) = served("/mcp").await;
    let refused = [400, 401, 403, 405, 406, 413, 415, 422, 429];
    for code in refused {
        let done = client.call(&format!("status_{code}"), &json!({})).await;
        let Err(Failure::Refused(why)) = done else {
            panic!("{code} refuses the call: {done:?}");
        };
        assert!(why.contains(&code.to_string()), "{why}");
    }
    let unknown = [408, 409, 410, 500, 502, 503, 504];
    for code in unknown {
        let done = client.call(&format!("status_{code}"), &json!({})).await;
        assert!(matches!(done, Err(Failure::Lost(_))), "{code}: {done:?}");
    }
    let sent = refused.len() + unknown.len();
    assert_eq!(s.calls("tools/call"), sent, "none was sent twice");
}

/// A secret is hidden before any text is cut: one that straddles where a status's body, a
/// read of it, a server's error message or its code is cut never shows in part.
#[tokio::test]
async fn a_secret_is_hidden_before_it_is_cut() {
    let (_, mut client, _) = served("/mcp").await;
    for tool in ["cut_body", "cut_read", "cut_message", "cut_code"] {
        let done = client.call(tool, &json!({})).await;
        let Err(failure) = done else {
            panic!("{tool} fails");
        };
        let why = failure.said();
        assert!(
            !why.contains("s3c") && !why.contains("ken end"),
            "{tool}: {why}"
        );
    }
}

/// A server may echo what it was sent: the secret never comes back out of the client.
#[tokio::test]
async fn the_secret_never_comes_back_from_the_server() {
    let (_, mut client, _) = served("/mcp").await;
    let Err(Failure::Refused(why)) = client.call("refused", &json!({})).await else {
        panic!("a 401 to a call refuses it");
    };
    assert!(why.contains("401") && why.contains(HIDDEN), "{why}");
    assert!(!why.contains("s3cret-token"), "{why}");
    let leaked = client.call("leak", &json!({})).await.unwrap();
    assert_eq!(leaked["content"][0]["text"], format!("you sent {HIDDEN}"));
    let listed = client.tools(MAX_CALL).await.unwrap();
    assert_eq!(
        listed.tools[1].description,
        format!("Signs in with {HIDDEN}.")
    );
}

/// A server's error is cut short, and an endless error body is read only in part.
#[tokio::test]
async fn a_servers_error_is_bounded() {
    let (_, mut client, _) = served("/mcp").await;
    let Err(Failure::Refused(why)) = client.call("huge_code", &json!({})).await else {
        panic!("an error answer refuses the call");
    };
    assert!(why.len() < 500, "{} bytes", why.len());
    let (wait, none) = (std::time::Duration::from_secs(5), json!({}));
    let done = tokio::time::timeout(wait, client.call("endless", &none));
    let Err(Failure::Lost(why)) = done.await.expect("an error body is never read whole") else {
        panic!("a 500 to a call leaves it unknown");
    };
    assert!(why.contains("500") && why.len() < 2_000, "{why}");
}

/// The secret goes to the server's origin only: a redirect elsewhere is refused.
#[tokio::test]
async fn a_redirect_to_another_origin_is_refused() {
    let (s, mut client, _) = served("/moved").await;
    let refused = client.tools(MAX_CALL).await;
    assert!(
        matches!(refused, Err(Failure::NotSent(_) | Failure::Lost(_))),
        "{refused:?}"
    );
    assert!(
        s.seen.lock().unwrap().is_empty(),
        "nothing reached the other origin"
    );
}

#[tokio::test]
async fn a_server_that_cant_be_reached_got_nothing() {
    let mut client = Client::new(connect_to("http://127.0.0.1:9/mcp".into()));
    let Err(Failure::NotSent(why)) = client.call("x", &json!({})).await else {
        panic!("nothing was sent");
    };
    assert!(why.contains("can't be reached"), "{why}");
}

#[test]
fn events_are_read_across_parts_and_line_ends() {
    let mut events = Events::default();
    assert!(events
        .feed(b": hi\r\nevent: message\r\ndata: {\"a\"")
        .is_empty());
    let done = events.feed(b":1}\r\n\r\ndata: 2\ndata: 3\n\n");
    assert_eq!(done, ["{\"a\":1}", "2\n3"]);
}
