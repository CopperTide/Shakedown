//! What a conversation shows: the items the app draws, in order. They are apart from the messages
//! the model is sent, which are never edited.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{llm::Usage, options::Tier};

/// One thing the conversation shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// Its number in the conversation, from 1.
    pub id: u64,
    #[serde(flatten)]
    pub body: Body,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Body {
    /// What the person asked, and what they were looking at.
    User {
        text: String,
        seeing: Option<String>,
        at: DateTime<Utc>,
    },
    /// How the question is being worked on, and who decided that.
    Plan {
        /// `fast`, `main` or `deep`.
        tier: String,
        model: String,
        /// What was read before the model was asked anything.
        read_first: Vec<String>,
        /// The skill loaded for the question, by `/name` or by the router. Conversations
        /// saved before skills have none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        skill: Option<String>,
        /// With the option `decide_skill`, the model that chose the skill or that none fits: a
        /// decision model, or the router when that gave no answer.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        skill_by: Option<String>,
        /// The routing model, when one decided.
        router: Option<String>,
        seconds: f64,
    },
    /// The model's reasoning, summarized by its provider.
    Thinking {
        text: String,
    },
    /// The model's words, as Markdown.
    Text {
        text: String,
    },
    Tool(ToolItem),
    /// Something the person should know; `retry` when asking again may work.
    Notice {
        text: String,
        error: bool,
        retry: bool,
        /// Set when the answer goes on with another model: a stronger tier, or the same tier
        /// with another provider. Notices saved before it have none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        switched: Option<Switched>,
    },
    /// The end of an answer, and what it used.
    End {
        end: End,
        usage: Usage,
        /// The part of `usage` that went to helpers: routing, reading runs, summaries, subagents
        /// and decision models.
        helpers: Usage,
        /// The part of `helpers` that went to a decision model, when one was asked.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        decisions: Option<Decisions>,
        seconds: f64,
    },
}

/// What the calls to a decision model used.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Decisions {
    /// `provider:model`.
    pub model: String,
    pub usage: Usage,
}

/// The model an answer goes on with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Switched {
    /// `fast`, `main` or `deep`, as in the plan.
    pub tier: String,
    /// `provider:model`.
    pub model: String,
}

impl Switched {
    pub fn to(tier: Tier, model: String) -> Switched {
        Switched {
            tier: tier.as_str().into(),
            model,
        }
    }
}

/// How an answer ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    Done,
    Stopped,
    Failed,
    /// It reached its limit of steps or money.
    Limit,
}

/// A tool call: what it was asked, how far it is and what came of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolItem {
    pub name: String,
    pub input: Value,
    pub state: ToolState,
    /// What it is doing now, while it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<String>,
    /// For `delegate`: a row per subagent, in the order of the tasks. It stays once they ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subagents: Option<Vec<Subagent>>,
    /// What the person decides before it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<Approval>,
    /// What to draw: the result, or the error as a string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
    /// Set when the call may have done something, in full or in part, though no answer says
    /// so: a lost connection, or a restart or the end of the answer while it ran. Calls saved
    /// before it have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<CallOutcome>,
}

/// What is known of what a call did, when its state doesn't say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallOutcome {
    /// It may have happened: check before making it again.
    Unknown,
}

impl CallOutcome {
    /// `Unknown` when `unknown`.
    pub fn of(unknown: bool) -> Option<CallOutcome> {
        unknown.then_some(CallOutcome::Unknown)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolState {
    /// It waits for the person's decision.
    Waiting,
    Running,
    Done,
    Failed,
    /// The person said no.
    Denied,
    /// The answer was stopped, or shaked was, before it finished.
    Stopped,
}

impl ToolState {
    /// True until the call has come to an end.
    pub fn is_open(self) -> bool {
        matches!(self, ToolState::Waiting | ToolState::Running)
    }
}

/// One subagent of a `delegate` call, as the panel draws its row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Subagent {
    /// The agent's name, such as `trace-investigator`.
    pub agent: String,
    /// What it was asked to do.
    pub task: String,
    pub state: SubagentState,
    /// The model calls it made.
    pub steps: u32,
    /// What its model calls cost, and those of its tools, in dollars.
    pub cost_usd: f64,
    /// What it does now, while it works: a tool call, or `thinking`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doing: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubagentState {
    /// It waits for the first one with the same prompt to start, to read its cache entry.
    Waiting,
    Working,
    /// It has a report.
    Reported,
    /// It ended without a report.
    Failed,
    /// The answer was stopped, or shaked was, before it ended.
    Stopped,
}

impl SubagentState {
    /// True until the subagent has come to an end.
    pub fn is_open(self) -> bool {
        matches!(self, SubagentState::Waiting | SubagentState::Working)
    }
}

/// What the person is asked to allow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Approval {
    /// `edit`, `spend`, `delete`, `app` or `external`.
    pub access: String,
    /// What it would use and may spend, a line each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<String>,
    /// The change it would make, as a unified diff.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
    /// For a call to a tool server: all its arguments as JSON, what isn't plainly readable
    /// escaped. A fact says the same, for pages and clients that don't read this; calls saved
    /// before it have only the fact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arguments: Option<String>,
    /// The same with every right-to-left letter escaped too, when the arguments have one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strict_arguments: Option<String>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A conversation saved before skills still opens, and a plan without one says nothing.
    #[test]
    fn a_plan_saved_before_skills_still_opens() {
        let old = json!({"id": 3, "kind": "plan", "tier": "main", "model": "m",
            "read_first": [], "router": null, "seconds": 0.1});
        let item: Item = serde_json::from_value(old.clone()).unwrap();
        assert!(matches!(&item.body, Body::Plan { skill: None, .. }));
        assert_eq!(serde_json::to_value(&item).unwrap(), old);
    }

    /// What decision models add is there only when one was asked, so conversations saved
    /// before them still open, and those without them are saved as before.
    #[test]
    fn what_decision_models_add_is_optional() {
        let usage = json!(Usage::default());
        let plan = json!({"id": 3, "kind": "plan", "tier": "main", "model": "m",
            "read_first": [], "router": null, "seconds": 0.1});
        let end = json!({"id": 4, "kind": "end", "end": "done", "usage": usage,
            "helpers": usage, "seconds": 0.1});
        for old in [plan, end] {
            let item: Item = serde_json::from_value(old.clone()).unwrap();
            assert_eq!(serde_json::to_value(&item).unwrap(), old);
        }
    }

    /// A notice saved before `switched` still opens, without one; a switch is a typed field.
    #[test]
    fn a_notice_says_in_a_field_which_model_the_answer_goes_on_with() {
        let old = json!({"id": 4, "kind": "notice", "text": "t", "error": false, "retry": false});
        let item: Item = serde_json::from_value(old.clone()).unwrap();
        assert!(matches!(&item.body, Body::Notice { switched: None, .. }));
        assert_eq!(serde_json::to_value(&item).unwrap(), old);
        let switched = Some(Switched::to(
            Tier::Main,
            "anthropic:claude-sonnet-5-5".into(),
        ));
        let body = Body::Notice {
            text: "t".into(),
            error: false,
            retry: false,
            switched,
        };
        let to = json!({"tier": "main", "model": "anthropic:claude-sonnet-5-5"});
        assert_eq!(serde_json::to_value(&body).unwrap()["switched"], to);
    }
}
