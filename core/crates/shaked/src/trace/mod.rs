//! A recorded branch read as text, for a model: an overview built from the record, exact steps
//! page by page, a search in one branch, and two branches set side by side.
//!
//! A long run is far larger than a model should read at once. Nothing here drops a step or a
//! field without saying so: what is cut names how to read the rest.

pub mod chunks;
pub mod compare;
pub mod step;

use serde_json::{json, Value};

use crate::text::one_line;
use crate::{
    exec::SETUP_ACTOR,
    model::{Branch, Event, EventKind, RunStartPayload},
    ops::{OpCtx, OpError},
    review::{
        self,
        digest::{digest, RunRecord},
    },
};
use step::Detail;

/// The bound on an overview, as compact JSON.
const MAX_OVERVIEW: usize = 16_000;
/// The bound on one page of steps, in bytes as JSON. It is well below what a tool result may
/// hold, so a page is never cut there, where the steps it lost would go unnoticed.
pub const MAX_PAGE: usize = 24_000;
/// How many delegations and reports an overview lists, and how long each may be, in bytes.
const MAX_DELEGATIONS: usize = 30;
const MAX_DELEGATION: usize = 180;
/// The most matches a search in a branch lists.
const MAX_HITS: usize = 30;

/// A branch, its events and its task's ticket (when the benchmark still knows it).
pub struct Trace {
    pub branch: Branch,
    pub events: Vec<Event>,
    pub ticket: Option<String>,
}

/// A page of steps: their text, and the step the next page starts at.
#[derive(Debug, PartialEq)]
pub struct Page {
    pub text: String,
    pub next: Option<i64>,
}

/// Which steps to read.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub agent: Option<String>,
}

impl Filter {
    fn keeps(&self, e: &Event) -> bool {
        self.from.is_none_or(|n| e.seq >= n)
            && self.to.is_none_or(|n| e.seq <= n)
            && (self.agent.as_deref()).is_none_or(|a| e.agent.as_deref() == Some(a))
    }
}

impl Trace {
    /// The branch `id` as the caller sees it; 404 when there is none.
    pub async fn load(ctx: &OpCtx<'_>, id: &str) -> Result<Trace, OpError> {
        let app = ctx.app("reading a run")?;
        let records = app.store.at(&ctx.caller);
        let found = records.find_branch(id).await.map_err(OpError::internal)?;
        // A fork says what it took out or changed, which can name the fault it was made to test.
        let found = found.filter(|b| !ctx.blind || b.parent_id.is_none());
        let branch = found.ok_or_else(|| OpError::missing("branch", id))?;
        let mut events = records.events(id).await.map_err(OpError::internal)?;
        if ctx.blind {
            hide_planted(&mut events);
        }
        let ticket = review::ticket(app, &events).await;
        Ok(Trace {
            branch,
            events,
            ticket,
        })
    }

    /// The steps a reader cares about: all but the bookkeeping.
    pub fn steps(&self) -> impl Iterator<Item = &Event> {
        self.events.iter().filter(|e| !e.kind.is_bookkeeping())
    }

    pub fn step(&self, seq: i64) -> Option<&Event> {
        self.events.iter().find(|e| e.seq == seq)
    }

    /// The id of the task it is a run of.
    pub fn task(&self) -> Option<String> {
        RunStartPayload::of(&self.events)?.task_id
    }

    /// The seq of the last step.
    pub fn last(&self) -> i64 {
        self.events.last().map_or(0, |e| e.seq)
    }

    /// What happened, from the record alone: status, task, team, checks, problems, handoffs,
    /// writes and metrics, each with its step.
    pub fn overview(&self) -> Value {
        let record = RunRecord {
            branch: &self.branch,
            events: &self.events,
            ticket: self.ticket.as_deref(),
        };
        let digest = serde_json::to_value(digest(&record, MAX_OVERVIEW));
        let mut out = digest.unwrap_or_else(|_| json!({}));
        out["delegations_and_reports"] = self.delegations();
        out["run_id"] = json!(self.branch.run_id);
        out["page"] = json!(self.page(None));
        out
    }

    /// Who gave whom work and who reported what, in order, each cut to a line: how the agents of
    /// a dispatch run worked together. A long list ends with how many were left out.
    fn delegations(&self) -> Value {
        let kinds = [EventKind::Delegation, EventKind::Report];
        let all: Vec<&Event> = (self.steps().filter(|e| kinds.contains(&e.kind))).collect();
        let line = |e: &&Event| one_line(&step::render(e, Detail::Brief), MAX_DELEGATION);
        let mut out: Vec<String> = all.iter().take(MAX_DELEGATIONS).map(line).collect();
        if let Some(more) = all.len().checked_sub(MAX_DELEGATIONS).filter(|n| *n > 0) {
            out.push(format!("[{more} more: find them with runs_find]"));
        }
        json!(out)
    }

    /// The app's page of the branch, at step `seq` when given.
    pub fn page(&self, seq: Option<i64>) -> String {
        let step = seq.map(|n| format!("?step={n}")).unwrap_or_default();
        format!("/runs/{}/{}{step}", self.branch.run_id, self.branch.id)
    }

    /// The first page of the steps `filter` keeps, at most `max` bytes as JSON. At least one
    /// step is always returned, so a reader that asks again from `next` always gets on; one
    /// that is too long alone is cut, and says how to read the rest.
    pub fn read(&self, filter: &Filter, detail: Detail, max: usize) -> Page {
        let (mut text, mut size) = (String::new(), 0);
        for e in self.steps().filter(|e| filter.keeps(e)) {
            let line = step::render(e, detail);
            let more = json_size(&line);
            if !text.is_empty() && size + more > max {
                let next = Some(e.seq);
                return Page { text, next };
            }
            match text.is_empty() && more > max {
                true => text.push_str(&self.piece(e, 0, max).0),
                false => text.push_str(&line),
            }
            text.push('\n');
            size += more;
        }
        Page { text, next: None }
    }

    /// The whole text of step `e` from byte `offset`, at most `max` bytes as JSON, and the
    /// offset it goes on at. A piece that isn't the last says so.
    pub fn piece(&self, e: &Event, offset: usize, max: usize) -> (String, Option<usize>) {
        let whole = step::render(e, Detail::Whole);
        let start = whole.floor_char_boundary(offset.min(whole.len()));
        let (mut end, mut size) = (start, 0);
        for c in whole[start..].chars() {
            size += json_size(c.encode_utf8(&mut [0; 4]));
            if size > max {
                break;
            }
            end += c.len_utf8();
        }
        let piece = whole[start..end].to_string();
        match end < whole.len() {
            false => (piece, None),
            true => {
                let seq = e.seq;
                let rest = format!("[goes on: read step {seq} alone with offset {end}]");
                (format!("{piece}\n{rest}"), Some(end))
            }
        }
    }

    /// The steps whose text holds `query` (any case), each with the words around the match.
    pub fn search(&self, query: &str) -> Value {
        let found = self.steps().filter_map(|e| {
            let whole = step::render(e, Detail::Whole);
            let around = crate::text::around(&whole, query, 160)?;
            Some(json!({"step": e.seq, "agent": e.agent, "kind": e.kind, "match": around}))
        });
        let mut hits: Vec<Value> = found.collect();
        let total = hits.len();
        hits.truncate(MAX_HITS);
        json!({"matches": hits, "total": total})
    }

    /// The step that scored it, when it was scored.
    pub fn check(&self) -> Option<&Event> {
        (self.events.iter().rev()).find(|e| e.kind == EventKind::Check)
    }
}

/// The bytes `text` takes inside a JSON string.
fn json_size(text: &str) -> usize {
    let escaped = |b: u8| match b {
        b'"' | b'\\' | b'\n' | b'\r' | b'\t' => 2,
        0..=0x1f => 6,
        _ => 1,
    };
    text.bytes().map(escaped).sum()
}

/// Takes out what a record says about its planted disruptions: the scenario, the setup calls
/// that plant them, and the event that says one happened. What each did to the world or to an
/// answer stays.
fn hide_planted(events: &mut Vec<Event>) {
    events.retain(|e| {
        let says_so = e.kind == EventKind::WorldEvent && e.payload["kind"] == "disruption";
        !says_so && e.agent.as_deref() != Some(SETUP_ACTOR)
    });
    for e in events.iter_mut().filter(|e| e.kind == EventKind::RunStart) {
        if let Some(start) = e.payload.as_object_mut() {
            start.remove("scenario");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::BranchStatus, testkit};

    fn trace(n: i64) -> Trace {
        let call = |seq| {
            let payload = json!({"name": "look", "args": {"n": seq}, "result": "Found It"});
            testkit::event(seq, Some("a"), EventKind::ToolCall, payload)
        };
        let mut events: Vec<Event> = (1..=n).map(call).collect();
        events.push(testkit::event(n + 1, None, EventKind::WorldView, json!({})));
        Trace {
            branch: testkit::branch(BranchStatus::Failed),
            events,
            ticket: None,
        }
    }

    /// Reading on from `next` shows every step once, however small the page.
    #[test]
    fn pages_cover_every_step_once() {
        let t = trace(9);
        for max in [60, 100, 10_000] {
            let (mut from, mut seen) = (Some(1), String::new());
            while from.is_some() {
                let filter = Filter {
                    from,
                    ..Filter::default()
                };
                let page = t.read(&filter, Detail::Brief, max);
                assert!(!page.text.is_empty());
                seen.push_str(&page.text);
                from = page.next;
            }
            for n in 1..=9 {
                assert_eq!(seen.matches(&format!("#{n} ")).count(), 1, "max {max}");
            }
            assert!(!seen.contains("#10 "), "bookkeeping is not a step");
        }
    }

    #[test]
    fn blind_reading_hides_the_label_not_the_effect() {
        let on = |seq, kind, payload| testkit::event(seq, None, kind, payload);
        let mut events = vec![
            on(
                1,
                EventKind::RunStart,
                json!({"seed": 1, "scenario": {"disruptions": ["lost-write"]}}),
            ),
            on(
                2,
                EventKind::ToolCall,
                json!({"name": "ship", "result": "shipped"}),
            ),
            on(
                3,
                EventKind::WorldEvent,
                json!({"kind": "disruption", "text": "lost-write"}),
            ),
            on(
                4,
                EventKind::WorldEvent,
                json!({"kind": "alarm", "text": "Low stock"}),
            ),
        ];
        let planting = json!({"name": "plant", "args": {"fault": "lost-write"}});
        let setup = Some(SETUP_ACTOR);
        events.push(testkit::event(5, setup, EventKind::ToolCall, planting));
        hide_planted(&mut events);
        let seqs: Vec<i64> = events.iter().map(|e| e.seq).collect();
        assert_eq!(seqs, [1, 2, 4]);
        assert!(!format!("{events:?}").contains("lost-write"));
    }

    #[test]
    fn a_search_ignores_case_and_names_the_step() {
        let found = trace(2).search("found it");
        assert_eq!(found["total"], 2);
        assert_eq!(found["matches"][0]["step"], 1);
        assert_eq!(trace(2).search("nothing here")["total"], 0);
    }

    /// Steps are full of quotes and line breaks, which JSON makes longer.
    #[test]
    fn a_page_is_bounded_as_the_json_it_is_sent_as() {
        let mut t = trace(60);
        for e in &mut t.events {
            e.payload["result"] = json!("\"\n\\".repeat(700));
        }
        let page = t.read(&Filter::default(), Detail::Whole, MAX_PAGE);
        assert!(page.next.is_some());
        let sent = json!({"steps": page.text, "next": page.next}).to_string();
        assert!(sent.len() < MAX_PAGE + 2_000, "{}", sent.len());
        assert_eq!(
            json_size("a\"\n\u{1}é"),
            json!("a\"\n\u{1}é").to_string().len() - 2
        );
    }

    #[test]
    fn a_step_too_long_for_a_page_is_read_in_pieces() {
        let mut t = trace(1);
        t.events[0].payload["result"] = json!("é\"".repeat(40_000));
        let whole = step::render(&t.events[0], Detail::Whole);
        let first = t.read(&Filter::default(), Detail::Whole, MAX_PAGE).text;
        assert!(first.contains("read step 1 alone with offset"));
        let (mut at, mut seen) = (Some(0), String::new());
        while let Some(offset) = at {
            let (piece, next) = t.piece(&t.events[0], offset, MAX_PAGE);
            let own = next.map_or(piece.len(), |_| piece.rfind("\n[goes on").unwrap());
            seen.push_str(&piece[..own]);
            at = next;
        }
        assert_eq!(seen, whole);
    }

    #[test]
    fn an_overview_says_who_gave_whom_work() {
        let mut t = trace(1);
        for seq in 10..50 {
            let work = json!({"to": "energy", "task": "Check the peak load."});
            let e = testkit::event(seq, Some("lead"), EventKind::Delegation, work);
            t.events.push(e);
        }
        let listed = t.delegations();
        assert_eq!(
            listed[0],
            "#10 [lead] delegated to energy: Check the peak load."
        );
        assert_eq!(listed.as_array().unwrap().len(), MAX_DELEGATIONS + 1);
        assert!(listed[MAX_DELEGATIONS]
            .as_str()
            .unwrap()
            .contains("10 more"));
    }

    #[test]
    fn a_filter_keeps_an_agents_steps_in_a_range() {
        let filter = Filter {
            from: Some(2),
            to: Some(3),
            agent: Some("a".into()),
        };
        let page = trace(5).read(&filter, Detail::Brief, MAX_PAGE);
        assert!(page.text.contains("#2 ") && page.text.contains("#3 "));
        assert!(!page.text.contains("#4 ") && page.next.is_none());
        let other = Filter {
            agent: Some("b".into()),
            ..Filter::default()
        };
        assert!(trace(5)
            .read(&other, Detail::Brief, MAX_PAGE)
            .text
            .is_empty());
    }
}
