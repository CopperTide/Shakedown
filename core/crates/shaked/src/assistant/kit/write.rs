//! Writing a project's own skills and subagents, for the assistant's `kit_save` and
//! `kit_delete`. Only `assistant/skills/<name>/SKILL.md` and `assistant/agents/<name>.md`: never
//! into `plugins/`, never through a link, and only while the file is still the one the person
//! was shown.

use std::sync::Arc;

use sha2::{Digest, Sha256};
use shakedown_project::{store::Store, ProjectError};

use super::{file::Shape, FOLDER, MAX_FILE};
use crate::{ops::OpError, project_state::ProjectState};

/// The file of a skill or subagent named `name`, and the folders it is in, outermost first.
pub fn path(shape: Shape, name: &str) -> (String, Vec<String>) {
    match shape {
        Shape::Skill => {
            let dir = format!("{FOLDER}/skills/{name}");
            let parents = vec![FOLDER.into(), format!("{FOLDER}/skills"), dir.clone()];
            (format!("{dir}/SKILL.md"), parents)
        }
        Shape::Agent => {
            let parents = vec![FOLDER.into(), format!("{FOLDER}/agents")];
            (format!("{FOLDER}/agents/{name}.md"), parents)
        }
    }
}

/// The file of `shape` named `name` as it is now: its text, or `None` when there is none. Err
/// when it can't be written: a link is on the way, or it is too large to show.
pub fn current(store: &dyn Store, shape: Shape, name: &str) -> Result<Option<String>, String> {
    let (file, parents) = path(shape, name);
    for at in parents.iter().chain([&file]) {
        if store.stat(at).is_some_and(|e| e.link) {
            return Err(format!(
                "{at} is a link, and the kit never writes through one. Replace it with the \
                 folder or file itself first."
            ));
        }
    }
    let Some(found) = store.stat(&file).filter(|e| !e.dir) else {
        return Ok(None);
    };
    if found.size > MAX_FILE {
        return Err(format!(
            "{file} is larger than 32 KB, so it can't be shown. Change it by hand."
        ));
    }
    let text = store
        .read_text(&file)
        .map_err(|e| format!("{file} could not be read: {e}"))?;
    Ok(Some(text))
}

/// What tells two versions of a file apart, so a yes counts only for the one that was shown.
pub fn fingerprint(text: Option<&str>) -> String {
    match text {
        None => "none".into(),
        Some(text) => (Sha256::digest(text.as_bytes()).iter())
            .map(|b| format!("{b:02x}"))
            .collect(),
    }
}

/// What the person is told when the file changed after it was shown.
const CHANGED: &str = "This file changed after it was shown to the person, so nothing was \
                       written. Read it again, then make the change on what it says now.";

/// A file to write (or, without text, to delete) if it is still at `seen`.
pub struct Put {
    pub shape: Shape,
    pub name: String,
    pub text: Option<String>,
    pub seen: String,
}

/// Makes the change `put` asks for; the file's path. The files are read and written on a thread
/// that may block, never on the async runtime's.
pub async fn put(project: Arc<ProjectState>, put: Put) -> Result<String, OpError> {
    let runtime = tokio::runtime::Handle::current();
    let done = move || runtime.block_on(project.change(|p| put.make(&**p.store())));
    let done = tokio::task::spawn_blocking(done).await;
    let done = done.map_err(|e| OpError::internal(e.into()))?;
    done??.map_err(OpError::conflict)
}

impl Put {
    /// The path of the file that was changed, or why it wasn't.
    fn make(&self, store: &dyn Store) -> Result<Result<String, String>, ProjectError> {
        let (file, _) = path(self.shape, &self.name);
        match current(store, self.shape, &self.name) {
            Err(why) => Ok(Err(why)),
            Ok(now) if fingerprint(now.as_deref()) != self.seen => Ok(Err(CHANGED.into())),
            Ok(_) => change(store, (self.shape, &file), self.text.as_deref()).map(|()| Ok(file)),
        }
    }
}

/// Writes or deletes `file`. A skill's folder goes with its last file.
fn change(
    store: &dyn Store,
    (shape, file): (Shape, &str),
    text: Option<&str>,
) -> Result<(), ProjectError> {
    let io = |action: &'static str| {
        move |source| ProjectError::Io {
            action,
            file: file.to_string(),
            source,
        }
    };
    let Some(text) = text else {
        store.remove(file).map_err(io("deleting"))?;
        let dir = file.rsplit_once('/').map_or(file, |(dir, _)| dir);
        let empty = store.list(dir).is_ok_and(|e| e.is_empty());
        if shape == Shape::Skill && empty {
            store.remove_dir(dir).map_err(io("deleting"))?;
        }
        return Ok(());
    };
    store.write(file, text.as_bytes()).map_err(io("writing"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_skill_folder_or_an_agent_file_is_written() {
        let (file, parents) = path(Shape::Skill, "fix-it");
        assert_eq!(file, "assistant/skills/fix-it/SKILL.md");
        assert_eq!(
            parents,
            ["assistant", "assistant/skills", "assistant/skills/fix-it"]
        );
        assert_eq!(path(Shape::Agent, "reader").0, "assistant/agents/reader.md");
        assert_eq!(fingerprint(None), "none");
        assert_ne!(fingerprint(Some("a")), fingerprint(Some("b")));
    }
}
