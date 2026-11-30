//! The kit that ships with shaked: the files in `core/crates/shaked/kit/`, read in at build time
//! and read by the same loader as a project's. Keep [`FILES`] in step with the folder; a test
//! checks it.

use std::sync::Arc;

use shakedown_project::store::{Files, MemStore};

use super::{folder, Kit};

/// Each file, by its path in `kit/`.
const FILES: &[(&str, &str)] = &[
    (
        "skills/build-experiment/SKILL.md",
        include_str!("../../../kit/skills/build-experiment/SKILL.md"),
    ),
    (
        "skills/connect-agent/SKILL.md",
        include_str!("../../../kit/skills/connect-agent/SKILL.md"),
    ),
    (
        "skills/diagnose-run/SKILL.md",
        include_str!("../../../kit/skills/diagnose-run/SKILL.md"),
    ),
    (
        "skills/import-world/SKILL.md",
        include_str!("../../../kit/skills/import-world/SKILL.md"),
    ),
    (
        "skills/improve-team/SKILL.md",
        include_str!("../../../kit/skills/improve-team/SKILL.md"),
    ),
    (
        "skills/walk-through/SKILL.md",
        include_str!("../../../kit/skills/walk-through/SKILL.md"),
    ),
    (
        "skills/write-a-skill/SKILL.md",
        include_str!("../../../kit/skills/write-a-skill/SKILL.md"),
    ),
];

pub(super) fn load() -> Kit {
    let files: Files = (FILES.iter())
        .map(|(path, text)| (path.to_string(), Arc::from(text.as_bytes())))
        .collect();
    folder::read_built_in(&MemStore::read_only(files))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::assistant::kit::Source;

    /// Every file in `kit/` is in the list, and nothing else.
    #[test]
    fn the_list_is_the_folder() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("kit");
        let mut on_disk = vec![];
        for kind in ["skills", "agents"] {
            let dir = root.join(kind);
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.map(Result::unwrap) {
                let name = entry.file_name().to_string_lossy().to_string();
                on_disk.push(match kind {
                    "skills" => format!("skills/{name}/SKILL.md"),
                    _ => format!("agents/{name}"),
                });
            }
        }
        on_disk.sort();
        let listed: Vec<&str> = FILES.iter().map(|(path, _)| *path).collect();
        assert_eq!(on_disk, listed);
    }

    /// A skill that could be taken for any request says when it doesn't apply, and no skill
    /// names subagents while there are none.
    #[test]
    fn skills_say_when_they_do_not_apply() {
        let kit = Kit::built_in();
        for name in ["walk-through", "import-world", "build-experiment"] {
            let skill = kit.skill(name).unwrap();
            assert!(skill.description.contains("Not for"), "{name}");
        }
        for skill in &kit.skills {
            let text = format!("{} {}", skill.description, skill.body).to_lowercase();
            assert!(!text.contains("subagent"), "{}", skill.name);
        }
    }

    /// The built-in kit has no problems, and every skill the spec names.
    #[test]
    fn every_built_in_file_is_read() {
        let kit = Kit::built_in();
        assert_eq!(kit.problems, vec![]);
        for name in [
            "diagnose-run",
            "improve-team",
            "build-experiment",
            "import-world",
            "connect-agent",
            "walk-through",
            "write-a-skill",
        ] {
            let skill = kit.skill(name).unwrap_or_else(|| panic!("no skill {name}"));
            assert_eq!(skill.from, Source::BuiltIn);
        }
    }
}
