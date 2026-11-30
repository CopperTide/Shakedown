//! One kit file: YAML front matter (`name`, `description`; for a subagent also `tier` and
//! `tools`), then Markdown. Everything is checked here, so a file read from a folder and one the
//! assistant is about to save pass the same rules.

use serde::Deserialize;

use super::{MAX_DESCRIPTION, MAX_FILE, MAX_NAME};
use crate::assistant::{options::Tier, tools::READ_RUN};
use crate::ops::{self, mcp, Access};

/// What a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Skill,
    Agent,
}

impl Shape {
    pub fn as_str(self) -> &'static str {
        match self {
            Shape::Skill => "skill",
            Shape::Agent => "agent",
        }
    }
}

/// The front matter, as it is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Front {
    name: String,
    description: String,
    #[serde(default)]
    tier: Option<Tier>,
    #[serde(default)]
    tools: Option<Vec<String>>,
}

/// A file that passed every rule.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub description: String,
    pub body: String,
    /// A subagent's; `None` for a skill.
    pub role: Option<(Tier, Vec<String>)>,
}

/// True for a name of 1 to 40 lowercase letters, digits and dashes.
pub fn valid_name(name: &str) -> bool {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    !name.is_empty() && name.len() <= MAX_NAME && name.chars().all(allowed)
}

/// What a name must be, for a problem that says why one isn't.
pub const NAME_RULE: &str = "a name is 1 to 40 lowercase letters, digits and dashes";

/// The tools a subagent may be given: the core operations that only read, and `read_run`.
pub fn agent_tools() -> Vec<String> {
    let reads = ops::CORE.iter().filter_map(|name| ops::find(name));
    let reads = reads.filter(|op| op.access == Access::Read);
    let mut out: Vec<String> = reads.map(mcp::tool_name).collect();
    out.push(READ_RUN.into());
    out
}

/// Checks `text` as a file of `shape` named `name` (its folder's or file's name).
pub fn parse(text: &str, shape: Shape, name: &str) -> Result<Parsed, String> {
    if text.len() as u64 > MAX_FILE {
        return Err(format!(
            "it is {} bytes; at most {MAX_FILE} are read",
            text.len()
        ));
    }
    let (front, body) = split(text)?;
    let front: Front =
        serde_yaml_ng::from_str(front).map_err(|e| format!("its front matter isn't valid: {e}"))?;
    let description = described(&front, shape, name)?;
    if body.trim().is_empty() {
        return Err("it has nothing after its front matter".into());
    }
    let role = role(shape, front.tier, front.tools)?;
    Ok(Parsed {
        description,
        body: body.trim().to_string(),
        role,
    })
}

/// The description, once the front matter's name is the file's and the description fits.
fn described(front: &Front, shape: Shape, name: &str) -> Result<String, String> {
    let place = match shape {
        Shape::Skill => "folder",
        Shape::Agent => "file",
    };
    if front.name != name {
        return Err(format!(
            "its front matter says name: {:?}, but its {place} is named {name:?}; make them the same",
            front.name,
        ));
    }
    let description = front.description.trim();
    match description.is_empty() || description.len() > MAX_DESCRIPTION {
        true => Err(format!(
            "it needs a description of 1 to {MAX_DESCRIPTION} bytes that says when to use it"
        )),
        false => Ok(description.to_string()),
    }
}

/// The front matter and the Markdown after it.
fn split(text: &str) -> Result<(&str, &str), String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let missing = || "it must start with front matter: a line ---, the YAML, then a line ---";
    let rest = (text.strip_prefix("---\n"))
        .or_else(|| text.strip_prefix("---\r\n"))
        .ok_or_else(missing)?;
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return Ok((&rest[..at], &rest[at + line.len()..]));
        }
        at += line.len();
    }
    Err(missing().into())
}

/// A subagent's tier and tools, checked; a skill has neither.
fn role(
    shape: Shape,
    tier: Option<Tier>,
    tools: Option<Vec<String>>,
) -> Result<Option<(Tier, Vec<String>)>, String> {
    match (shape, tier, tools) {
        (Shape::Skill, None, None) => Ok(None),
        (Shape::Skill, ..) => Err("a skill has no tier or tools; take them out".into()),
        (Shape::Agent, Some(tier), Some(tools)) => {
            let allowed = agent_tools();
            match tools.iter().find(|t| !allowed.contains(t)) {
                Some(t) => Err(format!(
                    "{t:?} isn't a tool a subagent may use. It may use: {}",
                    allowed.join(", ")
                )),
                None => Ok(Some((tier, tools))),
            }
        }
        (Shape::Agent, ..) => {
            Err("a subagent needs tier (fast, main or deep) and tools (a list)".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(front: &str) -> Result<Parsed, String> {
        parse(
            &format!("---\n{front}\n---\n# Steps\nDo it.\n"),
            Shape::Skill,
            "fix-it",
        )
    }

    #[test]
    fn a_skill_has_a_name_a_description_and_a_body() {
        let ok = skill("name: fix-it\ndescription: Use when a run failed.").unwrap();
        assert_eq!(ok.description, "Use when a run failed.");
        assert_eq!(ok.body, "# Steps\nDo it.");
        assert_eq!(ok.role, None);
    }

    #[test]
    fn broken_front_matter_says_what_is_wrong() {
        for (front, says) in [
            ("name: [fix", "isn't valid"),
            ("name: fix-it", "description"),
            ("name: other\ndescription: d", "make them the same"),
            ("name: fix-it\ndescription: d\nmodel: x", "unknown field"),
            (
                "name: fix-it\ndescription: d\ntier: fast",
                "has no tier or tools",
            ),
        ] {
            let why = skill(front).unwrap_err();
            assert!(why.contains(says), "{front}: {why}");
        }
        let why = parse("# No front matter", Shape::Skill, "x").unwrap_err();
        assert!(why.contains("must start with front matter"), "{why}");
        let only_front = parse("---\nname: x\ndescription: d\n---\n", Shape::Skill, "x");
        assert!(only_front.unwrap_err().contains("nothing after"));
    }

    #[test]
    fn a_subagent_has_a_tier_and_only_tools_that_read() {
        let agent = |tools: &str| {
            let text =
                format!("---\nname: a\ndescription: d\ntier: fast\ntools: {tools}\n---\nRead.\n");
            parse(&text, Shape::Agent, "a")
        };
        let ok = agent("[runs_steps, read_run]").unwrap();
        assert_eq!(
            ok.role,
            Some((Tier::Fast, vec!["runs_steps".into(), "read_run".into()]))
        );
        for refused in ["[runs_start]", "[worlds_put]", "[app_act]", "[kit_save]"] {
            let why = agent(refused).unwrap_err();
            assert!(why.contains("isn't a tool a subagent may use"), "{why}");
        }
        let no_tier = parse("---\nname: a\ndescription: d\n---\nx", Shape::Agent, "a");
        assert!(no_tier.unwrap_err().contains("needs tier"));
    }

    #[test]
    fn names_are_short_lowercase_words() {
        for good in ["a", "diagnose-run", "x2", &"a".repeat(40)] {
            assert!(valid_name(good), "{good}");
        }
        for bad in [
            "",
            "A",
            "a_b",
            "a/b",
            "..",
            "a b",
            &"a".repeat(41),
            "plug:in",
        ] {
            assert!(!valid_name(bad), "{bad}");
        }
    }

    /// Every description goes to the router and into the brief, so it is short.
    #[test]
    fn a_description_has_a_limit() {
        let of = |n: usize| skill(&format!("name: fix-it\ndescription: {}", "d".repeat(n)));
        assert!(of(MAX_DESCRIPTION).is_ok());
        assert!(of(MAX_DESCRIPTION + 1).unwrap_err().contains("description"));
    }

    #[test]
    fn a_file_too_large_is_refused() {
        let body = "x".repeat(MAX_FILE as usize);
        let text = format!("---\nname: a\ndescription: d\n---\n{body}");
        assert!(parse(&text, Shape::Skill, "a")
            .unwrap_err()
            .contains("at most"));
    }
}
