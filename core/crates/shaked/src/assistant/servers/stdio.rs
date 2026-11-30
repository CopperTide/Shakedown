//! A server that is a program: started without a shell, in a process group of its own, with a
//! clean environment (`PATH`, `HOME` and what the person set, never shaked's own keys). Messages
//! are one JSON text per line, each line at most [`MAX_RESPONSE`]. Its error output is kept only as
//! a short tail, with the person's values taken out, for error messages. However the connection
//! ends, and when shaked stops, the whole process group is killed.

use std::{
    collections::HashSet,
    process::Stdio as Piped,
    sync::{Arc, Mutex},
};

use futures_util::{future::BoxFuture, FutureExt};
use serde_json::Value;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
};

use super::{client::Transport, Failure, MAX_RESPONSE, MAX_STDERR};
use crate::{auth::tokens::redact_tokens, text::last_bytes};

/// What a value of the person's reads as in a program's error output.
const HIDDEN: &str = "[hidden]";
/// Values shorter than this are left in error output: hiding `1` would hide every digit.
const MIN_HIDDEN: usize = 4;

/// A program that serves MCP over its stdin and stdout.
pub struct Stdio {
    // Only held, and dropped first, so the group dies before the pipes close.
    _group: Group,
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    stderr: Tail,
    /// Until the program closes its stderr.
    stderr_read: Option<tokio::task::JoinHandle<()>>,
    queued: std::collections::VecDeque<Value>,
}

/// How long the end of a program's output and its exit are waited for, for an error message.
const LAST_WORDS: std::time::Duration = std::time::Duration::from_millis(500);

/// The process groups of the programs a pool started. When shaked stops, they are all killed,
/// also one in the middle of a call, which the pool doesn't hold then.
#[derive(Clone, Default)]
pub struct Groups(Arc<Mutex<HashSet<u32>>>);

impl Groups {
    fn ids(&self) -> std::sync::MutexGuard<'_, HashSet<u32>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Kills every group still running.
    pub fn kill_all(&self) {
        let ids: Vec<u32> = self.ids().drain().collect();
        ids.into_iter().for_each(kill);
    }
}

/// Kills a process group when dropped: on every way a connection ends. A group already killed
/// is not signalled again, since its id may be another's by then.
struct Group {
    pid: Option<u32>,
    groups: Groups,
}

impl Group {
    fn of(pid: Option<u32>, groups: &Groups) -> Group {
        let pid = pid.filter(|p| libc::pid_t::try_from(*p).is_ok_and(|p| p > 0));
        if let Some(pid) = pid {
            groups.ids().insert(pid);
        }
        let groups = groups.clone();
        Group { pid, groups }
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(pid) = self.pid.filter(|p| self.groups.ids().remove(p)) {
            kill(pid);
        }
    }
}

fn kill(group: u32) {
    // SAFETY: killpg only sends a signal; the group is the one the program leads.
    unsafe { libc::killpg(group as libc::pid_t, libc::SIGKILL) };
}

/// The end of a program's error output, with the person's values hidden.
#[derive(Clone)]
struct Tail {
    kept: Arc<Mutex<Vec<u8>>>,
    hidden: Arc<Vec<String>>,
}

impl Tail {
    fn take_in(&self, bytes: &[u8]) {
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        kept.extend_from_slice(bytes);
        // Twice what is shown, so a value cut at the start is never shown in part.
        let over = kept.len().saturating_sub(2 * MAX_STDERR);
        kept.drain(..over);
    }

    /// The last [`MAX_STDERR`] bytes, the person's values and shaked's tokens hidden.
    fn said(&self) -> String {
        let kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        let mut text = String::from_utf8_lossy(&kept).into_owned();
        for value in self.hidden.iter().filter(|v| v.len() >= MIN_HIDDEN) {
            text = text.replace(value.as_str(), HIDDEN);
        }
        let text = redact_tokens(&text);
        last_bytes(text.trim(), MAX_STDERR).to_string()
    }
}

impl Stdio {
    /// Starts `command` with `args`, and `env` besides `PATH` and `HOME`, its process group one
    /// of `groups`.
    pub fn start(
        command: &str,
        args: &[String],
        env: &[(String, String)],
        groups: &Groups,
    ) -> Result<Stdio, Failure> {
        let started = command_for(command, args, env).spawn();
        let mut child = started
            .map_err(|e| Failure::NotSent(format!("{command:?} could not be started: {e}")))?;
        let _group = Group::of(child.id(), groups);
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(stdin), Some(stdout), Some(stderr)) = pipes else {
            return Err(Failure::NotSent(
                "the program's pipes could not be opened".into(),
            ));
        };
        let hidden = env.iter().map(|(_, v)| v.clone()).collect();
        let tail = Tail {
            kept: Arc::default(),
            hidden: Arc::new(hidden),
        };
        let stderr_read = Some(tokio::spawn(keep_tail(stderr, tail.clone())));
        Ok(Stdio {
            _group,
            child,
            stdin,
            stdout: BufReader::new(stdout),
            stderr: tail,
            stderr_read,
            queued: Default::default(),
        })
    }

    async fn write(&mut self, message: &Value) -> Result<(), Failure> {
        // Compact JSON has no line breaks, so a message is one line.
        let mut line = message.to_string().into_bytes();
        line.push(b'\n');
        let written = async {
            self.stdin.write_all(&line).await?;
            self.stdin.flush().await
        };
        match written.await {
            Ok(()) => Ok(()),
            Err(_) => Err(Failure::NotSent(self.ended().await)),
        }
    }

    async fn read(&mut self) -> Result<Value, Failure> {
        loop {
            if let Some(message) = self.queued.pop_front() {
                return Ok(message);
            }
            let line = match bounded_line(&mut self.stdout).await {
                Ok(Some(line)) => line,
                Ok(None) => return Err(Failure::Lost(self.ended().await)),
                Err(why) => return Err(Failure::Lost(why)),
            };
            // A line that isn't JSON (a program that logs to stdout) is no message: skip it.
            match serde_json::from_slice::<Value>(&line) {
                Ok(Value::Array(all)) => self.queued.extend(all),
                Ok(one) => self.queued.push_back(one),
                Err(_) => continue,
            }
        }
    }

    /// That the program ended, how, and the end of what it said on stderr, which may still be
    /// on its way.
    async fn ended(&mut self) -> String {
        if let Some(reading) = self.stderr_read.take() {
            let _ = tokio::time::timeout(LAST_WORDS, reading).await;
        }
        let status = match tokio::time::timeout(LAST_WORDS, self.child.wait()).await {
            Ok(Ok(status)) => format!(" ({status})"),
            _ => String::new(),
        };
        let said = self.stderr.said();
        match said.is_empty() {
            true => format!("the server's program ended{status}"),
            false => format!("the server's program ended{status}. Its last output: {said}"),
        }
    }
}

/// The command that starts the program: no shell, its own process group, piped, and only
/// `PATH`, `HOME` and `env` in its environment.
fn command_for(command: &str, args: &[String], env: &[(String, String)]) -> Command {
    let mut cmd = Command::new(command);
    cmd.args(args).env_clear();
    for name in ["PATH", "HOME"] {
        cmd.envs(parts::settings::passed(name));
    }
    cmd.envs(env.iter().map(|(k, v)| (k, v)));
    cmd.stdin(Piped::piped())
        .stdout(Piped::piped())
        .stderr(Piped::piped());
    cmd.process_group(0).kill_on_drop(true);
    cmd
}

impl Transport for Stdio {
    fn send<'a>(&'a mut self, message: &'a Value) -> BoxFuture<'a, Result<(), Failure>> {
        self.write(message).boxed()
    }

    fn next(&mut self) -> BoxFuture<'_, Result<Value, Failure>> {
        self.read().boxed()
    }

    fn agreed(&mut self, _version: &str) {}
}

/// Keeps the end of what the program writes to stderr, until it closes it.
async fn keep_tail(mut stderr: tokio::process::ChildStderr, tail: Tail) {
    let mut buf = [0u8; 4096];
    while let Ok(n @ 1..) = stderr.read(&mut buf).await {
        tail.take_in(&buf[..n]);
    }
}

/// The next line, without its line break; `None` at the end. A line over [`MAX_RESPONSE`] is
/// refused before more of it is read.
async fn bounded_line(
    reader: &mut (impl tokio::io::AsyncBufRead + Unpin),
) -> Result<Option<Vec<u8>>, String> {
    let mut line = vec![];
    loop {
        let buf = reader
            .fill_buf()
            .await
            .map_err(|e| format!("reading the program's output failed: {e}"))?;
        if buf.is_empty() {
            return Ok((!line.is_empty()).then_some(line));
        }
        let (part, used, whole) = match buf.iter().position(|b| *b == b'\n') {
            Some(at) => (&buf[..at], at + 1, true),
            None => (buf, buf.len(), false),
        };
        line.extend_from_slice(part);
        reader.consume(used);
        if line.len() > MAX_RESPONSE {
            return Err(format!(
                "the server sent a line over {} MB, the most that is read",
                MAX_RESPONSE / 1024 / 1024
            ));
        }
        if whole {
            return Ok(Some(line));
        }
    }
}

#[cfg(test)]
mod tests;
