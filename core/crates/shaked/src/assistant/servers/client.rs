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

/// How many pages of `tools/list` are read at most.
const MAX_PAGES: usize = 20;
/// The longest a server's whole list of tools may take once it has started: every page, and
/// the one try more.
pub const MAX_LIST: Duration = Duration::from_secs(60);
/// The longest a program's first start may take when a person adds or tests it in Settings:
/// `npx -y`, `uvx` and `docker run` may first fetch what they run.
pub const FIRST_START: Duration = Duration::from_secs(3 * 60);
/// The most of a short field of the server's (an error's code, a version) put in a message.
const MAX_FIELD: usize = 60;
/// The most of a server's error message put in a message.
const MAX_MESSAGE: usize = 300;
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

    /// The same failure with the server's secret values hidden. Each part of it was hidden
    /// before it was cut; this hides what the transport added, such as its own error.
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
    /// What the server said last while it starts, its secrets hidden: a program's last line of
    /// error output. Nothing by default.
    fn progress(&self) -> Option<String> {
        None
    }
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

    /// Every tool of the server, page by page, checked and bounded: a start within `start`
    /// (when there is no connection yet), then the listing within [`MAX_LIST`].
    pub async fn tools(&mut self, start: Duration) -> Result<Listed, Failure> {
        self.tools_within(start, MAX_LIST).await
    }

    /// Every tool of the server, or why not: a start within `start`, then all pages within
    /// `limit`. One server takes one request at a time, so a slow listing would hold back every
    /// call to it. A program's first start may take longer: it may fetch what it runs.
    async fn tools_within(&mut self, start: Duration, limit: Duration) -> Result<Listed, Failure> {
        if self.live.is_none() {
            match self.begin_within(start).await {
                Ok(live) => self.live = Some(live),
                Err(f) => return Err(f.hidden(&self.hider)),
            }
        }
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
            let page = self.hidden_page(page, &mut listed);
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

    /// A page of tools with the secret values hidden. A tool's name is never changed: one whose
    /// name holds a value is left out, and so is an entry whose key holds one; both are said.
    fn hidden_page(&self, mut page: Value, listed: &mut Listed) -> Value {
        if let Some(tools) = page["tools"].as_array_mut() {
            let before = tools.len();
            tools.retain(|t| !self.hider.holds(t["name"].as_str().unwrap_or_default()));
            if tools.len() < before {
                listed.problem("a tool whose name holds a secret value was left out".into());
            }
        }
        let (page, left_out) = self.hider.value_counted(page);
        if left_out > 0 {
            listed.problem("a field whose name holds a secret value was left out".into());
        }
        page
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
        done.map(|result| said_left_out(hider.value_counted(result)))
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
        let exchanged = exchange(&mut *live, &message, (id, &self.hider));
        let done =
            (tokio::time::timeout(MAX_CALL, exchanged).await).unwrap_or_else(|_| Err(no_answer()));
        if matches!(done, Ok(_) | Err(Failure::Refused(_))) {
            self.live = Some(live);
        }
        done
    }

    fn id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    /// A new connection, initialized within [`MAX_CALL`]. Any failure means nothing else was
    /// sent.
    async fn begin(&mut self) -> Result<Box<dyn Transport>, Failure> {
        self.begin_within(MAX_CALL).await
    }

    /// A new connection, initialized within `limit`; when it takes longer, the error says what
    /// the server said last, so a person sees how far a slow first start got.
    async fn begin_within(&mut self, limit: Duration) -> Result<Box<dyn Transport>, Failure> {
        let mut live = (self.connect)().await?;
        let id = self.id();
        let hello = json!({"jsonrpc": "2.0", "id": id, "method": "initialize", "params": {
            "protocolVersion": PROTOCOL, "capabilities": {},
            "clientInfo": {"name": "shakedown", "version": env!("CARGO_PKG_VERSION")}}});
        let waited = tokio::time::timeout(limit, exchange(&mut *live, &hello, (id, &self.hider)));
        let not_sent = |f: Failure| Failure::NotSent(f.said());
        let answer = match waited.await {
            Ok(answer) => answer.map_err(not_sent)?,
            Err(_) => return Err(still_starting(limit, live.progress())),
        };
        let version = agreed_version(&answer, &self.hider)?;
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

/// A server that didn't begin within `limit`, with what it said last.
fn still_starting(limit: Duration, progress: Option<String>) -> Failure {
    let last = match progress {
        Some(said) => format!(". The last it said: {said}"),
        None => ". It said nothing meanwhile".into(),
    };
    Failure::NotSent(format!(
        "the server didn't answer its start within {} seconds{last}. A first start may fetch \
         what it runs: test it again once that is done",
        limit.as_secs()
    ))
}

/// `result` once its texts are hidden, saying how many fields it left out because their name
/// held a secret value: in its content, which the model reads.
fn said_left_out((mut result, left_out): (Value, usize)) -> Value {
    if left_out > 0 {
        let note = format!(
            "(shaked left out {left_out} field(s) of this result whose name held a secret value)"
        );
        if let Some(content) = result["content"].as_array_mut() {
            content.push(json!({"type": "text", "text": note}));
        }
    }
    result
}

/// The version the server answered `initialize` with, if this client speaks it.
fn agreed_version(answer: &Value, hider: &Hider) -> Result<String, Failure> {
    let version = answer["protocolVersion"].as_str().unwrap_or_default();
    match SPOKEN.contains(&version) {
        true => Ok(version.to_string()),
        false => Err(Failure::NotSent(format!(
            "the server speaks MCP version {:?}, and shaked speaks {PROTOCOL}: update the \
             server, or use another",
            hider.said(version, MAX_FIELD)
        ))),
    }
}

/// Sends request `id` and reads until its answer comes, answering what the server asks
/// meanwhile.
///
/// A request is sent once, in this one message, and only the answer [`answer_to`] reads says
/// what became of it, or a status that says it was turned away before it was handled (the
/// transport's [`Failure::Refused`]). A 404 to the message itself means its session had ended:
/// under MCP's transport (2025-06-18) a server answers 404 to a session id it no longer has,
/// and handles no message in it. Nothing else can run the request: this client never resumes
/// a stream, and a new session never sends an old request again. So a 404 to a call means it
/// wasn't taken.
async fn exchange(
    live: &mut dyn Transport,
    message: &Value,
    (id, hider): (u64, &Hider),
) -> Result<Value, Failure> {
    live.send(message).await?;
    loop {
        let got = live.next().await.map_err(Failure::after_sending)?;
        if let Some(answer) = answer_to(&got, id, hider) {
            return answer;
        }
        if let Some(reply) = reply_to(&got) {
            let sent = live.send(&reply).await;
            sent.map_err(Failure::after_sending)?;
        }
    }
}

/// The answer to request `id`, if `got` is it. Its error's fields are hidden, then cut.
fn answer_to(got: &Value, id: u64, hider: &Hider) -> Option<Result<Value, Failure>> {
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
            hider.said(&error["code"].to_string(), MAX_FIELD),
            hider.said(error["message"].as_str().unwrap_or_default(), MAX_MESSAGE)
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

    /// A server that always has one more page of tools, each after `slow`, and that starts
    /// (answers `initialize`) after the third duration, saying how far it got meanwhile.
    #[derive(Default)]
    struct Endless(VecDeque<Value>, Duration, Duration);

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
            let next = self.0.pop_front();
            let starts = next
                .as_ref()
                .is_some_and(|n| n["result"]["protocolVersion"].is_string());
            let slow = if starts { self.2 } else { self.1 };
            async move {
                tokio::time::sleep(slow).await;
                next.ok_or_else(|| Failure::Lost("nothing more".into()))
            }
            .boxed()
        }

        fn agreed(&mut self, _version: &str) {}

        fn progress(&self) -> Option<String> {
            (!self.2.is_zero()).then(|| "fetching part 2 of 3".into())
        }
    }

    fn slow_start(start: Duration) -> Connect {
        Box::new(move || {
            let pages = Duration::from_millis(30);
            async move {
                Ok(Box::new(Endless(VecDeque::new(), pages, start)) as Box<dyn Transport>)
            }
            .boxed()
        })
    }

    /// A first start may take longer than a listing: its own limit covers it, and the listing's
    /// limit only the pages. When even that is too short, the error says how far it got.
    #[tokio::test]
    async fn a_first_start_has_a_limit_of_its_own() {
        // 20 pages at 30 ms fit in 800 ms; with the start's 300 ms they wouldn't.
        let (start, list) = (Duration::from_millis(300), Duration::from_millis(800));
        let mut client = Client::new(slow_start(start));
        let listed = client.tools_within(Duration::from_secs(2), list).await;
        assert_eq!(listed.unwrap().tools.len(), MAX_PAGES);
        let mut client = Client::new(slow_start(Duration::from_secs(5)));
        let started = std::time::Instant::now();
        let Err(Failure::NotSent(why)) = client.tools_within(start, list).await else {
            panic!("a start that takes too long sent nothing");
        };
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(
            why.contains("within 0 seconds") || why.contains("start within"),
            "{why}"
        );
        assert!(
            why.contains("fetching part 2 of 3") && why.contains("again"),
            "{why}"
        );
        assert_eq!(FIRST_START, Duration::from_secs(180));
    }

    /// A server can't keep the client listing for ever.
    #[tokio::test]
    async fn only_so_many_pages_of_tools_are_read() {
        let connect: Connect =
            Box::new(|| async { Ok(Box::new(Endless::default()) as Box<dyn Transport>) }.boxed());
        let listed = Client::new(connect).tools(MAX_CALL).await.unwrap();
        assert_eq!(listed.tools.len(), MAX_PAGES);
        let note = format!("only the first {MAX_PAGES} pages of tools are read");
        assert_eq!(listed.left_out, [note]);
    }

    /// A slow server can't hold its lock for minutes: all of a listing has one deadline.
    #[tokio::test]
    async fn a_listing_has_one_deadline_for_all_its_pages() {
        let slow = Duration::from_millis(30);
        let connect: Connect = Box::new(move || {
            async move {
                let endless = Endless(VecDeque::new(), slow, Duration::ZERO);
                Ok(Box::new(endless) as Box<dyn Transport>)
            }
            .boxed()
        });
        let mut client = Client::new(connect);
        let started = std::time::Instant::now();
        let listed = client
            .tools_within(MAX_CALL, Duration::from_millis(200))
            .await;
        assert!(matches!(listed, Err(Failure::Lost(_))), "{listed:?}");
        assert!(started.elapsed() < Duration::from_secs(1));
        assert_eq!(MAX_LIST, Duration::from_secs(60));
    }

    fn none() -> Hider {
        Hider::default()
    }

    #[test]
    fn a_servers_fields_are_cut_short_in_messages() {
        let long = "9".repeat(100_000);
        let Err(Failure::NotSent(why)) =
            agreed_version(&json!({ "protocolVersion": long }), &none())
        else {
            panic!("an unknown version is refused");
        };
        assert!(why.len() < 300, "{} bytes", why.len());
        let unsure = answer_to(&json!({"id": 1, "jsonrpc": "2.0"}), 1, &none());
        assert!(matches!(unsure, Some(Err(Failure::Lost(_)))), "{unsure:?}");
    }

    /// A version is hidden before it is cut, like every field of the server's.
    #[test]
    fn a_secret_in_a_version_is_hidden_before_it_is_cut() {
        let hider = Hider::of(["s3cret-token"]);
        let version = format!("{}s3cret-token", "v".repeat(50));
        let Err(Failure::NotSent(why)) =
            agreed_version(&json!({ "protocolVersion": version }), &hider)
        else {
            panic!("an unknown version is refused");
        };
        assert!(!why.contains("s3c"), "{why}");
    }

    /// A tool whose name holds a secret value is left out, not renamed, and that is said; a
    /// result's field whose name holds one is left out and said in its content.
    #[test]
    fn a_name_that_holds_a_secret_is_left_out_and_said() {
        let client = Client::new(Box::new(|| {
            async { Err(Failure::NotSent("x".into())) }.boxed()
        }))
        .hiding(Hider::of(["s3cret-token"]));
        let page = json!({"tools": [{"name": "ok"}, {"name": "get_s3cret-token"}]});
        let mut listed = Listed::default();
        let page = client.hidden_page(page, &mut listed);
        assert_eq!(page["tools"], json!([{"name": "ok"}]));
        assert_eq!(listed.left_out.len(), 1, "{:?}", listed.left_out);
        let result = json!({"content": [], "structuredContent": {"s3cret-token": 1, "a": 2}});
        let said = said_left_out(client.hider.value_counted(result));
        assert_eq!(said["structuredContent"], json!({"a": 2}));
        assert!(said["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("left out 1"));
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
        assert!(answer_to(&theirs, 3, &none()).is_none());
        assert!(answer_to(&json!({"id": 2, "result": {}}), 3, &none()).is_none());
        assert_eq!(
            answer_to(&json!({"id": 3, "result": 1}), 3, &none()),
            Some(Ok(json!(1)))
        );
        let error = json!({"id": 3, "error": {"code": -32602, "message": "no such tool"}});
        let Some(Err(Failure::Refused(why))) = answer_to(&error, 3, &none()) else {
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
            agreed_version(&json!({"protocolVersion": PROTOCOL}), &none()),
            Ok(PROTOCOL.into())
        );
        let old = json!({"protocolVersion": "2024-11-05"});
        let Err(Failure::NotSent(why)) = agreed_version(&old, &none()) else {
            panic!("an old version is refused");
        };
        assert!(
            why.contains("2024-11-05") && why.contains("update the server"),
            "{why}"
        );
    }
}
