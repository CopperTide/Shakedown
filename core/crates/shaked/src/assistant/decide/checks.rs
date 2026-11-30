//! Step checks: questions about each step of a failed run's agents, and what the answers say of
//! where to look first (design C1 of `eval/assistant/decisions`).
//!
//! **An index, never a filter.** The run is read as before, and the hints come after it. On 15
//! held-out cases with planted faults, a step that was right was among the first 3 in 0.91 of
//! them, and "the last write first" had one in 0.80: no real gain was shown. A model that read
//! only the top steps did worse, so nothing is left out because of them.
//!
//! **Not as in the experiment** (see [`run`](super::run) for the state):
//! - A call has at most 64 questions. There, one had 65: a host refused that many.
//! - The questions come in the order of the steps. There they were shuffled, by three seeds.
//! - Runs there had 17 to 36 steps and fit in one state. A longer run is read in windows
//!   ([`windows`](super::windows)). Each starts with the task and ends with the final check,
//!   and nothing in it says that other steps are missing. Only part of the run may be checked.
//!   None of this was measured.
//! - A step that wasn't checked isn't ranked, and is named. There, every step had answers.
//! - One answer that can't be trusted throws away its whole call.

use std::{future::Future, sync::Arc, time::Duration};

use futures_util::{future::BoxFuture, stream, FutureExt, StreamExt};
use serde::Serialize;

use super::{
    call::{in_order, Answer, Answers, Call, Question, YesNo, MAX_QUESTIONS},
    run::{FailedRun, Step, ABOUT, OUTCOME},
    windows::{windows, Window},
    Decider, NAME,
};
use crate::{
    assistant::{
        kept::{self, Kept},
        spending::Spending,
    },
    model::EventKind,
    trace::Trace,
};

/// Changes whenever the answers to the same call would mean something else: kept answers of
/// another version are not used.
const VERSION: &str = "1";
/// How many calls are made at once.
const AT_ONCE: usize = 4;
/// The most calls for one run: four rounds of four, which can end while a run is read and in
/// [`WAIT`] (a call with 35,000 tokens took 0.4 s). They hold 1,024 questions, about 500 steps,
/// and cost at most $0.18 even if each state were as long as the model reads. The first steps
/// are asked about first, since the earliest cause is what is looked for.
const MAX_CALLS: usize = 16;
/// How long one call may take.
const PATIENCE: Duration = Duration::from_secs(10);
/// How long the hints may take once the run is read.
pub const WAIT: Duration = Duration::from_secs(3);
/// The most of a state, in bytes of JSON: 100,000 tokens at four bytes a token. A third is left
/// as a margin, since the model counted a token for each 2.7 to 3.3 bytes of our requests: at
/// 2.7, this is about 150,000 tokens.
const MAX_STATE: usize = 400_000;
/// From this probability on, steps are ranked in their order, as in the experiment.
const THRESHOLD: f64 = 0.5;
/// How many steps the hints name: the experiment measured the first three.
const HINTS: usize = 3;
/// The block of hints. Nothing from a run is ever in it.
pub const BLOCK: &str = "step_checks";

/// A question of C1, asked of the steps it is for.
struct Check {
    name: &'static str,
    of: fn(EventKind) -> bool,
    /// `{sid}` stands for the step's name.
    instructions: &'static str,
    criteria: YesNo,
    /// The answer that speaks against the step.
    bad: bool,
    /// The hint when this question stood out.
    hint: &'static str,
}

/// The questions of C1, word for word.
const CHECKS: [Check; 4] = [
    Check {
        name: "supported",
        of: decides,
        instructions: "Look at step {sid}. Is what its agent decides or claims there supported \
by what that agent had seen in earlier steps?",
        criteria: YesNo {
            yes: "Supported: earlier steps show it.",
            no: "Not supported: no earlier step shows it, or one shows otherwise.",
        },
        bad: false,
        hint: "what its agent decides or claims may not be supported by what it had seen",
    },
    Check {
        name: "contradicts",
        of: |_| true,
        instructions: "Does step {sid} contradict the result of an earlier step?",
        criteria: YesNo {
            yes: "Yes, it contradicts an earlier result.",
            no: "No contradiction.",
        },
        bad: true,
        hint: "it may contradict the result of an earlier step",
    },
    Check {
        name: "conflict",
        of: |kind| kind == EventKind::ToolCall,
        instructions: "Does what the system answered in step {sid} contradict what a system \
answered in another step, or the final check?",
        criteria: YesNo {
            yes: "Yes, the answers disagree.",
            no: "No, they agree or are unrelated.",
        },
        bad: true,
        hint: "what the system answered may contradict another answer or the final check",
    },
    Check {
        name: "handover",
        of: hands_over,
        instructions: "Does step {sid} pass on something wrong, or leave out something the \
receiver needs?",
        criteria: YesNo {
            yes: "Yes, it passes on something wrong or incomplete.",
            no: "No, what it passes on is right and enough.",
        },
        bad: true,
        hint: "it may pass on something wrong, or leave out something its receiver needs",
    },
];

fn hands_over(kind: EventKind) -> bool {
    use EventKind::{Delegation, Handoff, Message, Report};
    matches!(kind, Handoff | Message | Report | Delegation)
}

fn decides(kind: EventKind) -> bool {
    use EventKind::{Finish, Idle, ModelCall, Reasoning};
    hands_over(kind) || matches!(kind, ModelCall | Reasoning | Finish | Idle)
}

/// The questions asked of `step`: none of a step of the run itself.
fn checks_of(step: &Step) -> impl Iterator<Item = &'static Check> + '_ {
    let mine = |check: &&Check| step.agent.is_some() && (check.of)(step.kind);
    CHECKS.iter().filter(mine)
}

impl Check {
    /// The name of this question about `step`.
    fn about(&self, step: &Step) -> String {
        format!("{}_{}", self.name, step.name())
    }

    fn question(&self, step: &Step) -> Question {
        Question::Noul {
            instructions: self.instructions.replace("{sid}", &step.name()),
            criteria: self.criteria.clone(),
        }
    }
}

// ------------------------------------------------------------------ the calls

#[derive(Serialize)]
struct State {
    about: &'static str,
    outcome: &'static str,
    #[serde(serialize_with = "in_order")]
    steps: Vec<(String, String)>,
}

/// The calls that check the steps of `run`, the first steps first: at most [`MAX_CALLS`], with
/// as many questions each as one takes.
fn calls(run: &FailedRun) -> Vec<Call> {
    let size = |step: &Step| json_size(&step.name()) + json_size(&step.shown()) + 2;
    let sizes: Vec<usize> = run.steps.iter().map(size).collect();
    // The task and the check are in every state, and `about` and `outcome` are short.
    let always: usize = run.start.iter().chain([&run.check]).map(size).sum();
    let room = MAX_STATE.saturating_sub(always + 1_000);
    let windows = windows(&sizes, room);
    let calls = windows.iter().flat_map(|window| of_window(run, window));
    calls.take(MAX_CALLS).collect()
}

/// The bytes `text` takes as JSON.
fn json_size(text: &str) -> usize {
    serde_json::to_string(text).map_or(0, |json| json.len())
}

fn of_window(run: &FailedRun, window: &Window) -> Vec<Call> {
    let questions: Vec<(String, Question)> = (run.steps[window.asked.clone()].iter())
        .flat_map(|step| checks_of(step).map(|check| (check.about(step), check.question(step))))
        .collect();
    let state = state(run, window);
    let chunks = questions.chunks(MAX_QUESTIONS);
    chunks
        .filter_map(|asked| Call::new(&state, asked.to_vec()))
        .collect()
}

fn state(run: &FailedRun, window: &Window) -> State {
    let shown = &run.steps[window.shown.clone()];
    let steps = run.start.iter().chain(shown).chain([&run.check]);
    State {
        about: ABOUT,
        outcome: OUTCOME,
        steps: steps.map(|s| (s.name(), s.shown())).collect(),
    }
}

// ------------------------------------------------------------------ the answers

/// What stood out at a step: its worst answer.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Hint {
    seq: i64,
    score: f64,
    said: &'static str,
}

/// The worst answer to the questions about `step`; `None` unless every one was answered.
fn worst(step: &Step, answers: &Answers) -> Option<Hint> {
    let mut worst: Option<Hint> = None;
    for check in checks_of(step) {
        let Answer::Noul { noul } = answers.get(&check.about(step))? else {
            return None;
        };
        let score = if check.bad { *noul } else { 1.0 - noul };
        if worst.is_none_or(|w| score > w.score) {
            worst = Some(Hint {
                seq: step.seq,
                score,
                said: check.hint,
            });
        }
    }
    worst
}

/// `hints`, which are in the order of their steps, in the order to look at them: those at or
/// above [`THRESHOLD`] as they are, then the rest by score, the earlier of two equal ones first.
fn ranked(hints: Vec<Hint>) -> Vec<Hint> {
    let (mut first, mut rest): (Vec<Hint>, Vec<Hint>) =
        (hints.into_iter()).partition(|h| h.score >= THRESHOLD);
    rest.sort_by(|a, b| b.score.total_cmp(&a.score));
    first.append(&mut rest);
    first
}

/// What the step checks of a run came to.
#[derive(Debug)]
pub struct Checked {
    /// For the model, to read after the run: a block of at most 5 lines, made only of our own
    /// words, step numbers and probabilities. `None` when no step was checked.
    pub block: Option<String>,
    /// For the person, in a few words.
    pub said: String,
}

/// The hints that `answers` give for `run`.
fn checked(run: &FailedRun, answers: &Answers, kept: bool) -> Checked {
    let asked = run.steps.iter().filter(|s| checks_of(s).next().is_some());
    let asked: Vec<(i64, Option<Hint>)> = asked.map(|s| (s.seq, worst(s, answers))).collect();
    let (total, missed) = (asked.len(), missed(&asked));
    let hints = ranked(asked.into_iter().filter_map(|(_, hint)| hint).collect());
    let some = !hints.is_empty();
    Checked {
        said: said(hints.len(), total, kept),
        block: some.then(|| block(&hints, total, &missed)),
    }
}

/// The steps without a hint, in order: each run of them between two that have one as a range.
fn missed(asked: &[(i64, Option<Hint>)]) -> String {
    let gaps = asked.chunk_by(|a, b| a.1.is_none() == b.1.is_none());
    let gap = |all: &[(i64, Option<Hint>)]| match all {
        [(_, Some(_)), ..] | [] => None,
        [(only, _)] => Some(only.to_string()),
        [(first, _), .., (last, _)] => Some(format!("{first} to {last}")),
    };
    let gaps: Vec<String> = gaps.filter_map(gap).collect();
    gaps.join(", ")
}

fn block(hints: &[Hint], total: usize, missed: &str) -> String {
    let mut out = format!(
        "<{BLOCK}>A decision model ({NAME}) guessed where to look first in this run. Its guesses \
         aren't evidence, can be wrong and can miss the cause: read the steps themselves before \
         you name one as the cause. Nothing above was left out because of them."
    );
    for Hint { seq, score, said } in &hints[..hints.len().min(HINTS)] {
        out.push_str(&format!("\n- step {seq}: {said} (probability {score:.2})"));
    }
    let checked = hints.len();
    out.push_str(&format!("\nChecked: {checked} of {total} agent steps."));
    if !missed.is_empty() {
        out.push_str(&format!(" Not checked: {missed}. Read these as usual."));
    }
    format!("{out}</{BLOCK}>")
}

fn said(checked: usize, total: usize, kept: bool) -> String {
    let steps = if total == 1 { "step" } else { "steps" };
    let before = if kept { " earlier" } else { "" };
    match checked {
        0 => format!("{NAME} couldn't check the steps"),
        n if n == total => format!("{NAME} checked {n} {steps}{before}"),
        n => format!("{NAME} checked {n} of {total} {steps}{before}"),
    }
}

// ------------------------------------------------------------------ asking

/// What checks the steps of runs.
pub struct Checker<'a> {
    pub decider: &'a Decider,
    pub http: &'a reqwest::Client,
    pub kept: Kept<'a>,
    /// The question's: each call holds what it may cost there first.
    pub spending: &'a Spending,
}

/// A failed run's steps, and the calls that check them.
pub struct Prepared {
    run: FailedRun,
    calls: Vec<Call>,
}

/// The step checks of the run of `trace`, if it failed and they ask anything. Making them
/// takes a while for a long run (the text of every step, up to 16 states of 400 KB), so it is
/// done on a thread of its own: the task that reads the run goes on meanwhile.
pub async fn prepare(trace: Arc<Trace>) -> Option<Prepared> {
    let made = tokio::task::spawn_blocking(move || {
        let run = FailedRun::of(&trace)?;
        let calls = calls(&run);
        (!calls.is_empty()).then_some(Prepared { run, calls })
    });
    made.await.ok()?
}

impl Checker<'_> {
    /// Checks the steps of a `prepared` run with what is answered until `enough`. A call that
    /// is still open then is dropped and counts at its estimate.
    pub async fn check(&self, prepared: &Prepared, enough: impl Future<Output = ()>) -> Checked {
        let Prepared { run, calls } = prepared;
        // A slow or failed call never holds up the others.
        let asking: Vec<BoxFuture<'_, Option<(Answers, bool)>>> =
            calls.iter().map(|call| self.one(call).boxed()).collect();
        let mut asking = stream::iter(asking).buffer_unordered(AT_ONCE);
        let mut enough = std::pin::pin!(enough);
        let (mut answers, mut kept) = (Answers::new(), true);
        loop {
            let next = tokio::select! {
                next = asking.next() => next,
                () = &mut enough => break,
            };
            match next {
                Some(Some((given, was_kept))) => {
                    answers.extend(given);
                    kept &= was_kept;
                }
                Some(None) => {}
                None => break,
            }
        }
        checked(run, &answers, kept)
    }

    /// The answers to `call`, and whether they were kept from an earlier one.
    async fn one(&self, call: &Call) -> Option<(Answers, bool)> {
        if let Some(answers) = self.kept_for(call).await {
            return Some((answers, true));
        }
        let asked = (self.spending, PATIENCE);
        let given = self.decider.ask(self.http, call, asked).await?;
        let key = self.key(call, &given.version);
        self.kept.put(&key, &given.answers).await;
        Some((given.answers, false))
    }

    /// The answers kept for `call` from the version of the model that last answered at this
    /// base, if any. Answers of an older one are not used once a newer one answered; and none
    /// before one answered since shaked started, since only an answer says its version.
    async fn kept_for(&self, call: &Call) -> Option<Answers> {
        let key = self.key(call, &self.decider.latest()?);
        let before: Option<Answers> = self.kept.get(&key).await;
        before.filter(|kept| call.accepts(kept))
    }

    fn key(&self, call: &Call, version: &str) -> String {
        kept_key(self.decider.base(), version, call.body())
    }
}

/// Where the answers of `version` of the model (dated, as it said it) at `base` to a call of
/// `body` are kept. The body has the state, the questions, the model asked for and who may
/// serve it.
fn kept_key(base: &str, version: &str, body: &str) -> String {
    kept::key(&["step checks", VERSION, base, version, body])
}

#[cfg(test)]
mod tests;
