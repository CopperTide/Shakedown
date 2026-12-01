//! `shakedown.yaml`: the project's name, its defaults and the assistant's model.

use schemars::JsonSchema;
use serde::{de::IgnoredAny, Deserialize, Serialize};

use super::Format;

/// The project file at the root of the folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectFile {
    /// Always `shakedown-project/1`.
    pub format: String,
    /// Shown in the sidebar and on reports.
    pub name: String,
    /// Used when a new experiment doesn't say otherwise.
    #[serde(default)]
    pub defaults: Defaults,
    /// The model the assistant uses; absent, the default provider's default model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assistant: Option<AssistantSettings>,
    /// Retired `permissions` (`edit`, `spend`): an edit always shows its change first and
    /// spending always asks, so there is nothing to choose. Still read, so older files load;
    /// never written.
    #[serde(default, rename = "permissions", skip_serializing)]
    #[schemars(skip)]
    retired_permissions: IgnoredAny,
}

/// The assistant's model, on the user's own keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AssistantSettings {
    /// The model, e.g. `claude-sonnet`.
    pub model: String,
    /// The provider: `anthropic`, `openai`, `openrouter` or `local:<name>`; absent, the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
}

impl Format for ProjectFile {
    const FORMAT: &'static str = "shakedown-project/1";
}

impl ProjectFile {
    /// A new project's settings: named `name`, everything else the default.
    pub fn named(name: &str) -> ProjectFile {
        ProjectFile {
            format: Self::FORMAT.into(),
            name: name.into(),
            defaults: Defaults::default(),
            assistant: None,
            retired_permissions: IgnoredAny,
        }
    }
}

/// Defaults for new experiments.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    /// The world new experiments start in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world: Option<String>,
    /// The cost cap per run, in US dollars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_cap_usd: Option<f64>,
}
