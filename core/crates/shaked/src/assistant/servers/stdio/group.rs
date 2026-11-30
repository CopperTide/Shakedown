//! The process groups of the programs a pool started, and their folders. Each program runs in
//! an empty, private folder of its own: a project's files in shaked's working folder must not
//! change what it runs (`python3 -m srv` would find a planted `srv.py` there, `npx` a project's
//! `node_modules`). A group is killed and its folder removed when its connection ends, and all
//! of them when shaked stops; once it is stopping, no program starts.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
};

use tempfile::TempDir;

use crate::assistant::servers::Failure;

/// The groups of one pool's programs, also those in the middle of a call, which the pool
/// doesn't hold then.
#[derive(Clone, Default)]
pub struct Groups(Arc<Mutex<Registry>>);

#[derive(Default)]
pub(super) struct Registry {
    /// Set once shaked is stopping: nothing starts after.
    stopping: bool,
    /// Each running group's id, and its program's folder.
    pub(super) live: HashMap<u32, PathBuf>,
}

impl Groups {
    pub(super) fn registry(&self) -> MutexGuard<'_, Registry> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Kills every group still running and removes its folder. From now on, nothing starts.
    /// Each group is signalled while the registry is held: a program reaped meanwhile first
    /// takes its group out of the registry ([`Group::kill`]), so its id, which may be another
    /// process's by then, is never signalled.
    pub fn kill_all(&self) {
        let folders: Vec<PathBuf> = {
            let mut registry = self.registry();
            registry.stopping = true;
            let live = std::mem::take(&mut registry.live);
            live.into_iter()
                .map(|(group, folder)| {
                    kill(group);
                    folder
                })
                .collect()
        };
        for folder in folders {
            let _ = std::fs::remove_dir_all(folder);
        }
    }

    pub fn stopping(&self) -> bool {
        self.registry().stopping
    }
}

/// Why nothing starts.
pub fn stopping() -> Failure {
    Failure::NotSent("shaked is stopping, so no tool server starts".into())
}

/// An empty folder for a program, readable only by this user, removed with its group.
pub(super) fn folder() -> Result<TempDir, Failure> {
    use std::os::unix::fs::PermissionsExt;
    let private = std::fs::Permissions::from_mode(0o700);
    let made = (tempfile::Builder::new().prefix("shaked-mcp-"))
        .permissions(private)
        .tempdir();
    made.map_err(|e| Failure::NotSent(format!("a folder for the program could not be made: {e}")))
}

/// A running program's group: killed when dropped, on every way a connection ends, and then its
/// folder removed. A group already killed is never signalled again, since its id may be
/// another's by then.
pub(super) struct Group {
    pid: Option<u32>,
    groups: Groups,
    // Only held: removed when dropped, after the group is killed.
    _folder: TempDir,
}

impl Group {
    /// The group the program `pid` leads, in `folder`. Once shaked is stopping, it is killed at
    /// once: a program that started meanwhile never outlives shaked.
    pub(super) fn of(pid: Option<u32>, folder: TempDir, groups: &Groups) -> Result<Group, Failure> {
        let pid = pid.filter(|p| libc::pid_t::try_from(*p).is_ok_and(|p| p > 0));
        let mut registry = groups.registry();
        if registry.stopping {
            pid.into_iter().for_each(kill);
            return Err(stopping());
        }
        if let Some(pid) = pid {
            registry.live.insert(pid, folder.path().to_path_buf());
        }
        drop(registry);
        let groups = groups.clone();
        Ok(Group {
            pid,
            groups,
            _folder: folder,
        })
    }

    /// Kills the group, if it is still ours. Done before its leader is reaped: until then the
    /// leader's id can't be another's.
    pub(super) fn kill(&mut self) {
        let ours = self
            .pid
            .filter(|p| self.groups.registry().live.remove(p).is_some());
        ours.into_iter().for_each(kill);
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.kill();
    }
}

fn kill(group: u32) {
    // SAFETY: killpg only sends a signal; the group is the one the program leads.
    unsafe { libc::killpg(group as libc::pid_t, libc::SIGKILL) };
}
