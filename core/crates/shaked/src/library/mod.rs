//! The documentation as a library to search and cite: this repository's docs and READMEs, and any
//! other folders `SHAKEDOWN_DOCS` names. It is read once per process, and only what it holds can
//! be read through it, so a search tool never becomes a way to read other files.

mod index;
mod sections;

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use serde::Serialize;

pub(crate) use index::Index;
use sections::{sections, Section};

/// More documentation folders, as `name=folder[,name=folder…]`.
pub const DOCS_ENV: &str = "SHAKEDOWN_DOCS";
/// The name of this repository's own documentation. A source named `shakedown-…` is about
/// Shakedown too.
pub const OWN: &str = "shakedown";
/// Comes with text from any other source, right next to it: what is true of another product's
/// menus and files reads just like an answer about this one.
const ELSEWHERE: &str = "Not Shakedown's documentation. It may describe another product, whose \
    menus, buttons, commands and files aren't in this app. Use it only for what it is about, \
    and say which product that is.";
/// Files larger than this are left out.
const MAX_FILE: u64 = 1 << 20;
/// The most lines one read gives, and the most bytes (but always one line).
pub const MAX_LINES: usize = 250;
const MAX_READ: usize = 18_000;
/// Folders never read: other people's code, builds, and working notes that describe plans
/// rather than what is built.
const SKIPPED: [&str; 8] = [
    "node_modules",
    "target",
    "superpowers",
    "vendor",
    "dist",
    "plans",
    "spikes",
    "tests",
];

/// The documentation of a set of folders.
pub struct Library {
    /// The lines of each file, by its name (`<source>/<path>`).
    files: BTreeMap<String, Vec<String>>,
    sections: Vec<Section>,
    index: Index,
}

/// A section that answers a search.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hit {
    /// `<source>/<path>`, as [`Library::read`] takes it.
    pub file: String,
    /// The section's headings, outermost first.
    pub heading: String,
    /// Its first and last lines, counted from 1.
    pub lines: [usize; 2],
    /// Set when the text isn't about Shakedown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<&'static str>,
    pub text: String,
}

/// Some lines of a file.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Excerpt {
    pub file: String,
    pub lines: [usize; 2],
    pub total_lines: usize,
    /// Set when the text isn't about Shakedown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<&'static str>,
    pub text: String,
}

impl Library {
    /// The library of this process, read on first use.
    pub fn shared() -> &'static Library {
        static SHARED: OnceLock<Library> = OnceLock::new();
        SHARED.get_or_init(|| {
            let named = parts::settings::var(DOCS_ENV).unwrap_or_default();
            let mut sources = vec![(OWN.to_string(), own_root())];
            sources.extend(named_sources(&named));
            Library::of(&sources)
        })
    }

    /// The library of `sources`, each a name and its folder. A folder that can't be read adds
    /// nothing.
    pub fn of(sources: &[(String, PathBuf)]) -> Library {
        let mut files = BTreeMap::new();
        for (name, root) in sources {
            let mut found = vec![];
            markdown_in(root, &mut found);
            for path in found {
                if let Some((key, lines)) = read_file(name, root, &path) {
                    files.insert(key, lines);
                }
            }
        }
        let sections: Vec<Section> = (files.iter())
            .flat_map(|(file, lines)| sections(file, lines))
            .collect();
        let index = Index::of(sections.iter().map(Section::words));
        Library {
            files,
            sections,
            index,
        }
    }

    /// The `limit` sections that answer `query` best, best first.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Hit> {
        let found = self.index.search(query, limit);
        (found.into_iter().map(|i| &self.sections[i]))
            .map(|s| Hit {
                file: s.file.clone(),
                heading: s.heading.clone(),
                lines: [s.first, s.last],
                note: note(&s.file),
                text: s.text.clone(),
            })
            .collect()
    }

    /// Up to `count` lines of `file` from line `from`; `None` for a file it doesn't hold.
    pub fn read(&self, file: &str, from: usize, count: usize) -> Option<Excerpt> {
        let lines = self.files.get(file)?;
        let from = from.clamp(1, lines.len().max(1));
        let mut to = lines.len().min(from - 1 + count.clamp(1, MAX_LINES));
        let mut size: usize = lines[from - 1..to].iter().map(|l| l.len() + 1).sum();
        while size > MAX_READ && to > from {
            to -= 1;
            size -= lines[to].len() + 1;
        }
        Some(Excerpt {
            file: file.to_string(),
            lines: [from, to],
            total_lines: lines.len(),
            note: note(file),
            text: lines[from - 1..to].join("\n"),
        })
    }

    /// The names of its files.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }
}

/// The note that comes with `file`.
fn note(file: &str) -> Option<&'static str> {
    let source = file.split('/').next().unwrap_or_default();
    let own = source == OWN || source.strip_prefix(OWN).is_some_and(|s| s.starts_with('-'));
    (!own).then_some(ELSEWHERE)
}

/// This repository's folder, where shaked was built from it.
fn own_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// The sources `SHAKEDOWN_DOCS` names; an entry without a name or a folder is skipped.
fn named_sources(setting: &str) -> Vec<(String, PathBuf)> {
    let entry = |e: &str| {
        let (name, folder) = e.trim().split_once('=')?;
        let named = !name.is_empty() && !name.contains('/') && !folder.is_empty();
        named.then(|| (name.to_string(), PathBuf::from(folder)))
    };
    setting.split(',').filter_map(entry).collect()
}

/// Adds the Markdown files under `dir`. Links are not followed, so nothing outside it is read.
fn markdown_in(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() && !name.starts_with('.') && !SKIPPED.contains(&name.as_str()) {
            markdown_in(&entry.path(), out);
        } else if kind.is_file() && is_document(&name) {
            out.push(entry.path());
        }
    }
}

/// Markdown, but the instructions for coding agents and the changelog, which crowd out answers.
fn is_document(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    let markdown = upper.ends_with(".MD") || upper.ends_with(".MDX");
    markdown && !["AGENTS.MD", "CLAUDE.MD", "CHANGELOG.MD"].contains(&upper.as_str())
}

/// A file's name in the library and its lines.
fn read_file(source: &str, root: &Path, path: &Path) -> Option<(String, Vec<String>)> {
    if path.metadata().ok()?.len() > MAX_FILE {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let inside = path.strip_prefix(root).ok()?.to_str()?.replace('\\', "/");
    let lines = text.lines().map(str::to_string).collect();
    Some((format!("{source}/{inside}"), lines))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let path = dir.path().join("docs").join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "models.md",
            "# Models\n\nAbout.\n\n## Add a provider\n\nSet its key.\n",
        );
        write("guide/fork.md", "# Forks\n\nRewind a run to a step.\n");
        write(
            "superpowers/plan.md",
            "# Provider plan\n\nAdd a provider.\n",
        );
        write("key.pem", "secret");
        std::fs::write(dir.path().join("outside.md"), "# Outside\n").unwrap();
        let lib = Library::of(&[("x".into(), dir.path().join("docs"))]);
        (dir, lib)
    }

    #[test]
    fn a_search_cites_the_section_and_its_lines() {
        let (_dir, lib) = library();
        let hits = lib.search("How do I add providers?", 3);
        assert_eq!(hits[0].file, "x/models.md");
        assert_eq!(hits[0].heading, "Models › Add a provider");
        assert_eq!(hits[0].lines, [5, 7]);
        assert!(lib.search("zebra", 3).is_empty());
    }

    #[test]
    fn text_that_is_not_about_shakedown_says_so() {
        let (_dir, lib) = library();
        assert!(lib.search("Add a provider", 1)[0].note.is_some());
        assert!(lib.read("x/models.md", 1, 1).unwrap().note.is_some());
        for (file, noted) in [
            ("shakedown/docs/a.md", false),
            ("shakedown-guide/a.md", false),
            ("shakedowns/a.md", true),
        ] {
            assert_eq!(note(file).is_some(), noted, "{file}");
        }
    }

    /// Only Markdown it found can be read, whatever path is asked for.
    #[test]
    fn nothing_outside_the_library_can_be_read() {
        let (_dir, lib) = library();
        let names: Vec<&str> = lib.names().collect();
        assert_eq!(names, ["x/guide/fork.md", "x/models.md"]);
        for file in ["x/../outside.md", "x/key.pem", "/etc/hosts", "outside.md"] {
            assert_eq!(lib.read(file, 1, 10), None, "{file}");
        }
    }

    #[test]
    fn a_read_stays_inside_the_file() {
        let (_dir, lib) = library();
        let some = lib.read("x/models.md", 5, 1).unwrap();
        assert_eq!(
            (some.lines, some.text.as_str()),
            ([5, 5], "## Add a provider")
        );
        assert_eq!(lib.read("x/models.md", 99, 50).unwrap().lines, [7, 7]);
        assert_eq!(lib.read("x/models.md", 0, 500).unwrap().lines, [1, 7]);
    }

    #[test]
    fn sources_are_named_folders() {
        let got = named_sources("a=/x, b=/y,nope,=/z,c/d=/w");
        assert_eq!(
            got,
            [("a".into(), "/x".into()), ("b".into(), PathBuf::from("/y"))]
        );
    }
}
