//! The servers in use. A server is started (or its session begun) when first used, and stopped
//! after [`IDLE`], when its settings change, when it is deleted and when shaked stops. Its tools
//! are kept for [`TOOLS_KEPT`]. One request at a time goes to each server.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock, Weak},
    time::{Duration, Instant},
};

use futures_util::FutureExt;
use serde_json::Value;
use tokio::sync::MutexGuard;
use uuid::Uuid;

use super::{
    client::{Client, Connect, Transport},
    http::{self, Http},
    stdio::{stopping, Groups, Stdio},
    Failure, Listed, Reach, Spec, IDLE, MAX_CALL, TOOLS_KEPT,
};
use crate::layer::Policy;

/// How often idle servers are looked for.
const SWEEP: Duration = Duration::from_secs(30);
/// The longest a request waits for the one before it to the same server, which takes at most
/// as long.
const MAX_WAIT: Duration = MAX_CALL;

#[derive(Default)]
pub struct Pool {
    inner: Arc<Inner>,
}

#[derive(Default)]
struct Inner {
    live: Mutex<HashMap<Uuid, Arc<Entry>>>,
    http: OnceLock<reqwest::Client>,
    sweeping: OnceLock<()>,
    /// The programs started, also those in the middle of a call.
    groups: Groups,
}

/// One server in use.
struct Entry {
    version: i64,
    client: tokio::sync::Mutex<Client>,
    used: Mutex<Instant>,
    tools: Mutex<Option<(Instant, Listed)>>,
}

impl Entry {
    fn touch(&self) {
        *self.used.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
    }

    fn idle(&self) -> bool {
        let used = *self.used.lock().unwrap_or_else(|e| e.into_inner());
        used.elapsed() >= IDLE && self.client.try_lock().is_ok()
    }

    fn kept_tools(&self) -> Option<Listed> {
        let kept = self.tools.lock().unwrap_or_else(|e| e.into_inner());
        let fresh = kept.as_ref().filter(|(at, _)| at.elapsed() < TOOLS_KEPT);
        fresh.map(|(_, listed)| listed.clone())
    }

    /// The client, once the request before is done, waiting at most `wait`.
    async fn client(&self, wait: Duration) -> Result<MutexGuard<'_, Client>, Failure> {
        let locked = tokio::time::timeout(wait, self.client.lock()).await;
        locked.map_err(|_| {
            Failure::NotSent(format!(
                "the server was busy with another request for {} seconds: try again later",
                wait.as_secs()
            ))
        })
    }
}

impl Pool {
    fn live(&self) -> std::sync::MutexGuard<'_, HashMap<Uuid, Arc<Entry>>> {
        self.inner.live.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The tools of `spec`'s server: those kept, unless `fresh` or they are older than
    /// [`TOOLS_KEPT`]. A server that isn't running yet may take `start` to start.
    pub async fn tools(
        &self,
        policy: &Policy,
        spec: Spec,
        (fresh, start): (bool, Duration),
    ) -> Result<Listed, Failure> {
        let entry = self.entry(policy, spec);
        if let Some(kept) = entry.kept_tools().filter(|_| !fresh) {
            return Ok(kept);
        }
        let listed = entry.client(MAX_WAIT).await?.tools(start).await;
        entry.touch();
        let listed = listed?;
        let mut kept = entry.tools.lock().unwrap_or_else(|e| e.into_inner());
        *kept = Some((Instant::now(), listed.clone()));
        Ok(listed)
    }

    /// Calls `tool` of `spec`'s server once.
    pub async fn call(
        &self,
        policy: &Policy,
        spec: Spec,
        tool: &str,
        arguments: &Value,
    ) -> Result<Value, Failure> {
        let entry = self.entry(policy, spec);
        let done = entry.client(MAX_WAIT).await?.call(tool, arguments).await;
        entry.touch();
        done
    }

    /// Stops server `id`, if it is in use: its settings changed, or it was deleted.
    pub fn forget(&self, id: Uuid) {
        self.live().remove(&id);
    }

    /// Stops every server: shaked stops. A program in the middle of a call is killed too.
    pub fn stop_all(&self) {
        self.live().clear();
        self.inner.groups.kill_all();
    }

    /// The server of `spec` in use, started anew when its settings changed.
    fn entry(&self, policy: &Policy, spec: Spec) -> Arc<Entry> {
        self.sweep();
        let (id, version) = (spec.id, spec.version);
        let mut live = self.live();
        if let Some(entry) = live.get(&id).filter(|e| e.version == version) {
            entry.touch();
            return entry.clone();
        }
        let hider = spec.hider();
        let client = Client::new(self.connector(policy, Arc::new(spec))).hiding(hider);
        let entry = Arc::new(Entry {
            version,
            client: tokio::sync::Mutex::new(client),
            used: Mutex::new(Instant::now()),
            tools: Mutex::new(None),
        });
        // One of an older version is dropped here, which stops it.
        live.insert(id, entry.clone());
        entry
    }

    /// How a new connection to the server of `spec` is made.
    fn connector(&self, policy: &Policy, spec: Arc<Spec>) -> Connect {
        let http = self.inner.http.get_or_init(|| http::client(policy)).clone();
        let (policy, groups) = (*policy, self.inner.groups.clone());
        Box::new(move || {
            let (spec, http, groups) = (spec.clone(), http.clone(), groups.clone());
            async move { connect(&spec, http, &policy, &groups) }.boxed()
        })
    }

    /// Stops idle servers every [`SWEEP`], from the first use on, for as long as the pool is.
    fn sweep(&self) {
        let pool: Weak<Inner> = Arc::downgrade(&self.inner);
        self.inner.sweeping.get_or_init(|| {
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(SWEEP).await;
                    let Some(inner) = pool.upgrade() else { return };
                    let mut live = inner.live.lock().unwrap_or_else(|e| e.into_inner());
                    live.retain(|_, entry| !entry.idle());
                }
            });
        });
    }
}

/// A new connection to the server of `spec`; none once shaked is stopping.
fn connect(
    spec: &Spec,
    http: reqwest::Client,
    policy: &Policy,
    groups: &Groups,
) -> Result<Box<dyn Transport>, Failure> {
    if groups.stopping() {
        return Err(stopping());
    }
    Ok(match &spec.reach {
        Reach::Http { url, header } => {
            let secret = (header.as_deref()).zip(spec.secret.as_deref().map(|s| &**s));
            Box::new(Http::new(http, url, policy, secret)?)
        }
        Reach::Stdio { command, args, env } => {
            Box::new(Stdio::start(command, args, env, &spec.hider(), groups)?)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An entry used `used` ago, whose tools were listed `listed` ago.
    fn entry(used: Duration, listed: Duration) -> Entry {
        let nowhere: Connect = Box::new(|| async { Err(Failure::NotSent("none".into())) }.boxed());
        let ago = |d| Instant::now().checked_sub(d).unwrap();
        Entry {
            version: 1,
            client: tokio::sync::Mutex::new(Client::new(nowhere)),
            used: Mutex::new(ago(used)),
            tools: Mutex::new(Some((ago(listed), Listed::default()))),
        }
    }

    #[test]
    fn tools_are_kept_ten_minutes_and_a_server_stops_after_five_idle_ones() {
        let minute = Duration::from_secs(60);
        let recent = entry(4 * minute, 9 * minute);
        assert!(!recent.idle() && recent.kept_tools().is_some());
        let old = entry(5 * minute, 10 * minute);
        assert!(old.idle() && old.kept_tools().is_none());
    }

    /// A request behind another to the same server waits only so long.
    #[tokio::test]
    async fn a_request_waits_for_a_busy_server_only_so_long() {
        let busy = entry(Duration::ZERO, Duration::ZERO);
        let _call = busy.client.lock().await;
        let waited = busy.client(Duration::from_millis(50)).await;
        let Err(Failure::NotSent(why)) = waited.map(|_| ()) else {
            panic!("nothing was sent");
        };
        assert!(why.contains("busy"), "{why}");
        assert_eq!(MAX_WAIT, MAX_CALL);
    }

    /// A server in the middle of a call is never stopped for being idle.
    #[tokio::test]
    async fn a_server_in_use_is_not_idle() {
        let busy = entry(IDLE * 2, Duration::ZERO);
        let _call = busy.client.lock().await;
        assert!(!busy.idle());
    }
}
