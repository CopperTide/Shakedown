//! What one question has used so far: its own model calls, and those of the helpers and
//! subagents it starts. All of them add to it as they go, so a limit checked before a model call
//! sees what calls running beside it have spent, and what a stopped call spent still counts.

use std::sync::{Arc, Mutex, MutexGuard};

use super::llm::Usage;

/// The most the assistant's own model calls for one question may cost, in dollars, subagents
/// included. What the runs it starts cost is agreed to call by call.
pub const MAX_COST_USD: f64 = 3.0;

/// A question's running total, shared by everything that works on it.
#[derive(Clone, Default)]
pub struct Spending(Arc<Mutex<Spent>>);

#[derive(Default)]
struct Spent {
    total: Usage,
    /// The part that went to routing, reading runs and subagents.
    helpers: Usage,
}

impl Spending {
    fn spent(&self) -> MutexGuard<'_, Spent> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Adds what a call used; `helper` when it wasn't the answer's own model call.
    pub fn add(&self, usage: &Usage, helper: bool) {
        let mut spent = self.spent();
        spent.total.add(usage);
        if helper {
            spent.helpers.add(usage);
        }
    }

    /// The cost so far, in dollars.
    pub fn cost(&self) -> f64 {
        self.spent().total.cost_usd
    }

    /// True once the question may make no more model calls but a last one.
    pub fn is_spent(&self) -> bool {
        self.cost() >= MAX_COST_USD
    }

    /// Everything, and the helpers' part of it.
    pub fn totals(&self) -> (Usage, Usage) {
        let spent = self.spent();
        (spent.total.clone(), spent.helpers.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn costing(cost_usd: f64) -> Usage {
        Usage {
            calls: 1,
            cost_usd,
            ..Usage::default()
        }
    }

    /// Copies share one total: a subagent's call counts against the question at once.
    #[test]
    fn every_copy_adds_to_one_total() {
        let spending = Spending::default();
        let copy = spending.clone();
        spending.add(&costing(1.0), false);
        copy.add(&costing(MAX_COST_USD - 1.0), true);
        assert!(spending.is_spent());
        let (total, helpers) = spending.totals();
        assert_eq!((total.calls, helpers.calls), (2, 1));
        assert_eq!(MAX_COST_USD, 3.0);
    }
}
