//! Which models a conversation uses, on the caller's own keys.
//!
//! With Claude, three tiers share the work: Haiku for small things and for reading long runs,
//! Sonnet for most questions, Opus for the hardest. A model picked in the project's settings is
//! the strongest one used. Any other provider's model does all the work itself.

use crate::{
    app::AppState,
    auth::Caller,
    prices::{self, Price},
    providers::{self, keys, ProviderConfig, ANTHROPIC, OPENROUTER},
};

use super::{decide::Decider, llm::Model, options::Tier};

/// What to say when there is no model to call.
pub const NO_MODEL: &str = "The assistant needs a model: add a key in Connections & models";

/// Claude's tiers, from the fastest: the name on its own API, and on OpenRouter.
const CLAUDE: [(&str, &str); 3] = [
    ("claude-haiku-5-5", "anthropic/claude-haiku-5.5"),
    ("claude-sonnet-5-5", "anthropic/claude-sonnet-5.5"),
    ("claude-opus-5-5", "anthropic/claude-opus-5.5"),
];

/// The hosts behind OpenRouter that hold a Claude tool call to its schema, tried in this order.
/// Others (Amazon's) don't: the model's own tool syntax then ends up inside the JSON. One host
/// first also keeps the prompt cache warm.
const CLAUDE_HOSTS: &[&str] = &["anthropic", "google-vertex", "azure"];

/// Small open-weight models that route a question in about a second, best first, and the hosts
/// that serve each fastest. Measured in `eval/assistant`.
const ROUTERS: [(&str, &[&str]); 2] = [
    ("openai/gpt-oss-120b", &["cerebras", "groq"]),
    (
        "deepseek/deepseek-v4.1-flash-1017",
        &["fireworks", "together"],
    ),
];

/// The models of one provider that share the work.
#[derive(Debug, Clone)]
pub struct Models {
    fast: Model,
    main: Model,
    deep: Model,
    /// Models that can route a question, the first one tried first.
    pub routers: Vec<Model>,
    /// The decision model, on the same key as the open routers; `None` without that key.
    pub decider: Option<Decider>,
    /// The same tiers on another provider, for when this one fails.
    pub backup: Option<Box<Models>>,
}

impl Models {
    /// The caller's models; `None` when there is none to call.
    pub async fn of(state: &AppState, caller: &Caller) -> Option<Models> {
        let project = state.project_for(caller).current().await;
        let chosen = project.ok().and_then(|p| p.config.assistant.clone());
        let config = keys::config_for(state, caller).await;
        let chosen = chosen.map(|c| (c.provider, c.model));
        Models::choose(&config, chosen)
    }

    /// The models for the project's `chosen` provider and model, if it names them.
    fn choose(config: &ProviderConfig, chosen: Option<(Option<String>, String)>) -> Option<Models> {
        let routers = routers(config);
        let mut models = match chosen {
            Some((provider, name)) => Models::chosen(config, provider.as_deref(), &name)?,
            None => Models::claude(config, ANTHROPIC, None)
                .or_else(|| Models::claude(config, OPENROUTER, None))
                .or_else(|| default_of(config))?,
        };
        // Without a router of its own, the fastest tier routes, when it is not the only one.
        models.routers = match routers.is_empty() && models.fast.name != models.deep.name {
            true => vec![models.fast.clone()],
            false => routers,
        };
        models.decider = Decider::of(config);
        if models.main.is_claude() {
            let top = models.deep.name.clone();
            models.backup = Models::claude(config, OPENROUTER, Some(&top)).map(Box::new);
        }
        Some(models)
    }

    fn chosen(config: &ProviderConfig, provider: Option<&str>, name: &str) -> Option<Models> {
        let id = provider.unwrap_or(OPENROUTER);
        let is_tier = CLAUDE
            .iter()
            .any(|(own, routed)| *own == name || *routed == name);
        match is_tier {
            true => Models::claude(config, id, Some(name)),
            false => Some(Models::single(usable(config, id)?, name)),
        }
    }

    /// Claude's tiers on provider `id`, none above the model `top`.
    fn claude(config: &ProviderConfig, id: &str, top: Option<&str>) -> Option<Models> {
        let provider = usable(config, id)?;
        let named = |t: &str| CLAUDE.iter().position(|(a, b)| *a == t || *b == t);
        let top = top.and_then(named).unwrap_or(CLAUDE.len() - 1);
        let tier = |at: usize, effort| Model {
            provider: provider.clone(),
            name: match id {
                OPENROUTER => CLAUDE[at.min(top)].1,
                _ => CLAUDE[at.min(top)].0,
            }
            .to_string(),
            effort,
            hosts: match id {
                OPENROUTER => CLAUDE_HOSTS,
                _ => &[],
            },
        };
        Some(Models {
            fast: tier(0, "low"),
            main: tier(1, "medium"),
            deep: tier(2, "medium"),
            routers: vec![],
            decider: None,
            backup: None,
        })
    }

    /// One model for everything.
    fn single(provider: providers::Provider, name: &str) -> Models {
        let model = Model {
            provider,
            name: name.to_string(),
            effort: "medium",
            hosts: &[],
        };
        Models {
            fast: model.clone(),
            main: model.clone(),
            deep: model,
            routers: vec![],
            decider: None,
            backup: None,
        }
    }

    /// These models, with the fastest one as the only router when `fast`.
    pub fn routed_by(mut self, fast: bool) -> Models {
        if fast {
            self.routers = vec![self.fast.clone()];
        }
        self
    }

    pub fn at(&self, tier: Tier) -> &Model {
        match tier {
            Tier::Fast => &self.fast,
            Tier::Main => &self.main,
            Tier::Deep => &self.deep,
        }
    }

    /// The model that reads long runs and takes notes.
    pub fn helper(&self) -> &Model {
        &self.fast
    }

    /// Every model these may call: the tiers and the routers, and the backup's tiers.
    pub fn all(&self) -> Vec<&Model> {
        let tiers = [&self.fast, &self.main, &self.deep];
        let backup = self.backup.iter().flat_map(|b| [&b.fast, &b.main, &b.deep]);
        tiers
            .into_iter()
            .chain(&self.routers)
            .chain(backup)
            .collect()
    }
}

/// The list price of `model`: its own, or for a Claude tier on OpenRouter, the one on Claude's
/// own API, which OpenRouter charges too. `None` for a model the table doesn't have.
pub fn list_price(model: &Model) -> Option<&'static Price> {
    let table = prices::table();
    let own = CLAUDE.iter().find(|(_, routed)| *routed == model.name);
    let own = || table.find(ANTHROPIC, own?.0);
    table.find(&model.provider.id, &model.name).or_else(own)
}

/// Provider `id`, when it has what it needs to be called.
fn usable(config: &ProviderConfig, id: &str) -> Option<providers::Provider> {
    let provider = config.resolve(Some(id)).ok()?;
    provider.unavailable().is_none().then_some(provider)
}

/// The default model of the default provider, for an install with neither kind of Claude key.
fn default_of(config: &ProviderConfig) -> Option<Models> {
    let provider = config.resolve(None).ok()?;
    let name = provider.default_model()?;
    (provider.unavailable().is_none()).then(|| Models::single(provider.clone(), name))
}

fn routers(config: &ProviderConfig) -> Vec<Model> {
    let Some(provider) = usable(config, OPENROUTER) else {
        return vec![];
    };
    let model = |(name, hosts): &(&str, &'static [&'static str])| Model {
        provider: provider.clone(),
        name: name.to_string(),
        effort: "low",
        hosts,
    };
    ROUTERS.iter().map(model).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::{Endpoint, Secret};

    fn config(anthropic: bool, openrouter: bool) -> ProviderConfig {
        let key = |has: bool| has.then(|| Secret::new("k"));
        ProviderConfig {
            anthropic: Endpoint::new("http://a/v1", key(anthropic)),
            openrouter: Endpoint::new("http://o/v1", key(openrouter)),
            ..ProviderConfig::default()
        }
    }

    fn names(m: &Models) -> [&str; 3] {
        [Tier::Fast, Tier::Main, Tier::Deep].map(|t| m.at(t).name.as_str())
    }

    #[test]
    fn claude_shares_the_work_and_openrouter_backs_it_up() {
        let m = Models::choose(&config(true, true), None).unwrap();
        assert_eq!(
            names(&m),
            ["claude-haiku-5-5", "claude-sonnet-5-5", "claude-opus-5-5"]
        );
        assert_eq!(m.routers[0].name, "openai/gpt-oss-120b");
        let backup = m.backup.unwrap();
        assert_eq!(backup.at(Tier::Deep).name, "anthropic/claude-opus-5.5");
        assert!(backup.backup.is_none());
    }

    /// Hosts that don't hold a tool call to its schema break the diagnosis, also in the backup.
    #[test]
    fn claude_on_openrouter_goes_to_hosts_that_keep_to_a_schema() {
        let routed = Models::choose(&config(false, true), None).unwrap();
        let direct = Models::choose(&config(true, true), None).unwrap();
        let backup = direct.backup.as_ref().unwrap();
        for tier in [Tier::Fast, Tier::Main, Tier::Deep] {
            assert_eq!(routed.at(tier).hosts, CLAUDE_HOSTS);
            assert_eq!(backup.at(tier).hosts, CLAUDE_HOSTS);
            assert!(direct.at(tier).hosts.is_empty());
        }
        assert!(!CLAUDE_HOSTS
            .iter()
            .any(|h| h.contains("bedrock") || h.contains("aws")));
    }

    #[test]
    fn the_fastest_tier_can_be_made_the_router() {
        let models = || Models::choose(&config(false, true), None).unwrap();
        let name = |m: Models| m.routers[0].name.clone();
        assert_eq!(name(models().routed_by(false)), "openai/gpt-oss-120b");
        assert_eq!(name(models().routed_by(true)), "anthropic/claude-haiku-5.5");
    }

    /// Picking a cheaper model in settings is a spending decision: nothing stronger is used.
    #[test]
    fn the_chosen_model_is_the_strongest_used() {
        let pick = Some((
            Some("anthropic".to_string()),
            "claude-sonnet-5-5".to_string(),
        ));
        let m = Models::choose(&config(true, false), pick).unwrap();
        assert_eq!(
            names(&m),
            ["claude-haiku-5-5", "claude-sonnet-5-5", "claude-sonnet-5-5"]
        );
        assert_eq!(m.routers[0].name, "claude-haiku-5-5", "no OpenRouter key");
        assert!(m.backup.is_none());
    }

    #[test]
    fn another_providers_model_does_everything_itself() {
        let pick = Some((
            Some("openrouter".to_string()),
            "qwen/qwen3.8-27b".to_string(),
        ));
        let m = Models::choose(&config(true, true), pick).unwrap();
        assert_eq!(names(&m), ["qwen/qwen3.8-27b"; 3]);
        assert!(m.backup.is_none(), "the choice of provider is kept");
    }

    /// Every Claude tier has a price, on its own API and on OpenRouter; another model may not.
    #[test]
    fn every_claude_tier_has_a_list_price() {
        for m in [config(true, false), config(false, true)] {
            let m = Models::choose(&m, None).unwrap();
            for tier in [Tier::Fast, Tier::Main, Tier::Deep] {
                assert!(list_price(m.at(tier)).is_some(), "{}", m.at(tier).label());
            }
        }
        let sonnet = Models::choose(&config(false, true), None).unwrap();
        assert_eq!(
            list_price(sonnet.at(Tier::Main)).unwrap().output_per_mtok,
            10.0
        );
        let pick = Some((Some("openrouter".into()), "qwen/qwen3.8-27b".into()));
        let other = Models::choose(&config(false, true), pick).unwrap();
        assert!(list_price(other.at(Tier::Main)).is_none());
    }

    #[test]
    fn no_key_means_no_model() {
        assert!(Models::choose(&config(false, false), None).is_none());
        let pick = Some((Some("anthropic".to_string()), "claude-opus-5-5".to_string()));
        assert!(Models::choose(&config(false, true), pick).is_none());
    }
}
