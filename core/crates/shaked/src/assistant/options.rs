//! Evaluation settings, not product settings: how a conversation is worked on. People always
//! get the defaults and the app has no control for these; the evaluation (`eval/assistant`) turns
//! one part off at a time to measure what it is worth.

use serde::{de::IgnoredAny, Deserialize, Serialize};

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
    /// Offer `delegate`: subagents that only read, each in its own context.
    pub delegate: bool,
    /// Start subagents that share a prompt prefix one after another, so the rest read the
    /// first one's cache entry. Off: all at once.
    pub warm: bool,
    /// When a failed run is read, have a decision model check its agents' steps and say where
    /// to look first. The run's steps go to OpenRouter and the model's host.
    #[serde(skip_serializing_if = "is_off")]
    pub step_checks: bool,
    /// Let a decision model choose the skill, beside the router.
    #[serde(skip_serializing_if = "is_off")]
    pub decide_skill: bool,
    /// Retired: the project brief is always sent and a struggling fast tier always hands over.
    /// Still read, so a conversation saved with `brief` or `escalate` opens; never saved.
    #[serde(rename = "brief", skip_serializing)]
    pub retired_brief: IgnoredAny,
    #[serde(rename = "escalate", skip_serializing)]
    pub retired_escalate: IgnoredAny,
}

/// True for an option that is off. An option added off by default is saved only when on: an
/// older shaked refuses a field it doesn't know, and would then not open the conversation.
fn is_off(on: &bool) -> bool {
    !on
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
            delegate: true,
            warm: true,
            step_checks: false,
            decide_skill: false,
            retired_brief: IgnoredAny,
            retired_escalate: IgnoredAny,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// An option that is off by default isn't saved while it is off, so an older shaked, which
    /// refuses fields it doesn't know, still opens a conversation saved with the defaults.
    #[test]
    fn options_off_by_default_are_saved_only_when_on() {
        let saved = serde_json::to_value(Options::default()).unwrap();
        for name in ["step_checks", "decide_skill"] {
            assert!(saved.get(name).is_none(), "{name}: {saved}");
        }
        let back: Options = serde_json::from_value(saved).unwrap();
        assert_eq!(back, Options::default());
    }

    /// One that is on is saved, and opens again as it was.
    #[test]
    fn an_option_that_is_on_is_saved_and_opens_again() {
        let on = Options {
            step_checks: true,
            decide_skill: true,
            ..Options::default()
        };
        let saved = serde_json::to_value(&on).unwrap();
        assert_eq!(saved["step_checks"], true);
        assert_eq!(saved["decide_skill"], true);
        let back: Options = serde_json::from_value(saved).unwrap();
        assert_eq!(back, on);
    }

    /// A conversation saved with the retired `brief` and `escalate` still opens, as the
    /// defaults, and they aren't saved again.
    #[test]
    fn a_conversation_saved_with_retired_options_opens() {
        let saved = serde_json::json!({"brief": false, "escalate": false, "cache": false});
        let back: Options = serde_json::from_value(saved).unwrap();
        let want = Options {
            cache: false,
            ..Options::default()
        };
        assert_eq!(back, want);
        let again = serde_json::to_value(&back).unwrap();
        assert!(
            again.get("brief").is_none() && again.get("escalate").is_none(),
            "{again}"
        );
    }
}
