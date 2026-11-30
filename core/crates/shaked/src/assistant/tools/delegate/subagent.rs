//! One subagent: its own conversation with the model, only tools that read, and limits of its
//! own. It ends with a checked report or, when it has none, with why and what it found. Its
//! spending is a part of the question's: each of its calls, and of its tools, holds what it may
//! cost there first, so a stopped subagent's calls still count.

use std::{
    future::Future,
    time::{Duration, Instant},
};

use futures_util::future::join_all;
use serde_json::{json, Value};

use super::{
    report::{self, Report, REPORT},
    warm::Warm,
    Board,
};
use crate::assistant::{
    llm::{self, Call, Delta, Failure, Model, Reply, Stop, Usage},
    spending::{bytes_of, estimate, Measured},
    tools::{tool_result, unusable, Needs, Told, Toolbox},
    transcript::Subagent as Row,
};
use crate::text::{cut, one_line};

/// The most model calls one subagent makes, its last one included.
pub const MAX_CALLS: u32 = 10;
/// The most one subagent's model calls, and those of its tools, may cost, in dollars. It is
/// checked between calls, so the call that reaches it can go over it.
pub const MAX_COST_USD: f64 = 0.25;
/// The most calls of one reply that run, and the most of each result it reads, in bytes. With
/// `MAX_CALLS`, this bounds its context, and so what one model call can cost.
const MAX_AT_ONCE: usize = 4;
const MAX_READ: usize = 10_000;
/// How long one subagent may work before its last call.
pub const MAX_TIME: Duration = Duration::from_secs(4 * 60);
/// How long that last call may take, and then how long its report's check may take.
pub const LAST_CALL_TIME: Duration = Duration::from_secs(60);
pub const LAST_CHECK_TIME: Duration = Duration::from_secs(30);
/// How long a subagent waits before its last call when the provider was overloaded or
/// rate-limited: the same call at once would most likely fail the same way.
const AFTER_OVERLOAD: Duration = Duration::from_secs(10);
const MAX_TOKENS: u64 = 4_000;
/// The most of its own words a subagent without a report passes on, in bytes.
const MAX_FOUND: usize = 4_000;

/// What it is told when it answers without calling a tool.
const NO_REPORT: &str = "You haven't reported yet. Go on with your task, or end it with the \
report tool.";
const CUT_OFF: &str = "Your reply was cut off at its length limit. Make it shorter.";
const LAST_CALL: &str = "This is your last call. Call report now, alone, with what you have; say \
in open_questions what you couldn't settle.";
/// What takes the place of results it was given when its prompt was too long to send: they are
/// most likely why.
const LEFT_OUT: &str = "Error: this result was left out: the prompt got too long to send.";
/// What takes their place when the provider refused the last call with them in it.
const REFUSED: &str =
    "Error: this result was left out: the model provider refused the request it was in.";

/// Why a subagent had to stop before it reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    Calls,
    Cost,
    Time,
    /// The question's own limit, which its subagents share.
    Question,
    /// A model call failed.
    Error,
}

impl Limit {
    pub fn as_str(self) -> &'static str {
        match self {
            Limit::Calls => "calls",
            Limit::Cost => "cost",
            Limit::Time => "time",
            Limit::Question => "question",
            Limit::Error => "error",
        }
    }

    fn why(self) -> String {
        match self {
            Limit::Calls => format!(
                "You have made {} of your {MAX_CALLS} model calls.",
                MAX_CALLS - 1
            ),
            Limit::Cost => format!("You have spent your ${MAX_COST_USD:.2}."),
            Limit::Time => format!("Your {} minutes are up.", MAX_TIME.as_secs() / 60),
            Limit::Question => "The assistant has spent what it may on this question.".into(),
            Limit::Error => "Your last model call failed.".into(),
        }
    }
}

/// A subagent, and all it was given.
pub struct Subagent<'a> {
    /// Its tools, with its own part of the question's spending.
    pub tools: Toolbox,
    pub model: Model,
    /// Its instructions: the same for every task of its agent.
    pub system: String,
    /// Its tools as the model is offered them, `report` last.
    pub specs: Vec<Value>,
    /// The tools it may use besides `report`.
    pub allowed: Vec<String>,
    pub task: String,
    pub board: &'a Board<'a>,
    /// Its row on the board.
    pub at: usize,
}

/// How a subagent ended.
pub struct Ended {
    pub report: Option<Report>,
    /// The limit that ended its work, if one did.
    pub limit: Option<Limit>,
    /// Why it has no report.
    pub error: Option<String>,
    /// Its own words, when it has no report.
    pub found: Option<String>,
    pub steps: u32,
    pub usage: Usage,
}

/// What a subagent has done so far.
struct Work {
    messages: Vec<Value>,
    started: Instant,
    steps: u32,
    /// Its prompt as the provider last counted it.
    measured: Measured,
    /// Its own words.
    said: String,
}

/// What came of one of its calls.
enum Answer {
    Told(bool, String),
    Reported(Report),
}

/// What comes after a step.
enum Next {
    Go,
    Ended(Ended),
    /// Its last call, at this limit.
    Last(Limit),
    /// Its last call, after a model call failed.
    Failed(Failure),
}

/// Why a model call wasn't answered.
enum Missed {
    /// The question can't pay for it: it isn't made.
    Spent,
    Failed(Failure),
}

impl Subagent<'_> {
    /// Works on the task until it reports, fails or reaches a limit. `warm` lets those with the
    /// same prompt start once its first answer begins.
    pub async fn work(&self, mut warm: Warm) -> Ended {
        let mut w = Work::new(&self.task);
        let deadline = tokio::time::Instant::from_std(w.started + MAX_TIME);
        loop {
            let next = match self.limit(&w) {
                Some(limit) => Next::Last(limit),
                None => match tokio::time::timeout_at(deadline, self.step(&mut w, &mut warm)).await
                {
                    Ok(next) => next,
                    Err(_) => Next::Last(Limit::Time),
                },
            };
            let (limit, why) = match next {
                Next::Go => continue,
                Next::Ended(ended) => return ended,
                Next::Last(limit) => (limit, limit.why()),
                Next::Failed(f) => (Limit::Error, w.after_failure(&f).await),
            };
            return self.last_call(&mut w, &mut warm, limit, &why).await;
        }
    }

    /// The limit of its own reached before the next call, if one is: then it is the last.
    fn limit(&self, w: &Work) -> Option<Limit> {
        match () {
            _ if w.steps + 1 >= MAX_CALLS => Some(Limit::Calls),
            _ if self.tools.spending.charged() >= MAX_COST_USD => Some(Limit::Cost),
            _ if w.started.elapsed() >= MAX_TIME => Some(Limit::Time),
            _ => None,
        }
    }

    /// One model call and the calls it asks for.
    async fn step(&self, w: &mut Work, warm: &mut Warm) -> Next {
        self.doing("thinking".into());
        let reply = match self.call(w, warm).await {
            Ok(reply) => reply,
            Err(Missed::Spent) => return Next::Ended(self.at_question_limit(w)),
            Err(Missed::Failed(f)) => return Next::Failed(f),
        };
        match reply.stop {
            Stop::Refused => {
                let why = "The model declined this task.".to_string();
                return Next::Ended(self.ended(w, None, Some(why)));
            }
            Stop::Length => {
                w.heard(&reply, true);
                w.tell(CUT_OFF);
                return Next::Go;
            }
            Stop::End | Stop::Tools => w.heard(&reply, false),
        }
        self.answer(w, reply.tool_calls()).await
    }

    /// The end at the question's limit: the others share it, so no call is made, not even to
    /// report.
    fn at_question_limit(&self, w: &Work) -> Ended {
        self.ended(w, Some(Limit::Question), Some(Limit::Question.why()))
    }

    /// Runs the calls of one reply, all at once; it has ended once one of them is a report that
    /// fits.
    async fn answer(&self, w: &mut Work, calls: Vec<(String, String, Value)>) -> Next {
        if calls.is_empty() {
            w.tell(NO_REPORT);
            return Next::Go;
        }
        let running = (calls.iter().enumerate())
            .map(|(at, (_, name, input))| self.nth(at, name, input.clone()));
        let (mut results, mut report) = (vec![], None);
        for ((id, ..), answer) in calls.iter().zip(join_all(running).await) {
            match answer {
                Answer::Reported(fits) => report = report.or(Some(fits)),
                Answer::Told(ok, text) => results.push(tool_result(id, (ok, text))),
            }
        }
        self.show(w);
        if let Some(report) = report {
            return Next::Ended(self.reported(w, report, None));
        }
        w.messages.push(json!({"role": "user", "content": results}));
        Next::Go
    }

    /// Call number `at` of one reply. Only the first few run, besides a report.
    async fn nth(&self, at: usize, name: &str, input: Value) -> Answer {
        if at >= MAX_AT_ONCE && name != REPORT {
            let why = format!("Error: only {MAX_AT_ONCE} calls run at once. Make this one again.");
            return Answer::Told(false, why);
        }
        self.one(name, input).await
    }

    /// One call it made. A report is checked; any other call must be one it may make.
    async fn one(&self, name: &str, input: Value) -> Answer {
        if name == REPORT {
            return match report::checked(&self.tools.ctx(), input).await {
                Ok(report) => Answer::Reported(report),
                Err(why) => Answer::Told(false, format!("Error: {why}")),
            };
        }
        if let Some(why) = self.refused(name, &input).await {
            return Answer::Told(false, format!("Error: {why}"));
        }
        self.doing(one_line(&format!("{name} {input}"), 80));
        let doing = |what: String| self.doing(format!("{name}: {what}"));
        let rows = |_: Vec<Row>| {};
        let told = Told {
            doing: &doing,
            subagents: &rows,
        };
        let outcome = self.tools.run(name, input, &told).await;
        Answer::Told(outcome.ok, outcome.read(MAX_READ))
    }

    /// Why it may not make this call, if it may not. This is checked when the call runs, not
    /// only in the list it was offered: a subagent only reads, and nobody is ever asked.
    async fn refused(&self, name: &str, input: &Value) -> Option<String> {
        if let Some(why) = unusable(input, false) {
            return Some(why);
        }
        if !self.allowed.iter().any(|t| t == name) {
            let mut yours = self.allowed.clone();
            yours.push(REPORT.into());
            return Some(format!(
                "{name} isn't one of your tools, so nothing ran. Your tools are: {}.",
                yours.join(", ")
            ));
        }
        let reads = self.tools.only_reads(name, input)
            && self.tools.needs(name, input).await == Needs::Nothing;
        (!reads).then(|| {
            format!(
                "{name} would change something or need the person's yes, and you can only read."
            )
        })
    }

    /// The call made once a limit is reached, told `why`: it must report with what it has. When
    /// the provider refuses it as it is (400), one of the results may be why (an image it can't
    /// read, a filter): it is made once more with them left out.
    async fn last_call(&self, w: &mut Work, warm: &mut Warm, limit: Limit, why: &str) -> Ended {
        w.close_calls(why);
        w.tell(&format!("{why} {LAST_CALL}"));
        self.doing("writing its report".into());
        let mut reply = self.timed_call(w, warm).await;
        if let Err(Missed::Failed(f)) = &reply {
            if f.bad_request && w.leave_out_results(REFUSED) {
                reply = self.timed_call(w, warm).await;
            }
        }
        let reply = match reply {
            Ok(reply) => reply,
            Err(Missed::Spent) => return self.at_question_limit(w),
            Err(Missed::Failed(f)) => return self.ended(w, Some(limit), Some(f.message)),
        };
        w.heard(&reply, true);
        let calls = reply.tool_calls();
        let Some((_, _, input)) = calls.into_iter().find(|(_, name, _)| name == REPORT) else {
            let why = "it didn't report in its last call".to_string();
            return self.ended(w, Some(limit), Some(why));
        };
        self.checked_last(w, limit, input).await
    }

    /// A model call within [`LAST_CALL_TIME`]; one that takes longer fails.
    async fn timed_call(&self, w: &mut Work, warm: &mut Warm) -> Result<Reply, Missed> {
        let timed = tokio::time::timeout(LAST_CALL_TIME, self.call(w, warm)).await;
        timed.unwrap_or_else(|_| {
            let why = Failure::fatal("its last call took too long");
            Err(Missed::Failed(why))
        })
    }

    /// The end with the report of the last call, checked within [`LAST_CHECK_TIME`].
    async fn checked_last(&self, w: &Work, limit: Limit, input: Value) -> Ended {
        let ctx = self.tools.ctx();
        match checked_within(LAST_CHECK_TIME, report::checked(&ctx, input)).await {
            Ok(report) => self.reported(w, report, Some(limit)),
            Err(why) => self.ended(w, Some(limit), Some(why)),
        }
    }

    /// One model call, once what it may cost is held. Those that wait for it may start once its
    /// answer begins, or once it ends in any way.
    async fn call(&self, w: &mut Work, warm: &mut Warm) -> Result<Reply, Missed> {
        let bytes = bytes_of(&self.system, &self.specs, &w.messages);
        let prompt = w.measured.prompt(&self.model, bytes);
        let held = self
            .tools
            .spending
            .hold(estimate(&self.model, prompt, MAX_TOKENS));
        let Some(hold) = held else {
            warm.go();
            return Err(Missed::Spent);
        };
        let call = self.request(&w.messages);
        let mut heard = |_: Delta| warm.go();
        let started = Instant::now();
        let reply = llm::call(&self.tools.state.stream_http, &call, &mut heard).await;
        warm.go();
        hold.ended(reply.as_ref().map(|r| &r.usage));
        let Ok(reply) = reply else {
            self.show(w);
            return reply.map_err(Missed::Failed);
        };
        w.measured
            .counted(&self.model, &reply.usage, (bytes, started));
        w.steps += 1;
        self.show(w);
        Ok(reply)
    }

    /// A model call with `messages`, its model, instructions and tools.
    fn request<'a>(&'a self, messages: &'a [Value]) -> Call<'a> {
        Call {
            model: &self.model,
            tools: &self.specs,
            system: &self.system,
            messages,
            max_tokens: MAX_TOKENS,
            cache: self.tools.options.cache,
            schema: None,
        }
    }

    fn show(&self, w: &Work) {
        let (steps, cost) = (w.steps, self.tools.spending.used().cost_usd);
        self.board.change(self.at, |row| {
            row.steps = steps;
            row.cost_usd = cost;
        });
    }

    fn doing(&self, what: String) {
        self.board.change(self.at, |row| row.doing = Some(what));
    }

    fn reported(&self, w: &Work, report: Report, limit: Option<Limit>) -> Ended {
        Ended {
            report: Some(report),
            found: None,
            ..self.ended(w, limit, None)
        }
    }

    /// The end without a report, or (with no `error`) the start of one with it.
    fn ended(&self, w: &Work, limit: Option<Limit>, error: Option<String>) -> Ended {
        let said = w.said.trim();
        Ended {
            report: None,
            limit,
            error,
            found: (!said.is_empty()).then(|| cut(said, MAX_FOUND)),
            steps: w.steps,
            usage: self.tools.spending.used(),
        }
    }
}

impl Work {
    fn new(task: &str) -> Work {
        let task = format!("<task>\n{}\n</task>", crate::assistant::prompt::inert(task));
        Work {
            messages: vec![json!({"role": "user", "content": [{"type": "text", "text": task}]})],
            started: Instant::now(),
            steps: 0,
            measured: Measured::default(),
            said: String::new(),
        }
    }

    /// Keeps a reply: whole, or (`words_only`) only its words, when its calls won't run.
    fn heard(&mut self, reply: &Reply, words_only: bool) {
        let blocks = reply.blocks.iter();
        let kept: Vec<Value> = match words_only {
            true => blocks.filter(|b| b["type"] == "text").cloned().collect(),
            false => blocks.cloned().collect(),
        };
        if !kept.is_empty() {
            self.messages
                .push(json!({"role": "assistant", "content": kept}));
        }
        self.said.push_str(&reply.text());
    }

    fn tell(&mut self, text: &str) {
        let block = json!({"type": "text", "text": text});
        self.messages
            .push(json!({"role": "user", "content": [block]}));
    }

    /// Answers the calls of the last reply that a limit cut off: a model call with no result
    /// for one of its calls is refused.
    fn close_calls(&mut self, why: &str) {
        let last = self.messages.last().filter(|m| m["role"] == "assistant");
        let blocks = last.and_then(|m| m["content"].as_array());
        let calls = (blocks.into_iter().flatten()).filter(|b| b["type"] == "tool_use");
        let results: Vec<Value> = calls
            .map(|c| tool_result(c["id"].as_str().unwrap_or_default(), (false, why.into())))
            .collect();
        if !results.is_empty() {
            self.messages
                .push(json!({"role": "user", "content": results}));
        }
    }

    /// What it is told after a model call `failed`, once it is worth calling again. A prompt too
    /// long to send is most likely the results' fault, and not only the last ones': then each
    /// becomes a short error. Any other failure leaves them as they are, to report from.
    async fn after_failure(&mut self, failed: &Failure) -> String {
        if failed.retry {
            tokio::time::sleep(AFTER_OVERLOAD).await;
        }
        let left_out = match failed.too_long {
            true => {
                self.leave_out_results(LEFT_OUT);
                " The results you were given are left out: they made your prompt too long."
            }
            false => "",
        };
        format!(
            "{}{left_out} It said: {}",
            Limit::Error.why(),
            failed.message
        )
    }

    /// Makes every result it was given the short error `why`; true when that changed any.
    fn leave_out_results(&mut self, why: &str) -> bool {
        let users = self.messages.iter_mut().filter(|m| m["role"] == "user");
        let blocks = users.filter_map(|m| m["content"].as_array_mut()).flatten();
        let results = blocks.filter(|b| b["type"] == "tool_result");
        let mut changed = false;
        for result in results.filter(|r| r["content"] != why) {
            result["content"] = json!(why);
            result["is_error"] = json!(true);
            changed = true;
        }
        changed
    }
}

/// What the `check` of a report gives within `limit`, or why there is nothing.
async fn checked_within<T>(
    limit: Duration,
    check: impl Future<Output = Result<T, String>>,
) -> Result<T, String> {
    let late = || {
        let seconds = limit.as_secs_f64();
        format!("its report could not be checked within {seconds} seconds")
    };
    let checked = tokio::time::timeout(limit, check).await;
    checked.unwrap_or_else(|_| Err(late()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// After a prompt too long to send, every result it was given becomes a short error, the
    /// older ones too: they may be what made it too long. Its words and the task stay.
    #[test]
    fn a_failed_call_leaves_out_every_result() {
        let mut w = Work::new("t");
        let result = |id| tool_result(id, (true, "x".repeat(MAX_READ)));
        w.messages
            .push(json!({"role": "assistant", "content": [{"type": "text", "text": "Hm"}]}));
        w.messages
            .push(json!({"role": "user", "content": [result("a")]}));
        w.messages
            .push(json!({"role": "assistant", "content": [{"type": "text", "text": "So"}]}));
        w.messages.push(
            json!({"role": "user", "content": [result("b"), {"type": "text", "text": "Note"}]}),
        );
        assert!(w.leave_out_results(LEFT_OUT));
        assert!(!w.leave_out_results(LEFT_OUT), "only once");
        for (at, n) in [(2, 0), (4, 0)] {
            assert_eq!(w.messages[at]["content"][n]["content"], LEFT_OUT);
            assert_eq!(w.messages[at]["content"][n]["is_error"], true);
        }
        assert_eq!(w.messages[4]["content"][1]["text"], "Note");
        assert!(w.messages[0].to_string().contains("<task>"));
    }

    /// The last call, its check and the wait after an overload each have a limit.
    #[test]
    fn the_last_call_and_its_check_have_time_limits() {
        assert_eq!(LAST_CALL_TIME, Duration::from_secs(60));
        assert_eq!(LAST_CHECK_TIME, Duration::from_secs(30));
        assert!(AFTER_OVERLOAD < LAST_CALL_TIME);
    }

    /// A check of the last report that never ends is given up at its limit, and says so; one
    /// that ends in time gives what it found.
    #[tokio::test]
    async fn the_last_check_is_given_up_at_its_limit() {
        let limit = Duration::from_millis(200);
        let started = Instant::now();
        let never = std::future::pending::<Result<(), String>>();
        let why = checked_within(limit, never).await.unwrap_err();
        assert!((limit..limit * 3).contains(&started.elapsed()));
        assert_eq!(why, "its report could not be checked within 0.2 seconds");
        let quick = async {
            tokio::time::sleep(limit / 4).await;
            Ok::<_, String>("checked")
        };
        assert_eq!(checked_within(limit, quick).await, Ok("checked"));
    }
}
