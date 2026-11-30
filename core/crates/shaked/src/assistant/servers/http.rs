//! Streamable HTTP (MCP 2025-06-18): each message is a POST. A request is answered with one JSON
//! message, or with an event stream that may carry the server's own requests before the answer.
//! The server may give a session id on `initialize`, which goes with every later message, as does
//! the agreed version. A 404 to a message with a session id means the session is gone.
//!
//! What a status says of a request that may have run ([`turned_away`]): a 4xx whose meaning is
//! that the request was turned away before it was handled (400, 401, 403, 404, 405, 406, 413,
//! 415, 422, 429) refuses it. A proxy between shaked and the server can't change that: one that
//! passed the request on would pass the server's own answer back, and one that answers these
//! itself (a sign-in at a gateway, a body too large, a rate limit) did so before passing it on.
//! Every other status leaves the request's outcome unknown: a 5xx (a gateway's 502 or 504 may
//! come after the server ran it), and 4xx such as 408, 409 or 410, which a server may send
//! after it began.

use std::collections::VecDeque;

use futures_util::{future::BoxFuture, FutureExt};
use reqwest::{
    header::{HeaderName, HeaderValue, ACCEPT, CONTENT_LENGTH, CONTENT_TYPE},
    StatusCode, Url,
};
use serde_json::Value;

use super::{
    client::Transport,
    hide::{Cut, Hider},
    Failure, MAX_RESPONSE,
};
use crate::{layer::Policy, providers::reach, text::one_line};

const SESSION: &str = "mcp-session-id";
const VERSION: &str = "mcp-protocol-version";
/// The most redirects followed, all within the server's origin.
const MAX_REDIRECTS: usize = 5;
/// The most of an error's body that is read, in bytes, and the most of it in a message.
const MAX_ERROR_BODY: usize = 1_024;
const MAX_SHOWN_BODY: usize = 300;

/// The client every HTTP server is reached with: guarded like every client that carries a URL a
/// person gave, and never redirected away from the server's origin, where its secret would go.
pub fn client(policy: &Policy) -> reqwest::Client {
    let checked = *policy;
    let same_origin = reqwest::redirect::Policy::custom(move |attempt| {
        let first = attempt.previous().first().map(Url::origin);
        match () {
            _ if attempt.previous().len() >= MAX_REDIRECTS => {
                attempt.error(format!("more than {MAX_REDIRECTS} redirects"))
            }
            _ if first != Some(attempt.url().origin()) => {
                attempt.error("a redirect to another origin was refused")
            }
            _ => match reach::reachable_as(attempt.url(), &checked, "a tool server") {
                Ok(()) => attempt.follow(),
                Err(why) => attempt.error(format!("a redirect was refused: {why}")),
            },
        }
    });
    let builder = reqwest::Client::builder().connect_timeout(std::time::Duration::from_secs(10));
    (reach::guard(builder, policy).redirect(same_origin))
        .build()
        .expect("http client")
}

/// One server over HTTP.
pub struct Http {
    client: reqwest::Client,
    url: Url,
    /// The header the secret goes in, and its value.
    secret: Option<(HeaderName, HeaderValue)>,
    /// Hides the secret in what the server says, before it is cut.
    hider: Hider,
    session: Option<HeaderValue>,
    version: Option<HeaderValue>,
    reading: Reading,
}

impl Http {
    /// A connection to `url`; nothing is sent yet.
    pub fn new(
        client: reqwest::Client,
        url: &str,
        policy: &Policy,
        secret: Option<(&str, &[u8])>,
    ) -> Result<Http, Failure> {
        let not_sent = |why: String| Failure::NotSent(why);
        let url = Url::parse(url).map_err(|e| not_sent(format!("its URL isn't one: {e}")))?;
        reach::reachable_as(&url, policy, "a tool server").map_err(not_sent)?;
        let value = secret.map(|(_, v)| String::from_utf8_lossy(v).into_owned());
        let hider = Hider::of(value.as_deref());
        let secret = secret.map(header).transpose().map_err(not_sent)?;
        Ok(Http {
            client,
            url,
            secret,
            hider,
            session: None,
            version: None,
            reading: Reading::default(),
        })
    }

    async fn post(&mut self, message: &Value) -> Result<(), Failure> {
        let request = message.get("method").is_some() && message.get("id").is_some();
        let response = self.sent(message).await?;
        let status = response.status();
        if status == StatusCode::NOT_FOUND && self.session.is_some() {
            return Err(Failure::Expired);
        }
        if !status.is_success() {
            return Err(refused(response, &self.hider).await);
        }
        if message["method"] == "initialize" {
            self.session = response.headers().get(SESSION).cloned();
        }
        if request {
            self.reading = Reading::of(response)?;
        }
        Ok(())
    }

    async fn sent(&self, message: &Value) -> Result<reqwest::Response, Failure> {
        let mut post = (self.client.post(self.url.clone()))
            .header(ACCEPT, "application/json, text/event-stream")
            .header(CONTENT_TYPE, "application/json")
            .body(message.to_string());
        let optional = [(SESSION, &self.session), (VERSION, &self.version)];
        for (name, value) in optional {
            if let Some(value) = value {
                post = post.header(name, value.clone());
            }
        }
        if let Some((name, value)) = &self.secret {
            post = post.header(name.clone(), value.clone());
        }
        post.send().await.map_err(|e| match e.is_connect() {
            true => Failure::NotSent(format!("the server can't be reached: {}", short(e))),
            false => Failure::Lost(format!("the connection broke: {}", short(e))),
        })
    }
}

impl Transport for Http {
    fn send<'a>(&'a mut self, message: &'a Value) -> BoxFuture<'a, Result<(), Failure>> {
        self.post(message).boxed()
    }

    fn next(&mut self) -> BoxFuture<'_, Result<Value, Failure>> {
        self.reading.next().boxed()
    }

    fn agreed(&mut self, version: &str) {
        self.version = HeaderValue::from_str(version).ok();
    }
}

/// The secret's header, marked so that it is never shown.
fn header((name, value): (&str, &[u8])) -> Result<(HeaderName, HeaderValue), String> {
    let name = HeaderName::try_from(name)
        .map_err(|_| format!("{name:?} can't be the name of a header: change it"))?;
    let mut value = HeaderValue::from_bytes(value)
        .map_err(|_| "the secret can't be sent in a header: set it again".to_string())?;
    value.set_sensitive(true);
    Ok((name, value))
}

/// `e` without the URL, which may carry a credential. It holds no header or body, so no secret.
fn short(e: reqwest::Error) -> String {
    let e = e.without_url().to_string();
    one_line(&e, 200)
}

/// An answer that isn't a success: its status, and the start of its body, hidden before it is
/// cut. Only the start is read; dropping the answer closes its connection. Refused when the
/// status turned the request away ([`turned_away`]), else its outcome is unknown.
async fn refused(response: reqwest::Response, hider: &Hider) -> Failure {
    let status = response.status();
    let body = start_of(response, hider).await;
    let what = match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            " (check the server's secret and its header in Settings › Assistant)"
        }
        _ => "",
    };
    let why = format!(
        "the server answered HTTP {status}{what}: {}",
        one_line(&body, MAX_SHOWN_BODY)
    );
    match turned_away(status) {
        true => Failure::Refused(why),
        false => Failure::Lost(why),
    }
}

/// The first [`MAX_ERROR_BODY`] bytes of `response`'s body, hidden: when there was more, the
/// part of a value at the cut is hidden too.
async fn start_of(mut response: reqwest::Response, hider: &Hider) -> String {
    let mut body = vec![];
    while body.len() < MAX_ERROR_BODY {
        match response.chunk().await {
            Ok(Some(chunk)) => body.extend_from_slice(&chunk),
            _ => break,
        }
    }
    let read_whole = body.len() < MAX_ERROR_BODY;
    body.truncate(MAX_ERROR_BODY);
    let body = String::from_utf8_lossy(&body);
    match read_whole {
        true => hider.text(&body),
        false => hider.window(&body, Cut::End),
    }
}

/// True for a status that means the request was turned away before it was handled (see the
/// module's notes).
fn turned_away(status: StatusCode) -> bool {
    matches!(
        status.as_u16(),
        400 | 401 | 403 | 404 | 405 | 406 | 413 | 415 | 422 | 429
    )
}

/// What the server sends back for the last request: what was read of it, and the rest.
#[derive(Default)]
struct Reading {
    response: Option<reqwest::Response>,
    stream: bool,
    read: usize,
    body: Vec<u8>,
    events: Events,
    messages: VecDeque<Value>,
}

impl Reading {
    fn of(response: reqwest::Response) -> Result<Reading, Failure> {
        let kind = response.headers().get(CONTENT_TYPE);
        let kind = kind.and_then(|k| k.to_str().ok()).unwrap_or_default();
        let stream = match kind.split(';').next().map(str::trim) {
            Some("text/event-stream") => true,
            Some("application/json") => false,
            // A success in a form that can't be read: the request may have run.
            _ => {
                return Err(Failure::Lost(format!(
                    "the server answered with {:?}, not JSON or an event stream",
                    one_line(kind, 100)
                )))
            }
        };
        let length = response.headers().get(CONTENT_LENGTH);
        let length = length.and_then(|l| l.to_str().ok()?.parse::<usize>().ok());
        if length.is_some_and(|l| l > MAX_RESPONSE) {
            return Err(too_big());
        }
        Ok(Reading {
            response: Some(response),
            stream,
            ..Reading::default()
        })
    }

    async fn next(&mut self) -> Result<Value, Failure> {
        loop {
            if let Some(message) = self.messages.pop_front() {
                return Ok(message);
            }
            let Some(response) = self.response.as_mut() else {
                return Err(Failure::Lost(
                    "the server ended its answer without the reply".into(),
                ));
            };
            let chunk = response.chunk().await;
            let broke = |e| Failure::Lost(format!("the answer broke off: {}", short(e)));
            self.took(chunk.map_err(broke)?)?;
        }
    }

    /// Takes in the next part of the answer; `None` when it ended.
    fn took(&mut self, chunk: Option<bytes::Bytes>) -> Result<(), Failure> {
        let Some(chunk) = chunk else {
            self.response = None;
            let rest = std::mem::take(&mut self.body);
            return match self.stream {
                true => Ok(()),
                false => self.messages_in(&rest),
            };
        };
        self.read += chunk.len();
        if self.read > MAX_RESPONSE {
            self.response = None;
            return Err(too_big());
        }
        if !self.stream {
            self.body.extend_from_slice(&chunk);
            return Ok(());
        }
        let events = self.events.feed(&chunk);
        (events.iter()).try_for_each(|data| self.messages_in(data.as_bytes()))
    }

    /// The messages of one JSON text: one, or a batch.
    fn messages_in(&mut self, text: &[u8]) -> Result<(), Failure> {
        let parsed: Value = serde_json::from_slice(text)
            .map_err(|e| Failure::Refused(format!("the server sent what isn't JSON: {e}")))?;
        match parsed {
            Value::Array(all) => self.messages.extend(all),
            one => self.messages.push_back(one),
        }
        Ok(())
    }
}

/// An answer too big to read: the request may have run.
fn too_big() -> Failure {
    Failure::Lost(format!(
        "the server's answer is over {} MB, the most that is read",
        MAX_RESPONSE / 1024 / 1024
    ))
}

/// Server-sent events, read as they come: the data of each whole event.
#[derive(Default)]
struct Events {
    line: Vec<u8>,
    data: Vec<String>,
}

impl Events {
    /// Takes `bytes` in; the data of each event they complete.
    fn feed(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut done = vec![];
        for &b in bytes {
            if b != b'\n' {
                self.line.push(b);
                continue;
            }
            let line = std::mem::take(&mut self.line);
            let line = String::from_utf8_lossy(&line);
            let line = line.strip_suffix('\r').unwrap_or(&line);
            match line.split_once(':') {
                _ if line.is_empty() && !self.data.is_empty() => {
                    done.push(std::mem::take(&mut self.data).join("\n"))
                }
                Some(("data", value)) => {
                    let value = value.strip_prefix(' ').unwrap_or(value);
                    self.data.push(value.to_string())
                }
                // Comments, `event`, `id` and `retry` say nothing a reply needs.
                _ => {}
            }
        }
        done
    }
}

#[cfg(test)]
mod tests;
