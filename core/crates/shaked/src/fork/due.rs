//! What a fork's part reports as it is moved to the fork point's clock that the fork's record
//! lacks. The record holds the parent's events before the fork point; when the fork point falls
//! inside a move (between `clock/advance` and the events it brought, or among them), the events
//! after it are due at the fork clock but not recorded. They are held for the fork to report
//! (dropping them, as before, lost an alert due exactly at the fork clock).

use parts::proto::WorldEvent;

use crate::model::{Event, EventKind};

/// Of `reported`, `part`'s events on its move to `clock_ms`, those the parent recorded at that
/// clock from the fork point (`until`) on, before its clock moved past it: matched by kind and
/// text, each recorded event once, in the order reported.
pub fn due_at_fork(
    parent: &[Event],
    part: &str,
    until: i64,
    clock_ms: i64,
    reported: Vec<WorldEvent>,
) -> Vec<WorldEvent> {
    let mut after = recorded_after(parent, part, until, clock_ms);
    let mut due = vec![];
    for e in reported {
        if let Some(i) = after.iter().position(|(k, t)| *k == e.kind && *t == e.text) {
            after.remove(i);
            due.push(e);
        }
    }
    due
}

/// `(kind, text)` of `part`'s world events the parent recorded from `until` on at `clock_ms`,
/// up to the first event of a later clock.
fn recorded_after(
    parent: &[Event],
    part: &str,
    until: i64,
    clock_ms: i64,
) -> Vec<(String, String)> {
    let str_of = |e: &Event, k: &str| e.payload[k].as_str().unwrap_or("").to_string();
    parent
        .iter()
        .filter(|e| e.seq >= until)
        .take_while(|e| e.payload["clock_ms"].as_i64().is_none_or(|c| c <= clock_ms))
        .filter(|e| e.kind == EventKind::WorldEvent && e.payload["clock_ms"] == clock_ms)
        .filter(|e| e.payload["part"] == part)
        .map(|e| (str_of(e, "kind"), str_of(e, "text")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::event;
    use serde_json::{json, Value};

    const T: i64 = 3_600_000;

    fn world(seq: i64, part: &str, kind: &str, text: &str, clock_ms: i64) -> Event {
        let p =
            json!({"part": part, "kind": kind, "text": text, "data": null, "clock_ms": clock_ms});
        event(seq, None, EventKind::WorldEvent, p)
    }

    fn said(kind: &str, text: &str) -> WorldEvent {
        WorldEvent {
            kind: kind.into(),
            text: text.into(),
            data: Value::Null,
        }
    }

    /// The parent: a move to T (seq 4) that brought two alerts of `toy` (5, 6), then the lead's
    /// wake (7), then a later move (8).
    fn parent() -> Vec<Event> {
        vec![
            world(
                4,
                "clock",
                "advance",
                "World time moved on 60 min (wake)",
                T,
            ),
            world(5, "toy", "alert", "first", T),
            world(6, "toy", "alert", "second", T),
            event(7, Some("lead"), EventKind::Wake, json!({"reason": "mail"})),
            world(
                8,
                "clock",
                "advance",
                "World time moved on 60 min (wake)",
                2 * T,
            ),
            world(9, "toy", "alert", "first", 2 * T),
        ]
    }

    #[test]
    fn a_fork_inside_a_move_holds_what_came_after_its_point() {
        let reported = || vec![said("alert", "first"), said("alert", "second")];
        let due = |until| due_at_fork(&parent(), "toy", until, T, reported());
        assert_eq!(due(5), reported(), "at the first alert: both are due again");
        assert_eq!(due(6), [said("alert", "second")], "at the second: only it");
        assert!(due(7).is_empty(), "at the wake: both were recorded");
        assert!(due_at_fork(&parent(), "other", 5, T, reported()).is_empty());
    }

    #[test]
    fn events_of_an_earlier_clock_or_a_later_move_are_never_due() {
        let reported = vec![said("alert", "first"), said("note", "from before the save")];
        assert_eq!(
            due_at_fork(&parent(), "toy", 5, T, reported),
            [said("alert", "first")]
        );
        let later = due_at_fork(&parent(), "toy", 7, T, vec![said("alert", "first")]);
        assert!(later.is_empty(), "the same alert at 2T is a later move's");
    }
}
