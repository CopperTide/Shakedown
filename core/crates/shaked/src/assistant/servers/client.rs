//! MCP as a client speaks it, whatever carries the messages. A connection starts with
//! `initialize` and `notifications/initialized`. While it waits for an answer, it answers the
//! server's `ping` and politely refuses any other request of the server's.
//!
//! The network may drop at any moment. A request that only reads (initialize, listing tools) is
//! tried once more on a new connection. A tool's call never is: once it was sent, whether it
//! was done is unknown, and only the person or the model may decide to call again.

use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::{json, Value};

use super::{hide::Hider, Listed, MAX_CALL, PROTOCOL, SPOKEN};
use crate::text::one_line;

/// How many pages of `tools/list` are read at most.
const MAX_PAGES: usize = 20;
/// The longest a server's whole list of tools may take: every page, and the one try more.
pub const MAX_LIST: Duration = Duration::from_secs(60);
/// The most of a short field of the server's (an error's code, a version) put in a message.
const MAX_FIELD: usize = 60;
/// The JSON-RPC code for a method this client doesn't have.
const NO_METHOD: i64 = -32601;

/// Why a request came to nothing.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// It never went out: the server couldn't be reached or started, or would not begin.
    NotSent(String),
    /// The connection broke, or no answer came in time, after it went out: it may have been
    /// done.
    Lost(String),
    /// The server no longer knows the session it was sent in (HTTP 404), so it didn't take it.
    Expired,
    /// The server answered, with an error or with what MCP doesn't allow.
    Refused(String),
}

impl Failure {
    /// The failure to send a request. Once it may have reached the server, only the server's
    /// own answer to it says what became of it, so an HTTP status (a gateway's 502, a 401) leaves
    /// it unknown. Not sent is only a connection that was never made, and a 404 to the request
    /// itself: the server has no session to run it in (see [`exchange`]).
    fn sending(self) -> Failure {
        match self {
            Failure::Refused(why) => Failure::Lost(why),
            other => other,
        }
    }

    /// The same failure, once the request went out: anything but the server's answer to it
    /// (a stream that breaks or can't be read, an answer too big, a 404 to our reply to its
    /// ping) leaves the request's outcome unknown.
    fn after_sending(self) -> Failure {
        Failure::Lost(self.said())
    }

    /// A short sentence on what happened, for an error message.
    pub fn said(&self) -> String {
        match self {
            Failure::NotSent(why) | Failure::Lost(why) | Failure::Refused(why) => why.clone(),
            Failure::Expired => "the server had ended the session".into(),
        }
    }

    /// The same failure with the server's secret values hidden.
    fn hidden(self, hider: &Hider) -> Failure {
        match self {
            Failure::NotSent(why) => Failure::NotSent(hider.text(&why)),
            Failure::Lost(why) => Failure::Lost(hider.text(&why)),
            Failure::Refused(why) => Failure::Refused(hider.text(&why)),
            Failure::Expired => Failure::Expired,
        }
    }
}

/// What carries messages to a server and back.
pub trait Transport: Send {
    /// Sends one message. What the server sends back is read with [`Transport::next`].
    fn send<'a>(&'a mut self, message: &'a Value) -> BoxFuture<'a, Result<(), Failure>>;
    /// The next message from the server.
    fn next(&mut self) -> BoxFuture<'_, Result<Value, Failure>>;
    /// Takes the version agreed on, which HTTP sends with every later request.
    fn agreed(&mut self, version: &str);
}

/// Makes a new connection.
pub type Connect =
    Box<dyn Fn() -> BoxFuture<'static, Result<Box<dyn Transport>, Failure>> + Send + Sync>;

/// A client of one server: a connection, made again when one is lost.
pub struct Client {
    connect: Connect,
    live: Option<Box<dyn Transport>>,
    last_id: u64,
    hider: Hider,
}

impl Client {
    pub fn new(connect: Connect) -> Client {
        Client {
            connect,
            live: None,
            last_id: 0,
            hider: Hider::default(),
        }
    }

    /// The same client, hiding the server's secret values in all it gives back.
    pub fn hiding(self, hider: Hider) -> Client {
        Client { hider, ..self }
    }

    /// Every tool of the server, page by page, checked and bounded, within [`MAX_LIST`].
    pub async fn tools(&mut self) -> Result<Listed, Failure> {
        self.tools_within(MAX_LIST).await
    }

    /// Every tool of the server, or why not, within `limit`. One server takes one request at a
    /// time, so a slow listing would hold back every call to it.
    async fn tools_within(&mut self, limit: Duration) -> Result<Listed, Failure> {
        let listed = match tokio::time::timeout(limit, self.pages()).await {
            Ok(listed) => listed,
            Err(_) => {
                // A request may have been cut off half read.
                self.live = None;
                Err(Failure::Lost(format!(
                    "listing the server's tools took over {} seconds",
                    limit.as_secs()
                )))
            }
        };
        listed.map_err(|f| f.hidden(&self.hider))
    }

    async fn pages(&mut self) -> Result<Listed, Failure> {
        let mut listed = Listed::default();
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let params = match &cursor {
                Some(c) => json!({ "cursor": c }),
                None => json!({}),
            };
            let page = self.again_once("tools/list", params).await?;
            let page = self.hider.value(page);
            let tools = page["tools"].as_array().map(Vec::as_slice).unwrap_or(&[]);
            listed.add_page(tools);
            cursor = page["nextCursor"].as_str().map(str::to_string);
            if cursor.is_none() {
                return Ok(listed);
            }
        }
        listed.problem(format!(
            "only the first {MAX_PAGES} pages of tools are read"
        ));
        Ok(listed)
    }

    /// Calls `tool` with `arguments` once: its `tools/call` result. Never sent a second time:
    /// when the session had expired, a new one is started for the next call.
    pub async fn call(&mut self, tool: &str, arguments: &Value) -> Result<Value, Failure> {
        let params = json!({"name": tool, "arguments": arguments});
        let done = self.request("tools/call", params).await;
        if done == Err(Failure::Expired) {
            self.live = self.begin().await.ok();
        }
        let hider = &self.hider;
        done.map(|result| hider.value(result))
            .map_err(|f| f.hidden(hider))
    }

    /// A request that may be tried once more, on a new connection, when the first try didn't
    /// get an answer.
    async fn again_once(&mut self, method: &str, params: Value) -> Result<Value, Failure> {
        match self.request(method, params.clone()).await {
            Err(Failure::NotSent(_) | Failure::Lost(_) | Failure::Expired) => {
                self.request(method, params).await
            }
            done => done,
        }
    }

    /// One request on the live connection, made first if there is none. A connection that
    /// failed is dropped (a program is stopped), so the next request starts a new one.
    async fn request(&mut self, method: &str, params: Value) -> Result<Value, Failure> {
        let id = self.id();
        let mut live = match self.live.take() {
            Some(live) => live,
            None => self.begin().await?,
        };
        let message = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let waited = tokio::time::timeout(MAX_CALL, exchange(&mut *live, &message, id)).await;
        let done = waited.unwrap_or_else(|_| Err(no_answer()));
        if matches!(done, Ok(_) | Err(Failure::Refused(_))) {
            self.live = Some(live);
        }
        done
    }

    fn id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    /// A new connection, initialized. Any failure means nothing else was sent.
    async fn begin(&mut self) -> Result<Box<dyn Transport>, Failure> {
        let mut live = (self.connect)().await?;
        let id = self.id();
        let hello = json!({"jsonrpc": "2.0", "id": id, "method": "initialize", "params": {
            "protocolVersion": PROTOCOL, "capabilities": {},
            "clientInfo": {"name": "shakedown", "version": env!("CARGO_PKG_VERSION")}}});
        let waited = tokio::time::timeout(MAX_CALL, exchange(&mut *live, &hello, id)).await;
        let not_sent = |f: Failure| Failure::NotSent(f.said());
        let answer = waited
            .unwrap_or_else(|_| Err(no_answer()))
            .map_err(not_sent)?;
        let version = agreed_version(&answer)?;
        live.agreed(&version);
        let ready = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
        live.send(&ready).await.map_err(not_sent)?;
        Ok(live)
    }
}

fn no_answer() -> Failure {
    Failure::Lost(format!(
        "no answer came within {} seconds",
        MAX_CALL.as_secs()
    ))
}

/// The version the server answered `initialize` with, if this client speaks it.
fn agreed_version(answer: &Value) -> Result<String, Failure> {
    let version = answer["protocolVersion"].as_str().unwrap_or_default();
    match SPOKEN.contains(&version) {
        true => Ok(version.to_string()),
        false => Err(Failure::NotSent(format!(
            "the server speaks MCP version {:?}, and shaked speaks {PROTOCOL}: update the \
             server, or use another",
            one_line(version, MAX_FIELD)
        ))),
    }
}

/// Sends request `id` and reads until its answer comes, answering what the server asks
/// meanwhile.
///
/// A request is sent once, in this one message, and only the answer [`answer_to`] reads says
/// what became of it. A 404 to the message itself means its session had ended: under MCP's
/// transport (2025-06-18) a server answers 404 to a session id it no longer has, and handles
/// no message in it. Nothing else can run the request: this client never resumes a stream, and
/// a new session never sends an old request again. So a 404 to a call means it wasn't taken.
async fn exchange(live: &mut dyn Transport, message: &Value, id: u64) -> Result<Value, Failure> {
    live.send(message).await.map_err(Failure::sending)?;
    loop {
        let got = live.next().await.map_err(Failure::after_sending)?;
        if let Some(answer) = answer_to(&got, id) {
            return answer;
        }
        if let Some(reply) = reply_to(&got) {
            let sent = live.send(&reply).await;
            sent.map_err(Failure::after_sending)?;
        }
    }
}

/// The answer to request `id`, if `got` is it.
fn answer_to(got: &Value, id: u64) -> Option<Result<Value, Failure>> {
    if got.get("method").is_some() || got["id"] != json!(id) {
        return None;
    }
    Some(match (&got["error"], got.get("result")) {
        (Value::Null, Some(result)) => Ok(result.clone()),
        // It says neither that it was done nor that it wasn't.
        (Value::Null, None) => Err(Failure::Lost(
            "the server's answer had neither a result nor an error".into(),
        )),
        (error, _) => Err(Failure::Refused(format!(
            "the server answered with error {}: {}",
            one_line(&error["code"].to_string(), MAX_FIELD),
            one_line(error["message"].as_str().unwrap_or_default(), 300)
        ))),
    })
}

/// Our reply to a request of the server's: `ping` is answered, anything else refused, since
/// this client offers the server nothing. `None` for a notification or an answer.
fn reply_to(got: &Value) -> Option<Value> {
    let method = got["method"].as_str()?;
    let id = got.get("id")?.clone();
    Some(match method {
        "ping" => json!({"jsonrpc": "2.0", "id": id, "result": {}}),
        _ => crate::jsonrpc::rpc_error(
            id,
            NO_METHOD,
            &format!("shakedown's assistant doesn't offer {method}; please go on without it"),
        ),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use futures_util::FutureExt;

    use super::*;

    /// A server that always has one more page of tools, each after `slow`.
    #[derive(Default)]
    struct Endless(VecDeque<Value>, Duration);

    impl Transport for Endless {
        fn send<'a>(&'a mut self, message: &'a Value) -> BoxFuture<'a, Result<(), Failure>> {
            let id = &message["id"];
            let result = match message["method"].as_str() {
                Some("initialize") => json!({ "protocolVersion": PROTOCOL }),
                _ => json!({"nextCursor": "more", "tools": [
                    {"name": format!("t{id}"), "inputSchema": {"type": "object"}}]}),
            };
            if !id.is_null() {
                (self.0).push_back(json!({"jsonrpc": "2.0", "id": id, "result": result}));
            }
            async { Ok(()) }.boxed()
        }

        fn next(&mut self) -> BoxFuture<'_, Result<Value, Failure>> {
            let (next, slow) = (self.0.pop_front(), self.1);
            async move {
                tokio::time::sleep(slow).await;
                next.ok_or_else(|| Failure::Lost("nothing more".into()))
            }
            .boxed()
        }

        fn agreed(&mut self, _version: &str) {}
    }

    /// A server can't keep the client listing for ever.
    #[tokio::test]
    async fn only_so_many_pages_of_tools_are_read() {
        let connect: Connect =
            Box::new(|| async { Ok(Box::new(Endless::default()) as Box<dyn Transport>) }.boxed());
        let listed = Client::new(connect).tools().await.unwrap();
        assert_eq!(listed.tools.len(), MAX_PAGES);
        let note = format!("only the first {MAX_PAGES} pages of tools are read");
        assert_eq!(listed.left_out, [note]);
    }

    /// A slow server can't hold its lock for minutes: all of a listing has one deadline.
    #[tokio::test]
    async fn a_listing_has_one_deadline_for_all_its_pages() {
        let slow = Duration::from_millis(30);
        let connect: Connect = Box::new(move || {
            async move { Ok(Box::new(Endless(VecDeque::new(), slow)) as Box<dyn Transport>) }
                .boxed()
        });
        let mut client = Client::new(connect);
        let started = std::time::Instant::now();
        let listed = client.tools_within(Duration::from_millis(200)).await;
        assert!(matches!(listed, Err(Failure::Lost(_))), "{listed:?}");
        assert!(started.elapsed() < Duration::from_secs(1));
        assert_eq!(MAX_LIST, Duration::from_secs(60));
    }

    #[test]
    fn a_servers_fields_are_cut_short_in_messages() {
        let long = "9".repeat(100_000);
        let Err(Failure::NotSent(why)) = agreed_version(&json!({ "protocolVersion": long })) else {
            panic!("an unknown version is refused");
        };
        assert!(why.len() < 300, "{} bytes", why.len());
        let unsure = answer_to(&json!({"id": 1, "jsonrpc": "2.0"}), 1);
        assert!(matches!(unsure, Some(Err(Failure::Lost(_)))), "{unsure:?}");
    }

    /// A call may take a minute, as the design says, and no longer.
    #[test]
    fn a_call_may_take_a_minute() {
        assert_eq!(MAX_CALL, std::time::Duration::from_secs(60));
        assert!(no_answer().said().contains("60 seconds"));
    }

    #[test]
    fn a_ping_is_answered_and_other_requests_are_refused_politely() {
        let pong = reply_to(&json!({"jsonrpc": "2.0", "id": "p1", "method": "ping"})).unwrap();
        assert_eq!(pong, json!({"jsonrpc": "2.0", "id": "p1", "result": {}}));
        let asked = json!({"jsonrpc": "2.0", "id": 7, "method": "sampling/createMessage"});
        let refused = reply_to(&asked).unwrap();
        assert_eq!(refused["error"]["code"], NO_METHOD);
        assert_eq!(refused["id"], 7);
        let note = json!({"jsonrpc": "2.0", "method": "notifications/progress"});
        assert_eq!(reply_to(&note), None);
    }

    #[test]
    fn only_the_answer_to_our_request_ends_the_wait() {
        let theirs = json!({"jsonrpc": "2.0", "id": 3, "method": "ping"});
        assert!(answer_to(&theirs, 3).is_none());
        assert!(answer_to(&json!({"id": 2, "result": {}}), 3).is_none());
        assert_eq!(
            answer_to(&json!({"id": 3, "result": 1}), 3),
            Some(Ok(json!(1)))
        );
        let error = json!({"id": 3, "error": {"code": -32602, "message": "no such tool"}});
        let Some(Err(Failure::Refused(why))) = answer_to(&error, 3) else {
            panic!("an error answer is refused");
        };
        assert!(
            why.contains("-32602") && why.contains("no such tool"),
            "{why}"
        );
    }

    #[test]
    fn a_version_this_client_doesnt_speak_is_refused_with_what_to_do() {
        assert_eq!(
            agreed_version(&json!({"protocolVersion": PROTOCOL})),
            Ok(PROTOCOL.into())
        );
        let Err(Failure::NotSent(why)) = agreed_version(&json!({"protocolVersion": "2024-11-05"}))
        else {
            panic!("an old version is refused");
        };
        assert!(
            why.contains("2024-11-05") && why.contains("update the server"),
            "{why}"
        );
    }
}
