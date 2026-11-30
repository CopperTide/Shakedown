//! A failed run as a decision model reads it: the state of the experiment's traces
//! (`eval/assistant/decisions/traces.py`), word for word. It starts with the run's start as its
//! task (the ticket, or the task's id without one) and ends with the failed check and its rows.
//!
//! **Left out, always:** the rest of the run's start (its team, its prompts, its scenario), a
//! task's setup calls, world events that are or name a disruption, the rows a package keeps for itself (`_...`),
//! the calls the world and its links made themselves, imported spans, and bookkeeping. A
//! thought that its model call already has isn't repeated. The state is made only of the
//! [`Trace`] the reader was given. So in a blind conversation it never holds more than that
//! conversation can read, and the answers add only numbers about its steps.
//!
//! The ticket is the one a blind conversation's overview shows too. The overview cuts a long one
//! at 520 to 1,800 bytes, and here it has up to [`STEP_CHARS`].
//!
//! **Not as in the experiment:**
//! - A step is named by its record number (`s17` is step 17), so a hint names a step the
//!   assistant can read. There the steps were numbered anew, so that no gap showed where a
//!   planted event had been. Here gaps show, also to a blind reader, who sees them anyway.
//! - World events that name a fault of the evaluation without the word `disruption` were left
//!   out there too. Those names belong to one benchmark, so core doesn't know them.
//!
//! That text in a step is data isn't said in the state: its keys and its fixed sentences stay
//! as they were measured.

use std::collections::HashSet;

use serde_json::Value;

use crate::{
    exec::SETUP_ACTOR,
    model::{BranchStatus, Event, EventKind},
    trace::Trace,
};

/// The most of a step that is sent, in characters: the first two thirds and the last third of
/// it, with how much was cut in between.
pub const STEP_CHARS: usize = 2_000;
/// The agent shown for a step of the run itself.
const RUN: &str = "run";

/// What the state says of itself, and how the run ended, as measured.
pub const ABOUT: &str = "Record of one run: a team of AI models used tools in a company's systems \
to do a task. Steps are listed as they happened.";
pub const OUTCOME: &str = "The run failed its final check, the last step.";

/// One step.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub seq: i64,
    pub kind: EventKind,
    /// The agent whose step it is; `None` for one of the run itself.
    pub agent: Option<String>,
    /// What happened, at most [`STEP_CHARS`] and the note on what was cut.
    text: String,
}

impl Step {
    /// What questions call it.
    pub fn name(&self) -> String {
        format!("s{}", self.seq)
    }

    /// Its text in the state.
    pub fn shown(&self) -> String {
        let agent = self.agent.as_deref().unwrap_or(RUN);
        format!("[{agent}] {}", self.text)
    }
}

/// A run that failed its final check.
#[derive(Debug)]
pub struct FailedRun {
    /// The run's start as its task, which is always the first step of a state.
    pub start: Option<Step>,
    /// The steps between the start and the final check, in order.
    pub steps: Vec<Step>,
    /// The final check, which is always the last step of a state.
    pub check: Step,
}

impl FailedRun {
    /// `trace` as a failed run; `None` when it didn't end with a failed check.
    pub fn of(trace: &Trace) -> Option<FailedRun> {
        let check = trace.check()?;
        let failed = trace.branch.status == BranchStatus::Failed;
        if !failed || check.payload["passed"] != false {
            return None;
        }
        let team = trace.branch.team.agents.iter().map(|a| a.id.as_str());
        let team: HashSet<&str> = team.collect();
        let kept = (trace.events.iter()).filter(|e| e.seq != check.seq && is_kept(e, &team));
        let mut steps = vec![];
        // The last model call, whole: what it thought may be recorded as a step too.
        let mut said = String::new();
        for e in kept {
            let thought = e.payload["text"].as_str().unwrap_or_default();
            if e.kind == EventKind::Reasoning && said.contains(thought) {
                continue;
            }
            let text = what(e);
            steps.push(step(e, &text));
            if e.kind == EventKind::ModelCall {
                said = text;
            }
        }
        let start = trace.events.iter().find(|e| e.kind == EventKind::RunStart);
        Some(FailedRun {
            start: start.map(|e| step(e, &task(trace, e))),
            steps,
            check: step(check, &what(check)),
        })
    }

    /// Its start, its steps and its final check.
    #[cfg(test)]
    pub fn whole(&self) -> impl Iterator<Item = &Step> {
        (self.start.iter()).chain(&self.steps).chain([&self.check])
    }
}

fn step(e: &Event, text: &str) -> Step {
    Step {
        seq: e.seq,
        kind: e.kind,
        agent: e.agent.clone(),
        text: cut(text),
    }
}

/// The run's start: only its task.
fn task(trace: &Trace, start: &Event) -> String {
    let ticket = trace.ticket.clone().filter(|t| !t.is_empty());
    let id = || some(&start.payload["task_id"]).unwrap_or_else(|| "?".into());
    format!("the run starts. The task: {}", ticket.unwrap_or_else(id))
}

/// True for a step between the start and the final check (see the module's comment).
fn is_kept(e: &Event, team: &HashSet<&str>) -> bool {
    use EventKind::{Check, Pause, Resume, RunStart, SavePoint, Spans, WorldEvent, WorldView};
    let agent = e.agent.as_deref();
    match e.kind {
        _ if agent == Some(SETUP_ACTOR) => false,
        RunStart | Pause | Resume | SavePoint | WorldView | Spans => false,
        WorldEvent => !names_a_disruption(&e.payload),
        Check => true,
        _ => agent.is_some_and(|a| team.contains(a)),
    }
}

fn names_a_disruption(payload: &Value) -> bool {
    payload.to_string().to_lowercase().contains("disruption")
}

/// `text` in at most [`STEP_CHARS`] characters and a note of how many were cut.
fn cut(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= STEP_CHARS {
        return text.to_string();
    }
    let head = STEP_CHARS * 2 / 3;
    let gone = chars.len() - STEP_CHARS;
    let first: String = chars[..head].iter().collect();
    let last: String = chars[head + gone..].iter().collect();
    format!("{first}\n[... {gone} characters cut from the middle of this step ...]\n{last}")
}

/// What happened in `e`, in the words of the experiment.
fn what(e: &Event) -> String {
    let p = &e.payload;
    let to = some(&p["to"]).unwrap_or_else(|| "whoever comes next".into());
    let text = |key: &str| some(&p[key]).unwrap_or_default();
    match e.kind {
        EventKind::ModelCall => model_call(p),
        EventKind::ToolCall => tool_call(p),
        EventKind::Check => check(p),
        EventKind::Reasoning => format!("\n  thought: {}", text("text")),
        EventKind::Handoff => format!("handed off to {to}: {}", text("note")),
        EventKind::Message => format!("wrote to {to}: {}", text("text")),
        EventKind::Delegation => format!("delegated to {to}: {}", text("task")),
        EventKind::Report => format!("informed {to}: {}", text("text")),
        EventKind::Finish => format!("closed the run: {}", text("summary")),
        EventKind::AgentStart => "starts".into(),
        EventKind::AgentEnd => after("ends", " with an error: ", some(&p["error"])),
        EventKind::Wake => "turn begins".into(),
        EventKind::Idle => after("turn ends", ": ", some(&p["text"])),
        EventKind::WorldEvent => match p.get("text") {
            Some(said) => format!("the world: {}", copied(said)),
            None => format!("the world: {}", copied(p)),
        },
        // Only [`task`] shows the start; the others are left out before ([`is_kept`]).
        EventKind::RunStart
        | EventKind::WorldView
        | EventKind::Pause
        | EventKind::Resume
        | EventKind::SavePoint
        | EventKind::Spans => String::new(),
    }
}

/// `what`, and when there is `more`, that after `then`.
fn after(what: &str, then: &str, more: Option<String>) -> String {
    more.map_or(what.into(), |more| format!("{what}{then}{more}"))
}

/// A field as it is: text, else compact JSON.
fn copied(v: &Value) -> String {
    (v.as_str()).map_or_else(|| v.to_string(), str::to_string)
}

/// A field that says something.
fn some(v: &Value) -> Option<String> {
    (!v.is_null() && v != "").then(|| copied(v))
}

fn model_call(p: &Value) -> String {
    let message = &p["response"]["choices"][0]["message"];
    let model = p["request"]["model"].as_str().unwrap_or("?");
    let mut out = format!("model {model}");
    for (said, key) in [
        ("thought", "reasoning"),
        ("thought", "reasoning_content"),
        ("said", "content"),
    ] {
        if let Some(text) = message[key].as_str().filter(|t| !t.trim().is_empty()) {
            out.push_str(&format!("\n  {said}: {text}"));
        }
    }
    for call in message["tool_calls"].as_array().into_iter().flatten() {
        let f = &call["function"];
        let (name, args) = (f["name"].as_str().unwrap_or("?"), some(&f["arguments"]));
        let args = args.unwrap_or_default();
        out.push_str(&format!("\n  asks for {name}({args})"));
    }
    after(&out, "\n  error: ", some(&p["response"]["error"]))
}

fn tool_call(p: &Value) -> String {
    let name = p["name"].as_str().unwrap_or("?");
    let outcome = match &p["error"] {
        Value::Null => format!(" -> {}", copied(&p["result"])),
        why => format!(" -> error: {}", copied(why)),
    };
    format!("used {name}({}){outcome}", copied(&p["args"]))
}

/// The final check: the rows that ended up wrong, but none a package keeps for itself, and the
/// benchmark's own checks.
fn check(p: &Value) -> String {
    if p["passed"] == true {
        return "the final check passed".into();
    }
    let listed = |key: &str| -> Vec<String> {
        let all = p[key].as_array().into_iter().flatten();
        all.map(copied).collect()
    };
    let own = |row: &String| {
        row.split_once(':')
            .map_or(&**row, |(_, r)| r)
            .starts_with('_')
    };
    let mut rows = listed("differing_rows");
    rows.retain(|row| !own(row));
    let named = Some(listed("checks").join(", ")).filter(|named| !named.is_empty());
    let rows = rows.join(", ");
    let failed = format!("the final check failed. Rows unlike the expected end state: {rows}");
    after(&failed, "; named checks: ", named)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{
        model::{AgentKind, AgentSpec},
        testkit,
    };
    use serde_json::json;

    /// A real run of the experiment with its state, and real answers about it.
    pub fn recorded() -> Value {
        let text = include_str!("../../../tests/fixtures/decisions/run.json");
        serde_json::from_str(text).unwrap()
    }

    /// `events` as a trace of `team` that failed.
    pub fn trace(team: &[&str], events: Vec<Event>) -> Trace {
        let mut branch = testkit::branch(BranchStatus::Failed);
        let agent = |id: &&str| AgentSpec::new(*id, AgentKind::Open);
        branch.team.agents = team.iter().map(agent).collect();
        Trace {
            branch,
            events,
            ticket: None,
        }
    }

    pub fn failed_check(seq: i64) -> Event {
        let payload = json!({"passed": false, "differing_rows": ["orders/1"]});
        testkit::event(seq, None, EventKind::Check, payload)
    }

    /// The recorded run as a trace.
    pub fn recorded_trace() -> Trace {
        let recorded = recorded();
        let event = |e: &Value| {
            let kind = serde_json::from_value(e["kind"].clone()).unwrap();
            let seq = e["seq"].as_i64().unwrap();
            testkit::event(seq, e["agent"].as_str(), kind, e["payload"].clone())
        };
        let events = recorded["events"].as_array().unwrap().iter().map(event);
        let team = recorded["team"].as_array().unwrap().iter();
        let team: Vec<&str> = team.map(|a| a.as_str().unwrap()).collect();
        Trace {
            ticket: recorded["ticket"].as_str().map(str::to_string),
            ..trace(&team, events.collect())
        }
    }

    /// Every step of a real run reads as it did in the experiment, but for its name. Its
    /// planted fault and its setup call are in neither.
    #[test]
    fn a_real_run_reads_as_it_did_in_the_experiment() {
        let recorded = recorded();
        let run = FailedRun::of(&recorded_trace()).unwrap();
        let state = &recorded["state"];
        assert_eq!(state["about"], ABOUT);
        assert_eq!(state["outcome"], OUTCOME);
        let steps: Vec<&Step> = run.whole().collect();
        let measured = state["steps"].as_object().unwrap();
        assert_eq!(steps.len(), measured.len());
        assert!(steps[0].text.starts_with("the run starts. The task: "));
        let mut cut = 0;
        for (name, text) in measured {
            let seq = recorded["seq"][name].as_i64().unwrap();
            let step = steps.iter().find(|s| s.seq == seq).unwrap();
            assert_eq!(*text, json!(step.shown()), "step {seq}");
            cut += usize::from(step.text.contains("characters cut from the middle"));
        }
        assert!(cut > 0, "some steps are longer than the limit");
        assert!(steps.windows(2).all(|s| s[0].seq < s[1].seq));
        let events = recorded["events"].to_string();
        assert!(events.contains("lost-write") && !format!("{run:?}").contains("lost-write"));
    }

    fn all_of(events: Vec<Event>) -> Vec<String> {
        let run = FailedRun::of(&trace(&["a"], events)).unwrap();
        run.whole()
            .map(|s| format!("{} {}", s.name(), s.shown()))
            .collect()
    }

    /// What tells of a planted fault, and what isn't a step of the team, is never shown.
    #[test]
    fn plants_prompts_and_the_worlds_own_calls_are_left_out() {
        use EventKind::{ModelCall, RunStart, SavePoint, Spans, ToolCall, WorldEvent};
        let start = json!({"task_id": "27", "scenario": "SECRET", "team": "SECRET"});
        let call = || json!({"name": "look", "args": {}, "result": "SECRET"});
        let said = |kind: &str, text: &str| json!({"kind": kind, "text": text});
        let named = json!({"kind": "x", "text": "SECRET", "data": "A Disruption"});
        let hidden = [
            (Some(SETUP_ACTOR), ToolCall, call()),
            (Some("link"), ToolCall, call()),
            (Some("world.customer"), ModelCall, call()),
            (None, WorldEvent, said("disruption", "SECRET")),
            (None, WorldEvent, named),
            (Some("a"), Spans, json!({"spans": ["SECRET"]})),
            (None, SavePoint, json!({"reason": "SECRET"})),
        ];
        let mut all = vec![(None, RunStart, start)];
        all.extend(hidden);
        all.push((None, WorldEvent, said("alarm", "Low stock")));
        let events = (1..).zip(all);
        let events = events.map(|(seq, (who, kind, p))| testkit::event(seq, who, kind, p));
        let shown = all_of(events.chain([failed_check(10)]).collect());
        assert_eq!(shown[0], "s1 [run] the run starts. The task: 27");
        assert_eq!(shown[1], "s9 [run] the world: Low stock");
        assert!(shown[2].starts_with("s10 [run] the final check failed."));
        assert_eq!(shown.len(), 3, "{shown:?}");
    }

    /// A row that a package keeps for itself could name a planted fault.
    #[test]
    fn the_check_names_its_rows_but_none_of_a_packages_own() {
        let payload = json!({"passed": false, "differing_rows":
            ["_disruption/SECRET", "shop:_x/SECRET", "shop:orders/1", "orders/2"],
            "checks": [{"name": "paid", "passed": false}]});
        assert_eq!(
            check(&payload),
            "the final check failed. Rows unlike the expected end state: shop:orders/1, \
             orders/2; named checks: {\"name\":\"paid\",\"passed\":false}"
        );
    }

    fn words(kind: EventKind, payload: Value) -> String {
        what(&testkit::event(1, Some("a"), kind, payload))
    }

    /// What agents tell each other, in the experiment's words.
    #[test]
    fn what_agents_tell_each_other_has_its_words() {
        use EventKind::{Delegation, Handoff, Message, Report};
        for (kind, text, shown) in [
            (Message, "text", "wrote to b: Hi"),
            (Delegation, "task", "delegated to b: Hi"),
            (Report, "text", "informed b: Hi"),
            (Handoff, "note", "handed off to b: Hi"),
        ] {
            assert_eq!(words(kind, json!({"to": "b", text: "Hi"})), shown);
        }
        let next = words(Handoff, json!({"note": "Hi"}));
        assert_eq!(next, "handed off to whoever comes next: Hi");
    }

    /// The other kinds of steps the real run doesn't have, in the experiment's words.
    #[test]
    fn every_other_kind_of_step_has_its_words() {
        use EventKind::*;
        let failed = json!({"request": {"model": "m"}, "response": {"error": {"code": 500}}});
        let refused = json!({"name": "x", "args": {"n": 1}, "error": "no"});
        let error = json!({"error": "crashed"});
        for (kind, payload, shown) in [
            (Wake, json!({"reason": "mail"}), "turn begins"),
            (Idle, json!({"ok": true}), "turn ends"),
            (Idle, json!({"text": "Hm"}), "turn ends: Hm"),
            (Finish, json!({"summary": "Hm"}), "closed the run: Hm"),
            (Reasoning, json!({"text": "Hm"}), "\n  thought: Hm"),
            (AgentEnd, error, "ends with an error: crashed"),
            (ModelCall, failed, "model m\n  error: {\"code\":500}"),
            (ToolCall, refused, "used x({\"n\":1}) -> error: no"),
            (WorldEvent, json!({"n": 1}), "the world: {\"n\":1}"),
        ] {
            assert_eq!(words(kind, payload), shown);
        }
    }

    /// A long step keeps its first two thirds and last third, counted in characters.
    #[test]
    fn a_long_step_keeps_its_start_and_its_end() {
        assert_eq!(cut(&"é".repeat(STEP_CHARS)), "é".repeat(STEP_CHARS));
        let long = format!("{}X{}", "é".repeat(1_333), "ü".repeat(667));
        let note = "\n[... 1 characters cut from the middle of this step ...]\n";
        let kept = format!("{}{note}{}", "é".repeat(1_333), "ü".repeat(667));
        assert_eq!(cut(&long), kept);
    }

    /// Only a branch that failed its check has steps to check.
    #[test]
    fn only_a_failed_check_counts() {
        let trace = |status, check: Option<Value>| {
            let check = check.map(|c| testkit::event(1, None, EventKind::Check, c));
            let mut trace = trace(&["a"], check.into_iter().collect());
            trace.branch.status = status;
            FailedRun::of(&trace).is_some()
        };
        let failed = || Some(json!({"passed": false}));
        assert!(trace(BranchStatus::Failed, failed()));
        assert!(!trace(BranchStatus::Passed, Some(json!({"passed": true}))));
        assert!(!trace(BranchStatus::Failed, None));
        assert!(!trace(BranchStatus::Failed, Some(json!({"passed": true}))));
        assert!(!trace(BranchStatus::Running, failed()));
    }
}
