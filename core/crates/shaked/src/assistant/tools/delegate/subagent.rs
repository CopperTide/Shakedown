//! One subagent: its own conversation with the model, only tools that read, and limits of its
//! own. It ends with a checked report or, when it has none, with why and what it found. Each
//! call adds to the question's spending as it ends, so the parent's limit sees it at once and a
//! stopped subagent's spending still counts.

use std::time::{Duration, Instant};

use futures_util::future::join_all;
use serde_json::{json, Value};

use super::{
    report::{self, Report, REPORT},
    warm::Warm,
    Board,
};
use crate::assistant::{
    llm::{self, Call, Delta, Failure, Model, Reply, Stop, Usage},
    tools::{tool_result, unusable, Needs, Told, Toolbox},
    transcript::Subagent as Row,
};
use crate::text::{cut, one_line};

/// The most model calls one subagent makes, its last one included.
pub const MAX_CALLS: u32 = 10;
/// The most one subagent's model calls, and those of its tools, may cost, in dollars.
pub const MAX_COST_USD: f64 = 0.25;
/// The most calls of one reply that run, and the most of each result it reads, in bytes. With
/// `MAX_CALLS`, this bounds its context, and so what one model call can cost.
const MAX_AT_ONCE: usize = 4;
const MAX_READ: usize = 10_000;
/// How long one subagent may work before its last call.
pub const MAX_TIME: Duration = Duration::from_secs(4 * 60);
/// How long that last call may take.
pub const LAST_CALL_TIME: Duration = Duration::from_secs(60);
const MAX_TOKENS: u64 = 4_000;
/// The most of its own words a subagent without a report passes on, in bytes.
const MAX_FOUND: usize = 4_000;

/// What it is told when it answers without calling a tool.
const NO_REPORT: &str = "You haven't reported yet. Go on with your task, or end it with the \
report tool.";
const CUT_OFF: &str = "Your reply was cut off at its length limit. Make it shorter.";
const LAST_CALL: &str = "This is your last call. Call report now, alone, with what you have; say \
in open_questions what you couldn't settle.";

/// Why a subagent had to stop before it reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    Calls,
    Cost,
    Time,
    /// The question's own limit, which its subagents share.
    Question,
}

impl Limit {
    pub fn as_str(self) -> &'static str {
        match self {
            Limit::Calls => "calls",
            Limit::Cost => "cost",
            Limit::Time => "time",
            Limit::Question => "question",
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
        }
    }
}

/// A subagent, and all it was given.
pub struct Subagent<'a> {
    pub tools: &'a Toolbox,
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
    usage: Usage,
    /// Its own words.
    said: String,
}

/// What came of one of its calls.
enum Answer {
    Told(bool, String, Usage),
    Reported(Report),
}

impl Subagent<'_> {
    /// Works on the task until it reports, fails or reaches a limit. `warm` lets those with the
    /// same prompt start once its first answer begins.
    pub async fn work(&self, mut warm: Warm) -> Ended {
        let mut w = Work::new(&self.task);
        let deadline = tokio::time::Instant::from_std(w.started + MAX_TIME);
        loop {
            match self.limit(&w) {
                // The others share this limit: one more call of each would go far over it.
                Some(Limit::Question) => {
                    let why = Limit::Question.why();
                    return w.ended(Some(Limit::Question), Some(why));
                }
                Some(limit) => return self.last_call(&mut w, &mut warm, limit).await,
                None => {}
            }
            match tokio::time::timeout_at(deadline, self.step(&mut w, &mut warm)).await {
                Ok(None) => {}
                Ok(Some(ended)) => return ended,
                Err(_) => return self.last_call(&mut w, &mut warm, Limit::Time).await,
            }
        }
    }

    /// The limit reached before the next call, if one is: then it is the last.
    fn limit(&self, w: &Work) -> Option<Limit> {
        match () {
            _ if w.steps + 1 >= MAX_CALLS => Some(Limit::Calls),
            _ if w.usage.cost_usd >= MAX_COST_USD => Some(Limit::Cost),
            _ if w.started.elapsed() >= MAX_TIME => Some(Limit::Time),
            _ if self.tools.spending.is_spent() => Some(Limit::Question),
            _ => None,
        }
    }

    /// One model call and the calls it asks for; `Some` once the subagent has ended.
    async fn step(&self, w: &mut Work, warm: &mut Warm) -> Option<Ended> {
        self.doing("thinking".into());
        let reply = match self.call(w, warm).await {
            Ok(reply) => reply,
            Err(f) => return Some(w.ended(None, Some(f.message))),
        };
        match reply.stop {
            Stop::Refused => {
                let why = "The model declined this task.".to_string();
                return Some(w.ended(None, Some(why)));
            }
            Stop::Length => {
                w.heard(&reply, true);
                w.tell(CUT_OFF);
                return None;
            }
            Stop::End | Stop::Tools => w.heard(&reply, false),
        }
        self.answer(w, reply.tool_calls()).await
    }

    /// Runs the calls of one reply, all at once; `Some` once one of them is a report that fits.
    async fn answer(&self, w: &mut Work, calls: Vec<(String, String, Value)>) -> Option<Ended> {
        if calls.is_empty() {
            w.tell(NO_REPORT);
            return None;
        }
        let running = (calls.iter().enumerate())
            .map(|(at, (_, name, input))| self.nth(at, name, input.clone()));
        let (mut results, mut report) = (vec![], None);
        for ((id, ..), answer) in calls.iter().zip(join_all(running).await) {
            match answer {
                Answer::Reported(fits) => report = report.or(Some(fits)),
                Answer::Told(ok, text, usage) => {
                    w.usage.add(&usage);
                    results.push(tool_result(id, (ok, text)));
                }
            }
        }
        self.show(w);
        if let Some(report) = report {
            return Some(w.reported(report, None));
        }
        w.messages.push(json!({"role": "user", "content": results}));
        None
    }

    /// Call number `at` of one reply. Only the first few run, besides a report.
    async fn nth(&self, at: usize, name: &str, input: Value) -> Answer {
        if at >= MAX_AT_ONCE && name != REPORT {
            let why = format!("Error: only {MAX_AT_ONCE} calls run at once. Make this one again.");
            return Answer::Told(false, why, Usage::default());
        }
        self.one(name, input).await
    }

    /// One call it made. A report is checked; any other call must be one it may make.
    async fn one(&self, name: &str, input: Value) -> Answer {
        if name == REPORT {
            return match report::checked(&self.tools.ctx(), input).await {
                Ok(report) => Answer::Reported(report),
                Err(why) => Answer::Told(false, format!("Error: {why}"), Usage::default()),
            };
        }
        if let Some(why) = self.refused(name, &input).await {
            return Answer::Told(false, format!("Error: {why}"), Usage::default());
        }
        self.doing(one_line(&format!("{name} {input}"), 80));
        let doing = |what: String| self.doing(format!("{name}: {what}"));
        let rows = |_: Vec<Row>| {};
        let told = Told {
            doing: &doing,
            subagents: &rows,
        };
        let outcome = self.tools.run(name, input, &told).await;
        self.tools.spending.add(&outcome.usage, true);
        Answer::Told(outcome.ok, cut(&outcome.text, MAX_READ), outcome.usage)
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

    /// The call made once a limit is reached: it must report with what it has.
    async fn last_call(&self, w: &mut Work, warm: &mut Warm, limit: Limit) -> Ended {
        w.close_calls(&limit.why());
        w.tell(&format!("{} {LAST_CALL}", limit.why()));
        self.doing("writing its report".into());
        let reply = match tokio::time::timeout(LAST_CALL_TIME, self.call(w, warm)).await {
            Ok(Ok(reply)) => reply,
            Ok(Err(f)) => return w.ended(Some(limit), Some(f.message)),
            Err(_) => return w.ended(Some(limit), Some("its last call took too long".into())),
        };
        w.heard(&reply, true);
        let calls = reply.tool_calls();
        let Some((_, _, input)) = calls.into_iter().find(|(_, name, _)| name == REPORT) else {
            return w.ended(
                Some(limit),
                Some("it didn't report in its last call".into()),
            );
        };
        match report::checked(&self.tools.ctx(), input).await {
            Ok(report) => w.reported(report, Some(limit)),
            Err(why) => w.ended(Some(limit), Some(why)),
        }
    }

    /// One model call. Those that wait for it may start once its answer begins, or ends.
    async fn call(&self, w: &mut Work, warm: &mut Warm) -> Result<Reply, Failure> {
        let call = Call {
            model: &self.model,
            tools: &self.specs,
            system: &self.system,
            messages: &w.messages,
            max_tokens: MAX_TOKENS,
            cache: self.tools.options.cache,
            schema: None,
        };
        let mut heard = |_: Delta| warm.go();
        let reply = llm::call(&self.tools.state.stream_http, &call, &mut heard).await;
        warm.go();
        let reply = reply?;
        self.tools.spending.add(&reply.usage, true);
        w.steps += 1;
        w.usage.add(&reply.usage);
        self.show(w);
        Ok(reply)
    }

    fn show(&self, w: &Work) {
        let (steps, cost) = (w.steps, w.usage.cost_usd);
        self.board.change(self.at, |row| {
            row.steps = steps;
            row.cost_usd = cost;
        });
    }

    fn doing(&self, what: String) {
        self.board.change(self.at, |row| row.doing = Some(what));
    }
}

impl Work {
    fn new(task: &str) -> Work {
        let task = format!("<task>\n{}\n</task>", crate::assistant::prompt::inert(task));
        Work {
            messages: vec![json!({"role": "user", "content": [{"type": "text", "text": task}]})],
            started: Instant::now(),
            steps: 0,
            usage: Usage::default(),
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

    fn reported(&self, report: Report, limit: Option<Limit>) -> Ended {
        Ended {
            report: Some(report),
            found: None,
            ..self.ended(limit, None)
        }
    }

    /// The end without a report, or (with no `error`) the start of one with it.
    fn ended(&self, limit: Option<Limit>, error: Option<String>) -> Ended {
        let said = self.said.trim();
        Ended {
            report: None,
            limit,
            error,
            found: (!said.is_empty()).then(|| cut(said, MAX_FOUND)),
            steps: self.steps,
            usage: self.usage.clone(),
        }
    }
}
