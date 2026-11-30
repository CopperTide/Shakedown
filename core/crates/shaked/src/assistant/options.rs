//! How a conversation is worked on. People use the defaults; the evaluation
//! (`eval/assistant`) turns one part off at a time to measure what it is worth.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Options {
    pub routing: Routing,
    /// Let the fastest tier route, also when there are models made for routing.
    pub fast_router: bool,
    /// Mark prompts for the provider's cache.
    pub cache: bool,
    pub notes: NotesMode,
    /// The tier to always use, instead of what routing picks.
    pub tier: Option<Tier>,
    /// Hide what a run's record says about its planted disruptions, so an evaluation asks for
    /// the cause of a failure and not for its label.
    pub blind: bool,
    /// Send every look at a page whole, never only what changed.
    pub full_looks: bool,
    /// Offer all the core operations as tools of their own. Off: only the first 12, as before
    /// set-up work had its own.
    pub core: bool,
    /// Send a brief on the project with a question, when it changed.
    pub brief: bool,
    /// Offer `delegate`: subagents that only read, each in its own context.
    pub delegate: bool,
    /// Start subagents that share a prompt prefix one after another, so the rest read the
    /// first one's cache entry. Off: all at once.
    pub warm: bool,
    /// Go on at the main tier when the fast tier struggles with a question.
    pub escalate: bool,
    /// When a failed run is read, have a decision model check its agents' steps and say where
    /// to look first. The run's steps go to OpenRouter and the model's host.
    pub step_checks: bool,
    /// Let a decision model choose the skill, beside the router.
    pub decide_skill: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            routing: Routing::Question,
            fast_router: false,
            cache: true,
            notes: NotesMode::Helpers,
            tier: None,
            blind: false,
            full_looks: false,
            core: true,
            brief: true,
            delegate: true,
            warm: true,
            escalate: true,
            step_checks: false,
            decide_skill: false,
        }
    }
}

/// When a small, fast model decides how to work on a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Routing {
    /// Never: the main tier answers, and nothing is read first.
    Off,
    /// Once, before the first model call. The model then stays, and so does its prompt cache.
    Question,
    /// Before every model call. Each model has its own prompt cache, so a switch starts cold.
    Step,
}

/// How a run too long to read at once is made short.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotesMode {
    /// Helpers read all of it and take notes with step numbers.
    Helpers,
    /// Its start and its end, as plain truncation gives them.
    Truncate,
    /// Not at all: the model pages through the steps itself.
    Off,
}

/// How strong a model a question gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Fast,
    Main,
    Deep,
}

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::Fast => "fast",
            Tier::Main => "main",
            Tier::Deep => "deep",
        }
    }
}
