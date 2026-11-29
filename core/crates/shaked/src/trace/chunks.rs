//! A trace cut into chunks small enough for a small model to read closely.
//!
//! Chunks are filled from the first step on, so what is in one depends only on the steps before
//! its end. A fork starts with its parent's steps under the same numbers, so its first chunks
//! are the parent's, byte for byte: notes kept under a chunk's content serve both.

use crate::model::Event;

use super::{
    step::{render, Detail},
    Trace,
};

/// How much text a chunk holds (about 6,000 tokens), unless one step alone is larger.
pub const CHUNK_BYTES: usize = 24_000;

/// Some steps in a row, as text.
#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    pub first: i64,
    pub last: i64,
    pub text: String,
}

/// The steps of `trace` in chunks of about `max` bytes. The run's start and its check are left
/// out: the overview has both, and the start repeats the team's prompts.
pub fn chunks(trace: &Trace, max: usize) -> Vec<Chunk> {
    let mut out: Vec<Chunk> = vec![];
    for e in trace.steps().filter(|e| is_read(e)) {
        let line = render(e, Detail::Full);
        match out.last_mut() {
            Some(c) if c.text.len() + line.len() < max => {
                c.text.push('\n');
                c.text.push_str(&line);
                c.last = e.seq;
            }
            _ => out.push(Chunk {
                first: e.seq,
                last: e.seq,
                text: line,
            }),
        }
    }
    out
}

fn is_read(e: &Event) -> bool {
    use crate::model::EventKind::{Check, RunStart};
    !matches!(e.kind, RunStart | Check)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BranchStatus, EventKind};
    use crate::testkit;
    use serde_json::json;

    fn trace(steps: i64, fork_at: i64) -> Trace {
        let call = |seq: i64| {
            let said = if seq < fork_at { "same" } else { "other" };
            let payload = json!({"text": format!("{said} {}", "x".repeat(300))});
            testkit::event(seq, Some("a"), EventKind::Reasoning, payload)
        };
        Trace {
            branch: testkit::branch(BranchStatus::Passed),
            events: (1..=steps).map(call).collect(),
            ticket: None,
        }
    }

    #[test]
    fn every_step_is_in_one_chunk_in_order() {
        let got = chunks(&trace(50, 0), 2_000);
        assert!(got.len() > 5);
        assert_eq!((got[0].first, got.last().unwrap().last), (1, 50));
        assert!(got.windows(2).all(|w| w[0].last + 1 == w[1].first));
        assert!(got.iter().all(|c| c.text.len() <= 2_000));
    }

    /// A fork's chunks before its fork point are its parent's, even when it is longer.
    #[test]
    fn a_fork_shares_its_parents_first_chunks() {
        let (parent, fork) = (chunks(&trace(50, 99), 2_000), chunks(&trace(80, 30), 2_000));
        let shared = (parent.iter().zip(&fork)).take_while(|(a, b)| a == b);
        let shared = shared.map(|(a, _)| a.last).max().unwrap();
        assert!((20..30).contains(&shared), "shared up to {shared}");
    }
}
