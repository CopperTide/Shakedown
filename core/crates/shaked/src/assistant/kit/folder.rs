//! Reading a kit's folder through a project store: `skills/<name>/SKILL.md`, `agents/<name>.md`,
//! and the same inside `plugins/<plugin>/`. A link is never followed: a folder on the way to a
//! file, or the file, that is one is a problem, and reading checks once more that the file is
//! inside its folder. It reads files: run it where blocking is allowed.

use std::io::ErrorKind;

use shakedown_project::store::{Entry, Store};

use super::file::{parse, Parsed, Shape, NAME_RULE};
use super::{valid_name, Agent, Doc, Kit, Problem, Source, FOLDER, MAX_EACH, MAX_FILE};

/// What a link in a kit's folder is told.
const LINK: &str = "it is a link, and links are never followed; put the file itself here";
const TOO_LARGE: &str = "it is larger than 32 KB, the most that is read";

/// The kit in a project's `assistant/` folder, beside the `built_in` one.
pub(super) fn read_project(store: &dyn Store, built_in: &Kit) -> Kit {
    let mut reader = Reader::new(store, Some(built_in));
    match store.stat(FOLDER) {
        Some(e) if e.link => reader.problem(FOLDER, LINK),
        Some(e) if e.dir => {
            reader.walk(FOLDER, &Source::Project);
            reader.plugins();
        }
        _ => {}
    }
    reader.out
}

/// How many entries of folder `dir` the reader counts against [`MAX_EACH`]: every one but the
/// hidden ones, broken or not.
pub fn taken(store: &dyn Store, dir: &str) -> usize {
    let found = store.list(dir).unwrap_or_default();
    found.iter().filter(|e| counted(&e.name)).count()
}

/// True for an entry that is read: hidden ones (temporary files, `.DS_Store`) never are.
fn counted(name: &str) -> bool {
    !name.starts_with('.')
}

/// A built-in kit, laid out at the top of `store`.
pub(super) fn read_built_in(store: &dyn Store) -> Kit {
    let mut reader = Reader::new(store, None);
    reader.walk("", &Source::BuiltIn);
    reader.out
}

struct Reader<'a> {
    store: &'a dyn Store,
    /// The built-in kit, whose names a project's own files may not take.
    built_in: Option<&'a Kit>,
    /// How many skill files, and how many subagent files, were read.
    read: [usize; 2],
    out: Kit,
}

fn join(dir: &str, name: &str) -> String {
    match dir.is_empty() {
        true => name.to_string(),
        false => format!("{dir}/{name}"),
    }
}

impl<'a> Reader<'a> {
    fn new(store: &'a dyn Store, built_in: Option<&'a Kit>) -> Reader<'a> {
        Reader {
            store,
            built_in,
            read: [0, 0],
            out: Kit::default(),
        }
    }

    fn problem(&mut self, path: &str, problem: impl Into<String>) {
        let problem = problem.into();
        self.out.problems.push(Problem {
            path: path.to_string(),
            problem,
        });
    }

    /// The first folder or file on the way to `path` that is a link, if one is.
    fn linked(&self, path: &str) -> Option<String> {
        let mut at = String::new();
        for part in path.split('/') {
            at = join(&at, part);
            if self.store.stat(&at).is_some_and(|e| e.link) {
                return Some(at);
            }
        }
        None
    }

    /// The entries of folder `dir`, by name, without hidden ones. None when a folder on the way
    /// is a link: a store lists what a link points at.
    fn entries(&mut self, dir: &str) -> Vec<Entry> {
        if let Some(at) = self.linked(dir) {
            self.problem(&at, LINK);
            return vec![];
        }
        let mut found = match self.store.list(dir) {
            Ok(found) => found,
            Err(e) if e.kind() == ErrorKind::NotFound => return vec![],
            Err(e) => {
                self.problem(dir, format!("it could not be read: {e}"));
                return vec![];
            }
        };
        found.retain(|e| counted(&e.name));
        found.sort_by(|a, b| a.name.cmp(&b.name));
        found
    }

    /// The skills and subagents in folder `dir`.
    fn walk(&mut self, dir: &str, from: &Source) {
        let skills = join(dir, "skills");
        for e in self.entries(&skills) {
            if !self.room(Shape::Skill, &skills) {
                break;
            }
            self.skill(&skills, &e, from);
        }
        let agents = join(dir, "agents");
        for e in self.entries(&agents) {
            if !self.room(Shape::Agent, &agents) {
                break;
            }
            self.agent(&agents, &e, from);
        }
    }

    /// Whether another file of `shape` may be read; once none may, folder `dir` says so.
    fn room(&mut self, shape: Shape, dir: &str) -> bool {
        let read = &mut self.read[shape as usize];
        if *read < MAX_EACH {
            *read += 1;
            return true;
        }
        let why =
            format!("only {MAX_EACH} files of each kind are read; the rest here are left out");
        self.problem(dir, why);
        false
    }

    fn plugins(&mut self) {
        let dir = join(FOLDER, "plugins");
        for e in self.entries(&dir).into_iter().take(MAX_EACH) {
            let path = join(&dir, &e.name);
            match () {
                _ if e.link => self.problem(&path, LINK),
                _ if !e.dir => self.problem(&path, "a plugin is a folder"),
                _ if !valid_name(&e.name) => self.problem(&path, NAME_RULE),
                _ => self.walk(&path, &Source::Plugin(e.name.clone())),
            }
        }
    }

    fn skill(&mut self, dir: &str, e: &Entry, from: &Source) {
        let path = join(dir, &e.name);
        let read = match () {
            _ if e.link => Err(LINK.to_string()),
            _ if !e.dir => Err("a skill is a folder that holds SKILL.md".into()),
            _ => self
                .named(Shape::Skill, from, &e.name)
                .map_err(String::from),
        };
        let text = read.and_then(|()| self.file(&path, "SKILL.md"));
        match text.and_then(|t| parse(&t, Shape::Skill, &e.name)) {
            Ok(p) => self.out.skills.push(doc(from, &e.name, p)),
            Err(why) => self.problem(&path, why),
        }
    }

    fn agent(&mut self, dir: &str, e: &Entry, from: &Source) {
        let path = join(dir, &e.name);
        let Some(name) = e.name.strip_suffix(".md").filter(|_| !e.dir) else {
            return self.problem(&path, "a subagent is a file <name>.md");
        };
        let read = match () {
            _ if e.link => Err(LINK.to_string()),
            _ => self.named(Shape::Agent, from, name).map_err(String::from),
        };
        let text = read.and_then(|()| self.file(dir, &e.name));
        match text.and_then(|t| parse(&t, Shape::Agent, name)) {
            Ok(mut p) => {
                let (tier, tools) = p.role.take().expect("a parsed subagent has a role");
                let doc = doc(from, name, p);
                self.out.agents.push(Agent { doc, tier, tools });
            }
            Err(why) => self.problem(&path, why),
        }
    }

    /// Why a file of `shape` can't be named `name`, if it can't.
    fn named(&self, shape: Shape, from: &Source, name: &str) -> Result<(), &'static str> {
        let built_in = (self.built_in).is_some_and(|b| match shape {
            Shape::Skill => b.skill(name).is_some(),
            Shape::Agent => b.agent(name).is_some(),
        });
        match () {
            _ if !valid_name(name) => Err(NAME_RULE),
            _ if *from == Source::Project && built_in => {
                Err("it has the name of a built-in one; give it another name")
            }
            _ => Ok(()),
        }
    }

    /// File `file` of folder `dir` as text. It must be a file, not a link, and not too large;
    /// reading checks once more that it is inside the folder.
    fn file(&self, dir: &str, file: &str) -> Result<String, String> {
        let at = join(dir, file);
        if self.linked(&at).is_some() {
            return Err(LINK.into());
        }
        match self.store.stat(&at) {
            None => return Err(format!("it has no {file}")),
            Some(e) if e.dir => return Err(format!("{file} is a folder")),
            Some(e) if e.size > MAX_FILE => return Err(TOO_LARGE.into()),
            Some(_) => {}
        }
        let read = self.store.read_head(dir, file, MAX_FILE + 1);
        let (bytes, size) = read.map_err(|e| format!("it could not be read: {e}"))?;
        if size > MAX_FILE {
            return Err(TOO_LARGE.into());
        }
        String::from_utf8(bytes).map_err(|_| "it isn't text (UTF-8)".into())
    }
}

/// A skill or subagent named `name` in its folder, with its plugin's name before it.
fn doc(from: &Source, name: &str, parsed: Parsed) -> Doc {
    let name = match from {
        Source::Plugin(plugin) => format!("{plugin}:{name}"),
        _ => name.to_string(),
    };
    Doc {
        name,
        description: parsed.description,
        from: from.clone(),
        body: parsed.body,
    }
}
