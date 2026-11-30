//! A server that is a program: started without a shell, in a process group and an empty folder
//! of its own ([`group`]), with a clean environment (`PATH`, `HOME` and what the person set,
//! never shaked's own keys). Messages are one JSON text per line, each line at most
//! [`MAX_RESPONSE`]. Its error output is kept only as a short tail, with the server's secret
//! values hidden, for error messages. However the connection ends, and when shaked stops, the
//! whole process group is killed.

mod group;

use std::{
    collections::VecDeque,
    ffi::OsString,
    path::{Path, PathBuf},
    process::Stdio as Piped,
    sync::{Arc, Mutex},
    time::Duration,
};

use futures_util::{future::BoxFuture, FutureExt};
use serde_json::Value;
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
};

pub use group::{stopping, Groups};

use super::{
    client::Transport,
    hide::{Cut, Hider},
    Failure, MAX_RESPONSE, MAX_STDERR,
};
use crate::text::last_bytes;
use group::Group;

/// How long the end of a program's output and its exit are waited for, for an error message.
const LAST_WORDS: Duration = Duration::from_millis(500);

/// A program that serves MCP over its stdin and stdout.
pub struct Stdio {
    // Dropped first, so the group dies before the pipes close.
    group: Group,
    child: Child,
    stdin: ChildStdin,
    stdout: Lines<BufReader<ChildStdout>>,
    stderr: Tail,
    /// Until the program closes its stderr.
    stderr_read: Option<tokio::task::JoinHandle<()>>,
    queued: VecDeque<Value>,
}

/// The end of a program's error output, with the server's secret values hidden.
#[derive(Clone)]
struct Tail {
    kept: Arc<Mutex<Kept>>,
    hider: Hider,
}

/// The end of the output, and whether its start was cut off.
#[derive(Default)]
struct Kept {
    bytes: Vec<u8>,
    cut: bool,
}

/// The most of a starting program's last line said in an error, in bytes.
const MAX_PROGRESS: usize = 300;

impl Tail {
    fn take_in(&self, bytes: &[u8]) {
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        kept.bytes.extend_from_slice(bytes);
        let over = kept.bytes.len().saturating_sub(2 * MAX_STDERR);
        kept.bytes.drain(..over);
        kept.cut |= over > 0;
    }

    /// The last [`MAX_STDERR`] bytes, hidden before they are cut. When the start of what is
    /// kept was cut off, the part of a value there is hidden too.
    fn said(&self) -> String {
        let kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        let text = self.hidden(&kept.bytes, kept.cut);
        last_bytes(text.trim(), MAX_STDERR).to_string()
    }

    /// Its last whole line, as a program that starts says how far it got. A line it is still
    /// writing may end in the start of a value, which can't be told from other text yet.
    fn last_line(&self) -> Option<String> {
        let kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        let whole = kept.bytes.iter().rposition(|b| *b == b'\n')?;
        let text = self.hidden(&kept.bytes[..whole], kept.cut);
        let line = text.lines().map(str::trim).rfind(|l| !l.is_empty())?;
        Some(last_bytes(line, MAX_PROGRESS).to_string())
    }

    /// `bytes` of the output as text, hidden; when its start was `cut` off, the part of a
    /// value there too.
    fn hidden(&self, bytes: &[u8], cut: bool) -> String {
        let text = String::from_utf8_lossy(bytes);
        match cut {
            true => self.hider.window(&text, Cut::Start),
            false => self.hider.text(&text),
        }
    }
}

impl Stdio {
    /// Starts `command` with `args`, and `env` besides `PATH` and `HOME`, in a folder of its
    /// own, its process group one of `groups`. `hider` hides the values in its error output.
    pub fn start(
        command: &str,
        args: &[String],
        env: &[(String, String)],
        hider: &Hider,
        groups: &Groups,
    ) -> Result<Stdio, Failure> {
        if groups.stopping() {
            return Err(stopping());
        }
        let folder = group::folder()?;
        let started = command_for(command, args, env, folder.path()).spawn();
        let mut child = started.map_err(|e| not_started(command, e))?;
        let group = Group::of(child.id(), folder, groups)?;
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(stdin), Some(stdout), Some(stderr)) = pipes else {
            return Err(Failure::NotSent(
                "the program's pipes could not be opened".into(),
            ));
        };
        let tail = Tail {
            kept: Arc::default(),
            hider: hider.clone(),
        };
        let stderr_read = Some(tokio::spawn(keep_tail(stderr, tail.clone())));
        Ok(Stdio {
            group,
            child,
            stdin,
            stdout: Lines::new(BufReader::new(stdout)),
            stderr: tail,
            stderr_read,
            queued: VecDeque::new(),
        })
    }

    async fn write(&mut self, message: &Value) -> Result<(), Failure> {
        // Compact JSON has no line breaks, so a message is one line.
        let mut line = message.to_string().into_bytes();
        line.push(b'\n');
        match self.write_reading(&line).await {
            Ok(()) => Ok(()),
            // The program closed its end: it can't have read the whole line, nor act on it.
            Err(_) => Err(Failure::NotSent(self.ended().await)),
        }
    }

    /// Writes `line`, reading what the program writes meanwhile. One that writes before it reads
    /// again would otherwise wait for us while we wait for it.
    async fn write_reading(&mut self, line: &[u8]) -> std::io::Result<()> {
        let (stdin, stdout, queued) = (&mut self.stdin, &mut self.stdout, &mut self.queued);
        let mut writing = std::pin::pin!(async move {
            stdin.write_all(line).await?;
            stdin.flush().await
        });
        loop {
            tokio::select! {
                done = &mut writing => return done,
                read = stdout.next() => match read {
                    Ok(Some(line)) => queue(queued, &line),
                    // Its end, or a line too long, is read again after the write.
                    Ok(None) | Err(_) => return writing.await,
                },
            }
        }
    }

    async fn read(&mut self) -> Result<Value, Failure> {
        loop {
            if let Some(message) = self.queued.pop_front() {
                return Ok(message);
            }
            match self.stdout.next().await {
                Ok(Some(line)) => queue(&mut self.queued, &line),
                Ok(None) => return Err(Failure::Lost(self.ended().await)),
                Err(why) => return Err(Failure::Lost(why)),
            }
        }
    }

    /// That the program ended, how, and the end of what it said on stderr, which may still be
    /// on its way. Its group is killed before it is reaped (see [`Group::kill`]).
    async fn ended(&mut self) -> String {
        if let Some(reading) = self.stderr_read.take() {
            let _ = tokio::time::timeout(LAST_WORDS, reading).await;
        }
        self.group.kill();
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

/// The messages of one line of the program's. A line that isn't JSON (a program that logs to
/// stdout) is no message: it is skipped.
fn queue(queued: &mut VecDeque<Value>, line: &[u8]) {
    match serde_json::from_slice::<Value>(line) {
        Ok(Value::Array(all)) => queued.extend(all),
        Ok(one) => queued.push_back(one),
        Err(_) => {}
    }
}

/// Why `command` didn't start, and what a command may be.
fn not_started(command: &str, e: std::io::Error) -> Failure {
    Failure::NotSent(match e.kind() {
        std::io::ErrorKind::NotFound => format!(
            "{command:?} wasn't found. A command is the name of a program found in PATH, such as \
             `npx`, or an absolute path such as /usr/local/bin/server"
        ),
        _ => format!("{command:?} could not be started: {e}"),
    })
}

/// The command that starts the program: no shell, its own process group and `folder`, piped,
/// and only `PATH`, `HOME` and `env` in its environment. Nothing resolves against shaked's
/// working folder: a relative folder of `PATH`, or a relative `HOME`, would be found in the
/// program's.
fn command_for(command: &str, args: &[String], env: &[(String, String)], folder: &Path) -> Command {
    let mut cmd = Command::new(command);
    cmd.args(args).env_clear().current_dir(folder);
    let path = parts::settings::var_os("PATH").and_then(|p| absolute_only(&p));
    let home = parts::settings::var_os("HOME").filter(|h| Path::new(h).is_absolute());
    cmd.envs(path.map(|p| ("PATH", p)));
    cmd.envs(home.map(|h| ("HOME", h)));
    cmd.envs(env.iter().map(|(k, v)| (k, v)));
    cmd.stdin(Piped::piped())
        .stdout(Piped::piped())
        .stderr(Piped::piped());
    cmd.process_group(0).kill_on_drop(true);
    cmd
}

/// The absolute folders of `path`; `None` when it has none.
fn absolute_only(path: &OsString) -> Option<OsString> {
    let folders: Vec<PathBuf> = std::env::split_paths(path)
        .filter(|p| p.is_absolute())
        .collect();
    let joined = std::env::join_paths(folders).ok()?;
    (!joined.is_empty()).then_some(joined)
}

impl Transport for Stdio {
    fn send<'a>(&'a mut self, message: &'a Value) -> BoxFuture<'a, Result<(), Failure>> {
        self.write(message).boxed()
    }

    fn next(&mut self) -> BoxFuture<'_, Result<Value, Failure>> {
        self.read().boxed()
    }

    fn agreed(&mut self, _version: &str) {}

    fn progress(&self) -> Option<String> {
        self.stderr.last_line()
    }
}

/// Keeps the end of what the program writes to stderr, until it closes it.
async fn keep_tail(mut stderr: tokio::process::ChildStderr, tail: Tail) {
    let mut buf = [0u8; 4096];
    while let Ok(n @ 1..) = stderr.read(&mut buf).await {
        tail.take_in(&buf[..n]);
    }
}

/// A program's output, a line at a time. A line read in part is kept, so a read may stop at
/// any point and go on later.
struct Lines<R> {
    reader: R,
    line: Vec<u8>,
    /// Why the output can't be read on; every read after says so.
    broken: Option<String>,
}

impl<R: AsyncBufRead + Unpin> Lines<R> {
    fn new(reader: R) -> Lines<R> {
        Lines {
            reader,
            line: vec![],
            broken: None,
        }
    }

    /// The next line, without its line break; `None` at the end. A line over [`MAX_RESPONSE`]
    /// is refused before more of it is read.
    async fn next(&mut self) -> Result<Option<Vec<u8>>, String> {
        loop {
            if let Some(why) = &self.broken {
                return Err(why.clone());
            }
            let buf = self.reader.fill_buf().await;
            let buf = buf.map_err(|e| format!("reading the program's output failed: {e}"))?;
            if buf.is_empty() {
                let rest = std::mem::take(&mut self.line);
                return Ok((!rest.is_empty()).then_some(rest));
            }
            let (part, used, whole) = match buf.iter().position(|b| *b == b'\n') {
                Some(at) => (&buf[..at], at + 1, true),
                None => (buf, buf.len(), false),
            };
            self.line.extend_from_slice(part);
            self.reader.consume(used);
            if self.line.len() > MAX_RESPONSE {
                self.line = vec![];
                self.broken = Some(format!(
                    "the server sent a line over {} MB, the most that is read",
                    MAX_RESPONSE / 1024 / 1024
                ));
            } else if whole {
                return Ok(Some(std::mem::take(&mut self.line)));
            }
        }
    }
}

#[cfg(test)]
mod tests;
