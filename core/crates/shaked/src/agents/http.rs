//! An agent deployed anywhere, behind a URL (`kind: "http"`), spoken to with `shakedown-agent/1`:
//!
//! - **Run.** shaked POSTs `{protocol, type: "run", run_id, branch_id, agent, task, mcp_url,
//!   token, deadline}` to the URL, with the agent's headers. The agent works through the MCP
//!   endpoint at `mcp_url` (each call with `Authorization: Bearer <token>`), where every tool call
//!   is recorded as for any agent, and answers the POST when it is done: 2xx with an optional
//!   `{ok, error, usage: {input_tokens, output_tokens}, cost_usd}`. The token stops working once
//!   shaked stops waiting.
//! - **Hello.** `POST {protocol, type: "hello"}`: any 2xx is a handshake, `{name}` optional.
//! - **Turns.** In a dispatch run (the runner of a stepped clock) each turn is one `run` POST with
//!   a `turn` object added (`{n, reason, lead, mail, clock}`) and a token good for that turn only;
//!   the answer may say `text`, what the agent says at the turn's end (see `http_session`).
//!
//! No answer by the deadline, or `ok: false`, is a failed run (the agent's doing); an agent that
//! can't be reached or answers an error status is an infrastructure error. Once the gateway
//! refused one of the run's model calls for its spend limit, shaked stops waiting: the run is over
//! its limit.

use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, Weak},
    time::Duration,
};

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{session, AgentResult, AgentRun, Driver, FailureKind};
use crate::{
    app::AppState,
    budget::Budget,
    exec::BranchCtx,
    layer::Policy,
    model::{AgentSpec, TokenUsage},
    store::Store,
};

pub const PROTOCOL: &str = "shakedown-agent/1";
/// The longest a hello may take.
pub const HELLO_TIMEOUT: Duration = Duration::from_secs(10);
/// How an agent's own cost is labelled.
pub const COST_SOURCE: &str = "agent_reported";
/// How often a turn in flight looks whether the gateway refused a call for the spend limit.
const LIMIT_POLL: Duration = Duration::from_millis(250);

#[derive(Clone)]
pub struct HttpDriver {
    // Weak: `AppState` owns the drivers, so a strong reference would be a cycle.
    state: Weak<AppState>,
    /// The shaked base URL the agent is told to reach the MCP endpoint at.
    pub agent_base: String,
    pub store: Arc<Store>,
    pub http: reqwest::Client,
    /// How long shaked waits for the agent's answer (time paused left out).
    pub timeout: Duration,
}

impl HttpDriver {
    pub fn new(state: &Arc<AppState>, agent_base: String, timeout: Duration) -> HttpDriver {
        let store = state.store.clone();
        let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(10));
        let http = crate::providers::reach::guard(http, store.layer().policy())
            .build()
            .expect("http client");
        HttpDriver {
            state: Arc::downgrade(state),
            agent_base,
            store,
            http,
            timeout,
        }
    }
}

/// The `Authorization` value for `auth`, read for `caller` while the server is still there.
async fn read_bearer(
    state: &Weak<AppState>,
    caller: &crate::auth::Caller,
    auth: &crate::model::AuthRef,
) -> Result<String, String> {
    let state = state.upgrade().ok_or("server is shutting down")?;
    super::endpoint_auth::bearer(&state, caller, auth).await
}

/// The URL's host (and port), the only part of it an error names: a URL may carry a credential
/// in its query.
pub fn host_of(url: &str) -> String {
    crate::providers::reach::host_of(url, "the agent")
}

/// Why `url` can't be an agent's address, if it can't.
pub fn bad_url(url: Option<&str>) -> Option<String> {
    let Some(url) = url.map(str::trim).filter(|u| !u.is_empty()) else {
        return Some("an http agent needs a url".into());
    };
    match reqwest::Url::parse(url) {
        Ok(u) if matches!(u.scheme(), "http" | "https") && u.host_str().is_some() => None,
        _ => Some(format!("{url:?} is not an http(s) URL")),
    }
}

/// What a request to the agent carries besides the run: its typed headers, kept for `scope`, and
/// the credential `auth` stands for, already read for this request.
pub struct Sent<'a> {
    pub scope: &'a str,
    pub bearer: Option<&'a str>,
}

/// The agent's headers with their values, as sensitive header values.
fn headers_of(spec: &AgentSpec, sent: &Sent) -> Result<HeaderMap, String> {
    let mut map = HeaderMap::new();
    let mut pairs = spec.headers.reveal_for(sent.scope)?;
    pairs.extend(
        sent.bearer
            .map(|b| ("Authorization".to_string(), b.to_string())),
    );
    for (name, value) in pairs {
        let n = HeaderName::from_bytes(name.trim().as_bytes())
            .map_err(|_| format!("{name:?} is not a header name"))?;
        let mut v = HeaderValue::from_str(value.trim())
            .map_err(|_| format!("the value of header {name:?} is not a header value"))?;
        v.set_sensitive(true);
        map.insert(n, v);
    }
    Ok(map)
}

/// The answer an agent may give to a run.
#[derive(Deserialize, Default)]
struct Done {
    #[serde(default)]
    ok: Option<bool>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    usage: Usage,
    #[serde(default)]
    cost_usd: Option<f64>,
    /// What the agent says at the end of a turn (a dispatch run passes it on to the lead).
    #[serde(default)]
    text: Option<String>,
}

#[derive(Deserialize, Default)]
struct Usage {
    #[serde(default)]
    input_tokens: i64,
    #[serde(default)]
    output_tokens: i64,
}

/// A failure of the agent's own doing (`FailureKind::Model`).
fn agent_failed(error: String) -> AgentResult {
    AgentResult {
        failure: Some(FailureKind::Model),
        ..AgentResult::failed(error)
    }
}

/// The result of a 2xx answer with `body` (which needn't be JSON: any 2xx means done).
fn done(body: &str) -> AgentResult {
    let d: Done = serde_json::from_str(body).unwrap_or_default();
    let tokens = TokenUsage::summed(d.usage.input_tokens, d.usage.output_tokens);
    if d.ok == Some(false) {
        let why = d.error.unwrap_or_else(|| "no reason given".into());
        return AgentResult {
            tokens,
            ..agent_failed(format!("the agent says it failed: {why}"))
        };
    }
    AgentResult {
        ok: true,
        error: None,
        tokens,
        cost_usd: d.cost_usd,
        cost_source: d.cost_usd.map(|_| COST_SOURCE.into()),
        seconds: 0.0,
        failure: None,
    }
}

/// What a 2xx answer says the agent said at the end of its turn (empty when it says nothing).
fn said(status: u16, body: &str) -> String {
    let d: Done = match (200..300).contains(&status) {
        true => serde_json::from_str(body).unwrap_or_default(),
        false => Done::default(),
    };
    d.text.unwrap_or_default()
}

/// `r` once the run is over its spend limit: a budget failure, unless it is an infrastructure
/// failure of its own the gateway's refusal had no part in.
fn held_to_limit(budget: &Budget, r: AgentResult) -> AgentResult {
    let Some(why) = budget.over() else {
        return r;
    };
    if !(r.ok || r.failure.is_some() || budget.refused()) {
        return r;
    }
    AgentResult {
        ok: false,
        error: Some(why),
        failure: Some(FailureKind::Budget),
        ..r
    }
}

/// Resolves once the gateway refused one of the run's model calls for its spend limit.
async fn refused_for_limit(budget: &Budget) {
    while !budget.refused() {
        tokio::time::sleep(LIMIT_POLL).await;
    }
}

/// A token for one agent's request, taken back when it is dropped (the agent answered, or the
/// run stopped waiting).
struct Lent<'a> {
    branch: &'a BranchCtx,
    agent: &'a str,
    token: String,
}

impl<'a> Lent<'a> {
    fn issue(branch: &'a BranchCtx, agent: &'a str) -> Lent<'a> {
        let token = branch.roster.issue_token(agent, branch.token_ttl());
        Lent {
            branch,
            agent,
            token,
        }
    }
}

impl Drop for Lent<'_> {
    fn drop(&mut self) {
        self.branch.roster.revoke_token(self.agent);
    }
}

/// The result of an answer with `status` and `body`.
fn answered(host: &str, status: u16, body: &str) -> AgentResult {
    if (200..300).contains(&status) {
        return done(body);
    }
    let tail: String = body.trim().chars().take(300).collect();
    AgentResult::failed(format!(
        "the agent at {host} answered HTTP {status}: {tail}"
    ))
}

/// What the reach checks call an agent.
const AN_AGENT: &str = "an agent";

/// POSTs `body` to the agent, once its URL passes the policy's reach checks (where private URLs
/// are forbidden, an https URL on public addresses only); the status and body of its answer.
async fn post(
    http: &reqwest::Client,
    policy: &Policy,
    spec: &AgentSpec,
    sent: &Sent<'_>,
    body: &Value,
) -> Result<(u16, String), String> {
    let url = spec.url.as_deref().unwrap_or_default();
    let host = host_of(url);
    crate::providers::reach::reach_as(url, policy, AN_AGENT)
        .await
        .map_err(|why| format!("the agent at {host} cannot be reached from here: {why}"))?;
    let r = http
        .post(url)
        .headers(headers_of(spec, sent)?)
        .json(body)
        .send()
        .await;
    let r = r.map_err(|e| format!("could not reach the agent at {host}: {}", e.without_url()))?;
    let status = r.status().as_u16();
    let text = r.text().await.map_err(|e| {
        format!(
            "the agent at {host} sent an unreadable answer: {}",
            e.without_url()
        )
    })?;
    Ok((status, text))
}

/// What a hello learnt: the name the agent gives itself, if any.
pub async fn hello(
    http: &reqwest::Client,
    policy: &Policy,
    spec: &AgentSpec,
    sent: &Sent<'_>,
) -> Result<Option<String>, String> {
    let host = host_of(spec.url.as_deref().unwrap_or_default());
    let body = json!({"protocol": PROTOCOL, "type": "hello"});
    let said = post(http, policy, spec, sent, &body);
    let (status, text) = tokio::time::timeout(HELLO_TIMEOUT, said)
        .await
        .map_err(|_| {
            format!(
                "the agent at {host} did not answer within {} s",
                HELLO_TIMEOUT.as_secs()
            )
        })??;
    if !(200..300).contains(&status) {
        // Where shaked serves others its answer never carries another server's body.
        if !policy.private_model_urls {
            return Err(format!("the agent at {host} answered HTTP {status}"));
        }
        let tail: String = text.trim().chars().take(300).collect();
        return Err(format!(
            "the agent at {host} answered HTTP {status}: {tail}"
        ));
    }
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    Ok(v["name"]
        .as_str()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string))
}

impl HttpDriver {
    async fn run_body(&self, run: &AgentRun, token: &str) -> anyhow::Result<Value> {
        let branch = &run.branch;
        let run_id = match &branch.run_id {
            Some(id) => id.clone(),
            None => {
                let records = branch.scoped(&self.store);
                records.branch(&branch.branch_id).await?.run_id
            }
        };
        let ends = crate::external::endpoints(
            &self.agent_base,
            &branch.branch_id,
            &run.spec.id,
            Default::default(),
        );
        let deadline = chrono::Utc::now() + self.timeout;
        Ok(json!({
            "protocol": PROTOCOL,
            "type": "run",
            "run_id": run_id,
            "branch_id": branch.branch_id,
            "agent": run.spec.id,
            "task": super::prompt_of(run),
            "mcp_url": ends.mcp_url,
            "gateway_url": ends.gateway_url,
            "otlp_traces_url": format!("{}/v1/traces", ends.otlp_url),
            "token": token,
            "deadline": deadline.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        }))
    }

    async fn run_agent(&self, run: &AgentRun) -> AgentResult {
        if run.resume.is_some() {
            return AgentResult::failed("an http agent can't resume in the middle of its run");
        }
        self.request(run, None).await.0
    }

    /// One `run` POST for `run` (a turn of a dispatch run with `turn`), with a token good until
    /// it is answered: its result, held to the run's spend limit, and what the agent said.
    pub(super) async fn request(
        &self,
        run: &AgentRun,
        turn: Option<&Value>,
    ) -> (AgentResult, String) {
        let lent = Lent::issue(&run.branch, &run.spec.id);
        let (r, text) = self.call(run, &lent.token, turn).await;
        (held_to_limit(&run.branch.budget, r), text)
    }

    /// The credential the agent's `auth` stands for, read now for the caller the run is for.
    async fn bearer(&self, run: &AgentRun) -> Result<Option<String>, String> {
        let Some(auth) = &run.spec.auth else {
            return Ok(None);
        };
        let read = read_bearer(&self.state, &run.branch.caller, auth).await;
        read.map(Some)
            .map_err(|why| format!("the agent's credential could not be read: {why}"))
    }

    /// POSTs the run to the agent within the run's time, with the credential read now; `None`
    /// when no answer came in time.
    async fn send_run(
        &self,
        run: &AgentRun,
        body: &Value,
    ) -> Option<Result<(u16, String), String>> {
        let scope = crate::layer::secret_scope(self.store.layer().as_ref(), &run.branch.caller);
        let bearer = match self.bearer(run).await {
            Ok(b) => b,
            Err(e) => return Some(Err(e)),
        };
        let sent = Sent {
            scope: &scope,
            bearer: bearer.as_deref(),
        };
        let policy = self.store.layer().policy();
        let post = post(&self.http, policy, &run.spec, &sent, body);
        run.branch.flow.timeout(self.timeout, post).await
    }

    /// The POST and its answer: no answer by the deadline is the agent's failure; a refusal
    /// of one of the run's model calls for its spend limit stops the wait (a budget failure).
    async fn call(
        &self,
        run: &AgentRun,
        token: &str,
        turn: Option<&Value>,
    ) -> (AgentResult, String) {
        let mut body = match self.run_body(run, token).await {
            Ok(b) => b,
            Err(e) => return (AgentResult::failed(format!("{e:#}")), String::new()),
        };
        if let Some(t) = turn {
            body["turn"] = t.clone();
        }
        let host = host_of(run.spec.url.as_deref().unwrap_or_default());
        let started = std::time::Instant::now();
        let waited = tokio::select! {
            w = self.send_run(run, &body) => Some(w),
            () = refused_for_limit(&run.branch.budget) => None,
        };
        let (mut r, text) = match waited {
            None => (AgentResult::failed("over the spend limit"), String::new()),
            Some(None) => {
                let secs = self.timeout.as_secs();
                let why = format!("the agent at {host} did not answer within {secs} s");
                (agent_failed(why), String::new())
            }
            Some(Some(Err(e))) => (AgentResult::failed(e), String::new()),
            Some(Some(Ok((status, text)))) => (answered(&host, status, &text), said(status, &text)),
        };
        r.seconds = started.elapsed().as_secs_f64();
        (r, text)
    }
}

impl Driver for HttpDriver {
    fn run<'a>(&'a self, run: AgentRun) -> Pin<Box<dyn Future<Output = AgentResult> + Send + 'a>> {
        Box::pin(async move { self.run_agent(&run).await })
    }

    fn session(&self, start: session::SessionStart) -> session::Started<'_> {
        let s = super::http_session::HttpSession::new(self.clone(), start);
        Box::pin(async move { Ok::<Box<dyn session::Session>, String>(Box::new(s)) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_dropped_server_answers_that_it_is_shutting_down() {
        let caller = crate::auth::Caller::person();
        let auth = crate::model::AuthRef::Key("k".into());
        let e = read_bearer(&Weak::new(), &caller, &auth).await.unwrap_err();
        assert!(e.contains("server is shutting down"), "{e}");
    }

    #[test]
    fn answers_map_to_results() {
        let ok = answered(
            "a",
            200,
            r#"{"usage": {"input_tokens": 10, "output_tokens": 2}, "cost_usd": 0.01}"#,
        );
        assert!(ok.ok);
        assert_eq!(ok.tokens.total_tokens, 12);
        assert_eq!(
            (ok.cost_usd, ok.cost_source.as_deref()),
            (Some(0.01), Some(COST_SOURCE))
        );
        assert!(answered("a", 204, "").ok);
        assert!(answered("a", 200, "done").ok);
        let said = answered("a", 200, r#"{"ok": false, "error": "no stock"}"#);
        assert_eq!((said.ok, said.failure), (false, Some(FailureKind::Model)));
        assert_eq!(
            said.error.as_deref(),
            Some("the agent says it failed: no stock")
        );
        let broke = answered("agent.example", 502, "Bad gateway");
        assert_eq!((broke.ok, broke.failure), (false, None));
        assert_eq!(
            broke.error.as_deref(),
            Some("the agent at agent.example answered HTTP 502: Bad gateway")
        );
    }

    #[test]
    fn errors_name_the_host_never_the_whole_url() {
        assert_eq!(
            host_of("https://agent.example:8443/run?key=s3cret"),
            "agent.example:8443"
        );
        assert_eq!(host_of("nonsense"), "the agent");
        assert_eq!(bad_url(Some("https://a.example/run")), None);
        assert!(bad_url(Some("ftp://a.example")).is_some());
        assert!(bad_url(Some("  ")).is_some() && bad_url(None).is_some());
    }
}
