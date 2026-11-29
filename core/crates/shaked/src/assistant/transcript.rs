//! What a conversation shows: the items the app draws, in order. They are apart from the messages
//! the model is sent, which are never edited.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::llm::Usage;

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
    },
    /// The end of an answer, and what it used.
    End {
        end: End,
        usage: Usage,
        /// The part of `usage` that went to helpers: routing and reading runs.
        helpers: Usage,
        seconds: f64,
    },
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
    /// What the person decides before it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<Approval>,
    /// What to draw: the result, or the error as a string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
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

/// What the person is asked to allow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Approval {
    /// `edit`, `spend` or `delete`.
    pub access: String,
    /// What it would use and may spend, a line each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<String>,
    /// The change it would make, as a unified diff.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
}
