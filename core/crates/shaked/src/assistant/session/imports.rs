//! The imports from git whose plan this conversation showed. A yes to an import is for the
//! commit of its plan, so nothing else can be confirmed.

use serde::{Deserialize, Serialize};

use super::Session;

/// An import whose plan was shown, at the commit the plan named.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Planned {
    pub url: String,
    /// The import's id.
    pub id: String,
    /// The full commit.
    pub commit: String,
}

impl Session {
    /// Keeps the plan of an import. A newer plan of the same import takes its place.
    pub fn plan_import(&self, plan: Planned) {
        let plans = &mut self.state().saved.imports;
        plans.retain(|p| (&p.url, &p.id) != (&plan.url, &plan.id));
        plans.push(plan);
    }

    /// The commit the last plan of import `id` of `url` named, if this conversation showed one.
    pub fn planned_commit(&self, url: &str, id: &str) -> Option<String> {
        let state = self.state();
        let mut plans = state.saved.imports.iter();
        let plan = plans.find(|p| (p.url.as_str(), p.id.as_str()) == (url, id));
        plan.map(|p| p.commit.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::options::Options;

    /// The newest plan counts, and it is kept with the conversation.
    #[test]
    fn the_newest_plan_of_an_import_is_kept() {
        let s = Session::new("s".into(), Options::default());
        let plan = |id: &str, commit: &str| Planned {
            url: "u".into(),
            id: id.into(),
            commit: commit.into(),
        };
        s.plan_import(plan("a", "1"));
        s.plan_import(plan("b", "2"));
        s.plan_import(plan("a", "3"));
        let (title, doc) = s.document();
        let back = Session::open("s", &title, &doc).unwrap();
        assert_eq!(back.planned_commit("u", "a").as_deref(), Some("3"));
        assert_eq!(back.planned_commit("u", "b").as_deref(), Some("2"));
        assert_eq!(back.planned_commit("other", "a"), None);
    }
}
