//! Two branches set side by side: how each ended, and the steps where they part ways.

use serde_json::{json, Value};

use crate::compare::{first_divergent_seq, summary};

use super::{
    step::{render, Detail},
    Trace,
};

/// How many steps of each branch to show from where they part ways.
const SHOWN: usize = 8;

/// How `a` and `b` ended, the first step that differs, and what each did from there.
pub fn compare(a: &Trace, b: &Trace) -> Value {
    let at = first_divergent_seq(&a.events, &b.events);
    json!({
        "a": side(a, at),
        "b": side(b, at),
        "first_different_step": at,
        "same_task": a.ticket == b.ticket,
        "note": "Two runs of one task can part ways on wording alone. The first different step \
                 is where to start reading, not the cause.",
    })
}

fn side(t: &Trace, from: Option<i64>) -> Value {
    let s = summary(&t.branch, &t.events);
    let check = t.check().map(|e| &e.payload);
    let failed = |c: &Value| {
        let named = c["checks"].as_array().into_iter().flatten();
        let failed = named.filter(|n| n["passed"] == false);
        failed.map(|n| n["name"].clone()).collect::<Vec<_>>()
    };
    let steps = (t.steps()).filter(|e| from.is_some_and(|n| e.seq >= n));
    let steps: Vec<String> = steps
        .take(SHOWN)
        .map(|e| render(e, Detail::Brief))
        .collect();
    json!({
        "branch": t.branch.id,
        "page": t.page(from),
        "status": t.branch.status,
        "passed": check.map(|c| &c["passed"]),
        "failed_checks": check.map(failed),
        "differing_rows": check.map(|c| &c["differing_rows"]),
        "steps": t.last(),
        "seconds": s["seconds"],
        "tokens": s["tokens"],
        "cost_usd": s["cost_usd"],
        "from_the_first_different_step": steps,
    })
}
