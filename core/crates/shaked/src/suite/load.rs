//! A suite's report and its line in the list, read from the store.

use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::Serialize;

use super::{
    report::{self, ForkLine, SlotRun},
    Slot, Suite, SuiteReport,
};
use crate::{
    model::{Branch, BranchStatus},
    prices,
    result_run::result_of,
    store::Scoped,
};

/// The branches of the slot's run, oldest first: none before it has a run or once it is gone.
async fn run_branches(store: Scoped<'_>, slot: &Slot) -> Result<Vec<Branch>> {
    Ok(match &slot.run_id {
        Some(run) => store
            .run(run)
            .await?
            .map(|r| r.branches)
            .unwrap_or_default(),
        None => vec![],
    })
}

/// What a slot's run came to: every branch of its fork tree with its outcome, and the result
/// branch's (`crate::result_run`).
async fn slot_run(store: Scoped<'_>, slot: Slot, now: DateTime<Utc>) -> Result<SlotRun> {
    let branches = run_branches(store, &slot).await?;
    let chosen = result_of(&branches).map(|b| b.id.clone());
    let (mut forks, mut outcome, mut ended_at) = (vec![], None, None);
    for b in &branches {
        // Lean: a model call's usage and cost stay, its bodies (most of a long run's record) are left out.
        let events = store.events_lean(&b.id).await?;
        let o = super::outcome(b, &events, prices::table(), now);
        forks.push(ForkLine::of(
            &b.id,
            b.parent_id.as_deref(),
            b.created_at,
            &o,
        ));
        if chosen.as_deref() == Some(b.id.as_str()) {
            (outcome, ended_at) = (Some(o), b.ended_at);
        }
    }
    Ok(SlotRun {
        slot,
        outcome,
        ended_at,
        result_branch_id: chosen,
        forks,
    })
}

/// The suite's report, from its slots and their runs' records.
pub async fn load(store: Scoped<'_>, suite: Suite) -> Result<SuiteReport> {
    let now = Utc::now();
    let mut runs = vec![];
    for slot in store.slots(&suite.id).await? {
        runs.push(slot_run(store, slot, now).await?);
    }
    Ok(report::report(suite, runs))
}

/// A suite in the list: its definition, status, and how many of its runs ended and passed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Listed {
    #[serde(flatten)]
    pub suite: Suite,
    pub status: &'static str,
    pub runs: usize,
    pub ended: usize,
    pub passed: usize,
}

/// The suite's line in the list (each run's result branch status only, no events read).
pub async fn listed(store: Scoped<'_>, suite: Suite) -> Result<Listed> {
    let slots = store.slots(&suite.id).await?;
    let mut statuses = vec![];
    for s in &slots {
        let b = match &s.run_id {
            Some(run) => store
                .run(run)
                .await?
                .and_then(|r| result_of(&r.branches).map(|b| b.status)),
            None => None,
        };
        statuses.push((s, b));
    }
    let ended = statuses
        .iter()
        .filter(|(_, b)| b.is_some_and(|b| !b.goes_on()));
    let passed = statuses
        .iter()
        .filter(|(_, b)| *b == Some(BranchStatus::Passed));
    Ok(Listed {
        status: report::status(&suite, &statuses),
        runs: slots.len(),
        ended: ended.count(),
        passed: passed.count(),
        suite,
    })
}
