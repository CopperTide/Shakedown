//! A conversation: what it shows, what the model is sent, and the answer being worked on.
//!
//! An answer is worked on by shaked, not by the page that asked: closing the page or losing the
//! connection changes nothing, and any page can follow along. A page that subscribes gets the
//! whole conversation and then each change, with nothing missed in between.

use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{broadcast, oneshot, watch};

mod imports;
mod turns;
mod ui;

pub use imports::Planned;
pub use turns::Keep;

use super::{
    hands::{Given, Requests},
    llm::Usage,
    options::Options,
    tools::only_reads,
    transcript::{Body, CallOutcome, Item, SubagentState, ToolItem, ToolState},
};

/// How many changes a slow page may fall behind before it is sent the whole conversation again.
const BACKLOG: usize = 1024;
/// The longest title made from a question, in characters.
const MAX_TITLE: usize = 70;

/// What is saved of a conversation.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Saved {
    items: Vec<Item>,
    /// What the model is sent: turns of content blocks. Only ever added to.
    messages: Vec<Value>,
    usage: Usage,
    #[serde(default)]
    options: Options,
    /// A fingerprint of the instructions and tools `messages` were made under.
    #[serde(default)]
    frame: String,
    /// The model that answered last.
    #[serde(default)]
    model: String,
    /// The last look at a page the model was given; forgotten when the conversation starts over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    look: Option<Given>,
    /// How many looks the model was given.
    #[serde(default)]
    looks: u64,
    /// The last project brief the model was given; forgotten when the conversation starts over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    brief: Option<String>,
    /// The imports from git whose plan was shown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    imports: Vec<Planned>,
}

impl Saved {
    /// Leaves out the models' thinking. The words, calls and results stay.
    fn forget_thinking(&mut self) {
        self.messages.iter_mut().for_each(without_thinking);
        self.messages.retain(|m| m["content"] != json!([]));
    }
}

/// The person's decision on a call that waits.
#[derive(Debug, Clone, Deserialize)]
pub struct Decision {
    pub allow: bool,
    /// What they want instead, when they said no.
    #[serde(default)]
    pub note: Option<String>,
}

/// The answer being worked on.
struct Working {
    stop: watch::Sender<bool>,
    waiting: HashMap<u64, oneshot::Sender<Decision>>,
}

struct State {
    title: String,
    saved: Saved,
    working: Option<Working>,
    /// What waits for a page. Never saved.
    ui: Requests,
    /// The newest look of the calls running now. It counts as given, and is saved, only once
    /// their results are in what the model is sent ([`Session::push_results`]).
    unsent_look: Option<Given>,
    /// Deleted: nothing of it is saved any more.
    forgotten: bool,
}

pub struct Session {
    pub id: String,
    state: Mutex<State>,
    changes: broadcast::Sender<Value>,
}

/// Why a question or a decision can't be taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// An answer is still being worked on.
    Busy,
    /// Nothing waits for that decision (any more).
    NotWaiting,
    /// The conversation was deleted.
    Deleted,
}

impl Session {
    pub fn new(id: String, options: Options) -> Session {
        let saved = Saved {
            options,
            ..Saved::default()
        };
        Session::with("New chat".into(), id, saved)
    }

    /// A saved conversation. Calls that were open when shaked stopped are marked as stopped,
    /// for the person and for the model, and both are told whether each may have happened. The
    /// person also reads why an answer has no end.
    pub fn open(id: &str, title: &str, doc: &str) -> anyhow::Result<Session> {
        let saved = serde_json::from_str(doc)?;
        let session = Session::with(title.into(), id.into(), saved);
        session.close_open_calls(after_restart);
        session.tell_cut_off();
        Ok(session)
    }

    fn with(title: String, id: String, saved: Saved) -> Session {
        let state = State {
            title,
            saved,
            working: None,
            ui: Requests::default(),
            unsent_look: None,
            forgotten: false,
        };
        Session {
            id,
            state: Mutex::new(state),
            changes: broadcast::channel(BACKLOG).0,
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Tells the pages that follow. Called with the state held, so changes arrive in order.
    fn tell(&self, change: Value) {
        let _ = self.changes.send(change);
    }

    fn view_of(&self, s: &State) -> Value {
        json!({
            "type": "session",
            "id": self.id,
            "title": s.title,
            "running": s.working.is_some(),
            "items": s.saved.items,
            "usage": s.saved.usage,
            "ui": s.ui.listed(),
        })
    }

    /// The whole conversation, as a page draws it.
    pub fn view(&self) -> Value {
        self.view_of(&self.state())
    }

    /// The whole conversation, and every change from that moment on.
    pub fn follow(&self) -> (Value, broadcast::Receiver<Value>) {
        let state = self.state();
        (self.view_of(&state), self.changes.subscribe())
    }

    pub fn title(&self) -> String {
        self.state().title.clone()
    }

    pub fn options(&self) -> Options {
        self.state().saved.options.clone()
    }

    /// Keeps a deleted conversation from being saved again by the answer it was working on.
    pub fn forget(&self) {
        self.state().forgotten = true;
    }

    pub fn is_forgotten(&self) -> bool {
        self.state().forgotten
    }

    pub fn is_running(&self) -> bool {
        self.state().working.is_some()
    }

    /// What to save: the title and the document.
    pub fn document(&self) -> (String, String) {
        let s = self.state();
        let doc = serde_json::to_string(&s.saved).unwrap_or_default();
        (s.title.clone(), doc)
    }

    // ------------------------------------------------------------ the answer being worked on

    /// Begins an answer; what it returns turns true when the person stops it.
    pub fn begin(&self, question: &str) -> Result<watch::Receiver<bool>, Refused> {
        let mut s = self.state();
        if s.forgotten {
            return Err(Refused::Deleted);
        }
        if s.working.is_some() {
            return Err(Refused::Busy);
        }
        let (stop, stopped) = watch::channel(false);
        s.working = Some(Working {
            stop,
            waiting: HashMap::new(),
        });
        if s.saved.items.is_empty() {
            s.title = title_of(question);
        }
        self.tell(json!({"type": "state", "running": true, "title": s.title}));
        Ok(stopped)
    }

    /// Ends the answer; nothing of it stays open.
    pub fn finish(&self, usage: &Usage) {
        self.close_open_calls(after_end);
        let mut s = self.state();
        s.working = None;
        s.unsent_look = None;
        if s.ui.clear() {
            self.tell_ui(&s);
        }
        s.saved.usage.add(usage);
        let total = &s.saved.usage;
        self.tell(json!({"type": "state", "running": false, "title": s.title, "usage": total}));
    }

    /// Stops the answer being worked on, if there is one.
    pub fn stop(&self) {
        if let Some(w) = &self.state().working {
            let _ = w.stop.send(true);
        }
    }

    /// Waits for the person's decision on item `id`: no, when the answer ends first.
    pub fn wait_for(&self, id: u64) -> oneshot::Receiver<Decision> {
        let (decide, decided) = oneshot::channel();
        if let Some(w) = &mut self.state().working {
            w.waiting.insert(id, decide);
        }
        decided
    }

    /// Passes on the person's decision on item `id`. A second one is refused, so one click
    /// never runs a call twice.
    pub fn decide(&self, id: u64, decision: Decision) -> Result<(), Refused> {
        let mut s = self.state();
        let waiting = s.working.as_mut().and_then(|w| w.waiting.remove(&id));
        let decide = waiting.ok_or(Refused::NotWaiting)?;
        decide.send(decision).map_err(|_| Refused::NotWaiting)
    }

    // ------------------------------------------------------------ what it shows

    /// Adds an item; its id.
    pub fn show(&self, body: Body) -> u64 {
        let mut s = self.state();
        let id = s.saved.items.last().map_or(1, |i| i.id + 1);
        let item = Item { id, body };
        self.tell(json!({"type": "item", "item": item}));
        s.saved.items.push(item);
        id
    }

    /// Adds `piece` to the text of item `id`.
    pub fn grow(&self, id: u64, piece: &str) {
        let mut s = self.state();
        if let Some(Body::Text { text } | Body::Thinking { text }) = body_mut(&mut s, id) {
            text.push_str(piece);
            self.tell(json!({"type": "delta", "id": id, "text": piece}));
        }
    }

    /// Changes the tool call that item `id` shows.
    pub fn update(&self, id: u64, change: impl FnOnce(&mut ToolItem)) {
        let mut s = self.state();
        let Some(Body::Tool(tool)) = body_mut(&mut s, id) else {
            return;
        };
        change(tool);
        let item = s.saved.items.iter().find(|i| i.id == id);
        self.tell(json!({"type": "item", "item": item}));
    }

    /// The state of the tool call that item `id` shows.
    pub fn tool_state(&self, id: u64) -> Option<ToolState> {
        match body_mut(&mut self.state(), id) {
            Some(Body::Tool(tool)) => Some(tool.state),
            _ => None,
        }
    }

    // ------------------------------------------------------------ what the model is sent

    pub fn messages(&self) -> Vec<Value> {
        self.state().saved.messages.clone()
    }

    /// Adds a turn of content blocks.
    pub fn push(&self, role: &str, blocks: Vec<Value>) {
        if !blocks.is_empty() {
            let turn = json!({"role": role, "content": blocks});
            self.state().saved.messages.push(turn);
        }
    }

    /// Says which instructions and tools the next calls are made under. Claude's thinking only
    /// goes with those it was made under, so after a change (an update of Shakedown) the old
    /// thinking is left out. The words, calls and results stay.
    pub fn use_frame(&self, frame: &str) {
        let mut s = self.state();
        if s.saved.frame == frame {
            return;
        }
        if !s.saved.frame.is_empty() {
            s.saved.forget_thinking();
        }
        s.saved.frame = frame.to_string();
    }

    /// Says which model answers next. Thinking only goes back to the model that made it, so
    /// after a switch (another tier or provider) the old thinking is left out. A model that
    /// `thinks` (Claude's, whose thinking is on) then gets the calls and results of the answer
    /// under way as words ([`turns`]): its API wants an open tool loop to go on with the
    /// thinking that started it.
    pub fn use_model(&self, model: &str, thinks: bool) {
        let mut s = self.state();
        if s.saved.model != model {
            s.saved.forget_thinking();
            if thinks {
                turns::close_open_turn(&mut s.saved.messages);
            }
            s.saved.model = model.to_string();
        }
    }

    /// True while a tool loop is open: the answer's last call asked for tools, and no plain
    /// question came since.
    pub fn in_tool_loop(&self) -> bool {
        turns::in_tool_loop(&self.state().saved.messages)
    }

    /// Shortens the results of the step before whose calls only `reads`, as `keep` says, for a
    /// last call that can't pay to read them; true when it changed any. They weren't sent yet,
    /// so the cache is whole. A result of a call that changes something stays whole.
    pub fn leave_out_results(&self, keep: Keep, reads: &dyn Fn(&str, &Value) -> bool) -> bool {
        turns::leave_out_results(&mut self.state().saved.messages, keep, reads)
    }

    /// Starts over from `messages`: the only time what the model is sent isn't just added to.
    /// The last look and the last brief are forgotten with them, so the next ones are sent.
    pub fn restart_from(&self, messages: Vec<Value>) {
        let mut s = self.state();
        s.saved.messages = messages;
        s.saved.look = None;
        s.unsent_look = None;
        s.saved.brief = None;
    }

    /// True when `brief` isn't the last one the model was given.
    pub fn brief_is_new(&self, brief: &str) -> bool {
        self.state().saved.brief.as_deref() != Some(brief)
    }

    /// Adds a question's turn. The `brief` it carries counts as given from now on, and not
    /// before: an answer that ends earlier leaves it to the next question.
    pub fn push_question(&self, blocks: Vec<Value>, brief: Option<String>) {
        let mut s = self.state();
        s.saved
            .messages
            .push(json!({"role": "user", "content": blocks}));
        if brief.is_some() {
            s.saved.brief = brief;
        }
    }

    /// Says that the last answer was cut off, when it has neither an end nor an error. Other notices
    /// come while an answer goes on.
    fn tell_cut_off(&self) {
        let cut_off = |i: &Item| {
            let error = matches!(i.body, Body::Notice { error: true, .. });
            !error && !matches!(i.body, Body::End { .. })
        };
        if self.state().saved.items.last().is_some_and(cut_off) {
            self.show(Body::Notice {
                text: "Shakedown was restarted before this answer was finished.".into(),
                error: true,
                retry: true,
                switched: None,
            });
        }
    }

    /// Marks every open call as stopped, and answers those the model still waits for: a
    /// conversation with a call and no result is refused by every provider. `why` says what
    /// became of a call from the state it was in, for the person and for the model.
    /// A call that only reads (`reads`) changed nothing, whatever became of it.
    fn close_open_calls(&self, why: impl Fn(Option<ToolState>, bool) -> &'static str) {
        let options = self.options();
        let unanswered = unanswered(&self.state().saved, &options);
        let open: Vec<u64> = (self.state().saved.items.iter())
            .filter(|i| matches!(&i.body, Body::Tool(t) if t.state.is_open()))
            .map(|i| i.id)
            .collect();
        for id in open {
            self.update(id, |t| {
                let reads = only_reads(&options, &t.name, &t.input);
                t.result = Some(why(Some(t.state), reads).into());
                // One that waited never ran; one that only reads changed nothing.
                t.outcome = CallOutcome::of(!reads && t.state == ToolState::Running);
                t.state = ToolState::Stopped;
                t.progress = None;
                let rows = t.subagents.iter_mut().flatten();
                for row in rows.filter(|r| r.state.is_open()) {
                    row.state = SubagentState::Stopped;
                    row.doing = None;
                }
            });
        }
        let results = unanswered.into_iter().map(|(id, state, reads)| {
            let why = why(state, reads);
            json!({"type": "tool_result", "tool_use_id": id, "content": why, "is_error": true})
        });
        self.push("user", results.collect());
    }
}

/// What became of a call that only reads, when its answer ended or shaked stopped first.
const ONLY_READ: &str =
    "This call only reads, and its result was lost when the answer ended. Nothing changed: \
     make it again if you still need what it reads.";

/// What became of a call that was in `state` when its answer ended.
fn after_end(state: Option<ToolState>, reads: bool) -> &'static str {
    match state {
        _ if reads => ONLY_READ,
        Some(ToolState::Waiting) => {
            "The answer ended while this call waited for the person. It never ran."
        }
        _ => {
            "The answer ended before this call did. If it was running, it may still finish, so \
             check before you make it again."
        }
    }
}

/// What became of a call that was in `state` when shaked stopped. Only one that still waited
/// for the person, or was refused by them, surely never ran. Of any other the result is lost.
fn after_restart(state: Option<ToolState>, reads: bool) -> &'static str {
    match state {
        _ if reads => ONLY_READ,
        Some(ToolState::Waiting) => {
            "Shakedown was restarted while this call waited for the person. It never ran."
        }
        Some(ToolState::Denied) => "The person said no to this call. It never ran.",
        _ => {
            "Shakedown was restarted before the result of this call was kept. The call may have \
             happened, in full or in part. Check what it did before you make it again."
        }
    }
}

fn without_thinking(message: &mut Value) {
    if let Some(blocks) = message["content"].as_array_mut() {
        blocks.retain(|b| b["type"] != "thinking" && b["type"] != "redacted_thinking");
    }
}

fn body_mut(s: &mut State, id: u64) -> Option<&mut Body> {
    let mut items = s.saved.items.iter_mut().rev();
    items.find(|i| i.id == id).map(|i| &mut i.body)
}

/// The last turn's tool calls, when it is the model's, so nothing has answered them: each one's
/// id and the state its item is in. A turn's calls are shown in order and nothing is shown after
/// them while it waits for results, so they are the last items. A call that isn't shown yet has
/// no state. Whether each only reads is known from the call itself, under `options`.
fn unanswered(saved: &Saved, options: &Options) -> Vec<(Value, Option<ToolState>, bool)> {
    let last = saved.messages.last().filter(|m| m["role"] == "assistant");
    let blocks = last.and_then(|m| m["content"].as_array());
    let calls = (blocks.into_iter().flatten()).filter(|b| b["type"] == "tool_use");
    let mut shown = (saved.items.iter().rev()).filter_map(|i| match &i.body {
        Body::Tool(tool) => Some(tool),
        _ => None,
    });
    let mut out: Vec<_> = (calls.rev())
        .map(|call| {
            let item = shown.next().filter(|t| call["name"] == t.name.as_str());
            let name = call["name"].as_str().unwrap_or_default();
            let reads = only_reads(options, name, &call["input"]);
            (call["id"].clone(), item.map(|t| t.state), reads)
        })
        .collect();
    out.reverse();
    out
}

fn title_of(question: &str) -> String {
    let line = question.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = line.chars().take(MAX_TITLE).collect();
    match (short.is_empty(), short.len() < line.len()) {
        (true, _) => "New chat".into(),
        (false, true) => format!("{}…", short.trim_end()),
        (false, false) => short,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        Session::new("s".into(), Options::default())
    }

    fn call(state: ToolState) -> Body {
        Body::Tool(ToolItem {
            name: "runs_fork".into(),
            input: json!({}),
            state,
            progress: None,
            subagents: None,
            approval: None,
            result: None,
            seconds: None,
            outcome: None,
        })
    }

    fn state_of(view: &Value, i: usize) -> &Value {
        &view["items"][i]["state"]
    }

    #[test]
    fn a_decision_counts_once() {
        let s = session();
        s.begin("Fix it").unwrap();
        let id = s.show(call(ToolState::Waiting));
        let mut decided = s.wait_for(id);
        let yes = || Decision {
            allow: true,
            note: None,
        };
        assert_eq!(s.decide(99, yes()), Err(Refused::NotWaiting));
        assert_eq!(s.decide(id, yes()), Ok(()));
        assert!(decided.try_recv().unwrap().allow);
        assert_eq!(s.decide(id, yes()), Err(Refused::NotWaiting));
    }

    #[test]
    fn one_answer_at_a_time() {
        let s = session();
        s.begin("One").unwrap();
        assert_eq!(s.begin("Two").unwrap_err(), Refused::Busy);
        s.finish(&Usage::default());
        assert!(s.begin("Two").is_ok());
        assert_eq!(s.title(), "Two", "no item was shown yet");
    }

    /// A follower gets the conversation as it is, then each change after it, once.
    #[test]
    fn a_follower_misses_nothing() {
        let s = session();
        let id = s.show(Body::Text { text: "He".into() });
        let (view, mut changes) = s.follow();
        assert_eq!(view["items"][0]["text"], "He");
        s.grow(id, "llo");
        assert_eq!(
            changes.try_recv().unwrap(),
            json!({"type": "delta", "id": id, "text": "llo"})
        );
        assert!(changes.try_recv().is_err());
        assert_eq!(s.view()["items"][0]["text"], "Hello");
    }

    /// A conversation cut off mid-call opens again as one the model can go on with.
    #[test]
    fn a_restart_closes_open_calls() {
        let s = session();
        s.begin("Go").unwrap();
        s.show(call(ToolState::Running));
        s.push(
            "assistant",
            vec![json!({"type": "tool_use", "id": "t1", "name": "runs_fork", "input": {}})],
        );
        let (title, doc) = s.document();
        let back = Session::open("s", &title, &doc).unwrap();
        assert_eq!(state_of(&back.view(), 0), "stopped");
        let last = back.messages().pop().unwrap();
        assert_eq!(last["content"][0]["tool_use_id"], "t1");
        assert!(!back.is_running());
        let again = Session::open("s", &title, &back.document().1).unwrap();
        assert_eq!(again.messages().len(), 2, "closed once");
        let told = again.view();
        assert_eq!(told["items"].as_array().unwrap().len(), 2, "told once");
        assert_eq!(told["items"][1]["retry"], true);
    }

    /// The model's turn of one call per state, each shown in it.
    fn called(s: &Session, states: &[ToolState]) {
        let used = |i: usize| json!({"type": "tool_use", "id": i, "name": "runs_fork"});
        s.push("assistant", (0..states.len()).map(used).collect());
        for state in states {
            s.show(call(*state));
        }
    }

    /// `s` as it opens after a restart, and what the model is then told of its calls.
    fn reopened(s: &Session) -> (Session, Vec<String>) {
        let (title, doc) = s.document();
        let back = Session::open("s", &title, &doc).unwrap();
        let told = told(&back);
        (back, told)
    }

    /// What the last turn says of each call.
    fn told(s: &Session) -> Vec<String> {
        let turn = s.messages().pop().unwrap();
        let blocks = turn["content"].as_array().unwrap().iter();
        blocks
            .map(|b| b["content"].as_str().unwrap().into())
            .collect()
    }

    /// Thinking goes back only to the model that made it; the words stay for any other.
    #[test]
    fn thinking_goes_only_to_the_model_that_made_it() {
        let s = session();
        let reply = || {
            vec![
                json!({"type": "thinking", "thinking": "hm", "signature": "x"}),
                json!({"type": "text", "text": "Hi"}),
            ]
        };
        s.use_model("anthropic:haiku", true);
        s.push("assistant", reply());
        s.use_model("anthropic:haiku", true);
        assert_eq!(s.messages()[0]["content"], json!(reply()), "the same model");
        s.use_model("anthropic:sonnet", true);
        let text = json!([{"type": "text", "text": "Hi"}]);
        assert_eq!(s.messages()[0]["content"], text);
    }

    /// A question, and a tool loop of one call that thought first.
    fn looped(s: &Session) {
        s.push("user", vec![json!({"type": "text", "text": "Why?"})]);
        s.push(
            "assistant",
            vec![
                json!({"type": "thinking", "thinking": "hm", "signature": "x"}),
                json!({"type": "tool_use", "id": "t1", "name": "runs_steps", "input": {}}),
            ],
        );
        s.push(
            "user",
            vec![json!({"type": "tool_result", "tool_use_id": "t1", "content": "ok"})],
        );
    }

    /// A model that thinks and takes over in the middle of a tool loop gets the loop as words,
    /// so no call is left open without the thinking that made it; one that doesn't think gets
    /// the calls as they are.
    #[test]
    fn a_thinking_model_that_takes_over_mid_loop_gets_the_loop_as_words() {
        let s = session();
        s.use_model("anthropic:haiku", true);
        looped(&s);
        s.use_model("openrouter:other", false);
        assert!(
            json!(s.messages()).to_string().contains("tool_use"),
            "not thinking"
        );
        s.use_model("anthropic:sonnet", true);
        let sent = s.messages();
        assert!(!json!(sent).to_string().contains("thinking"));
        assert_eq!(
            sent[1]["content"][0]["text"],
            "[I called runs_steps (t1) with {}]"
        );
        let result = "<call_result of=\"runs_steps (t1)\" ended=\"done\">\nok\n</call_result>";
        assert_eq!(sent[2]["content"][0]["text"], result);
    }

    /// After a restart, only a call that still waited (or got a no) is said never to have run.
    /// Of one that was running, and of one whose result was lost, the outcome is unknown. The
    /// person is shown the same.
    #[test]
    fn a_restart_says_which_calls_may_have_happened() {
        let s = session();
        s.show(call(ToolState::Waiting)); // a call before this turn
        let (done, running) = (ToolState::Done, ToolState::Running);
        called(&s, &[done, running, ToolState::Denied, ToolState::Waiting]);
        let (back, told) = reopened(&s);
        let says = ["may have", "may have", "said no", "never ran"];
        for (text, says) in told.iter().zip(says) {
            assert!(text.contains(says), "{says}: {text}");
            assert_eq!(text.contains("Check what it did"), says == "may have");
        }
        let shown = back.view()["items"].clone();
        assert_eq!(
            (&shown[2]["state"], &shown[4]["state"]),
            (&json!("stopped"), &json!("stopped"))
        );
        assert_eq!(
            (&shown[2]["result"], &shown[4]["result"]),
            (&json!(told[1]), &json!(told[3]))
        );
        // The page reads it from a field: the one that was running may have happened.
        let outcomes: Vec<&Value> = (0..5).map(|i| &shown[i]["outcome"]).collect();
        let unknown = json!("unknown");
        let want = [
            &Value::Null,
            &Value::Null,
            &unknown,
            &Value::Null,
            &Value::Null,
        ];
        assert_eq!(outcomes, want, "{shown}");
    }

    /// A call that was never shown, or whose item is another call's, isn't said to be safe.
    #[test]
    fn a_call_without_its_item_may_have_happened() {
        let s = session();
        s.show(call(ToolState::Waiting));
        let used = |name: &str| json!({"type": "tool_use", "id": name, "name": name});
        s.push("assistant", vec![used("runs_fork"), used("worlds_put")]);
        let (_, told) = reopened(&s);
        assert_eq!(told.len(), 2);
        assert!(told.iter().all(|t| t.contains("may have")), "{told:?}");
    }

    /// A call that only reads, such as `delegate`, changed nothing however it ended, and the
    /// model is told so after a stop and after a restart.
    #[test]
    fn a_call_that_only_reads_changed_nothing() {
        let delegated = |s: &Session| {
            let tasks = json!({"tasks": []});
            let used = json!({"type": "tool_use", "id": "d", "name": "delegate", "input": tasks});
            s.push("assistant", vec![used]);
            s.show(Body::Tool(ToolItem {
                name: "delegate".into(),
                input: tasks,
                state: ToolState::Running,
                progress: None,
                subagents: None,
                approval: None,
                result: None,
                seconds: None,
                outcome: None,
            }));
        };
        let s = session();
        delegated(&s);
        let (back, said) = reopened(&s);
        assert!(
            said[0].contains("only read") && !said[0].contains("may have"),
            "{said:?}"
        );
        assert_eq!(back.view()["items"][0]["result"], json!(said[0]));
        assert_eq!(back.view()["items"][0]["outcome"], Value::Null);
        let s = session();
        s.begin("Go").unwrap();
        delegated(&s);
        s.finish(&Usage::default());
        assert!(told(&s)[0].contains("Nothing changed"));
    }

    /// When the answer ends first, the same difference is told.
    #[test]
    fn an_end_says_which_calls_may_still_finish() {
        let s = session();
        s.begin("Go").unwrap();
        called(&s, &[ToolState::Running, ToolState::Waiting]);
        s.finish(&Usage::default());
        let told = told(&s);
        assert!(told[0].contains("may still finish"), "{}", told[0]);
        assert!(told[1].contains("never ran"), "{}", told[1]);
        let shown = s.view()["items"].clone();
        let outcomes = (&shown[0]["outcome"], &shown[1]["outcome"]);
        assert_eq!(outcomes, (&json!("unknown"), &Value::Null), "{shown}");
    }

    #[test]
    fn a_restart_after_a_notice_that_is_no_error_is_told() {
        let s = session();
        s.begin("Go").unwrap();
        s.show(Body::Notice {
            text: "This chat got long.".into(),
            error: false,
            retry: false,
            switched: None,
        });
        let (title, doc) = s.document();
        let back = Session::open("s", &title, &doc).unwrap();
        assert_eq!(back.view()["items"][1]["retry"], true);
    }

    #[test]
    fn thinking_made_under_other_instructions_is_left_out() {
        let s = session();
        let turn = vec![
            json!({"type": "thinking", "thinking": "hm", "signature": "x"}),
            json!({"type": "text", "text": "Hi."}),
        ];
        s.use_frame("a");
        s.push("assistant", turn.clone());
        s.use_frame("a");
        assert_eq!(s.messages()[0]["content"], json!(turn));
        s.use_frame("b");
        assert_eq!(s.messages()[0]["content"], json!([turn[1]]));
    }

    /// A brief is sent once, again after it changed, and again once the conversation was
    /// summarized: the model no longer has it then. It is kept with the conversation.
    #[test]
    fn a_brief_is_sent_when_the_model_does_not_have_it() {
        let s = session();
        assert!(s.brief_is_new("a"));
        s.push_question(asked(), Some("a".into()));
        assert!(!s.brief_is_new("a"));
        let (title, doc) = s.document();
        let back = Session::open("s", &title, &doc).unwrap();
        assert!(!back.brief_is_new("a"), "kept");
        assert!(back.brief_is_new("b"));
        back.restart_from(vec![]);
        assert!(back.brief_is_new("a"));
    }

    /// A brief counts as given only with the question that carries it: one whose answer ended
    /// before the question reached what the model is sent is sent again.
    #[test]
    fn a_brief_counts_as_given_only_with_its_question() {
        let s = session();
        assert!(s.brief_is_new("a"));
        assert!(s.brief_is_new("a"), "looking gives nothing");
        s.push_question(asked(), None);
        assert!(s.brief_is_new("a"));
        s.push_question(asked(), Some("a".into()));
        assert!(!s.brief_is_new("a"));
        assert_eq!(s.messages().len(), 2);
    }

    fn asked() -> Vec<Value> {
        vec![json!({"type": "text", "text": "Why?"})]
    }

    #[test]
    fn a_deleted_conversation_takes_no_question() {
        let s = session();
        s.forget();
        assert_eq!(s.begin("Hi").unwrap_err(), Refused::Deleted);
    }

    #[test]
    fn a_title_is_the_first_question_cut_short() {
        assert_eq!(title_of("  why did\nthis fail? "), "why did this fail?");
        assert_eq!(title_of(" "), "New chat");
        let long = title_of(&"word ".repeat(40));
        assert!(long.ends_with('…') && long.chars().count() <= MAX_TITLE + 1);
    }
}
