//! Working on one question: look at the screen, decide how to work, then call the model and the
//! tools it asks for until it has an answer, or reaches a limit.

use std::{
    collections::HashSet,
    panic::AssertUnwindSafe,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Instant,
};

use futures_util::{
    future::{join_all, BoxFuture},
    FutureExt,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::watch;

use super::{
    brief, compact,
    hands::Tab,
    kit::Kit,
    llm::{self, Call, Delta, Failure, Model, Reply, Stop, Usage, BAD_INPUT},
    models::{Models, NO_MODEL},
    options::{Options, Routing, Tier},
    prompt,
    router::{route, Asked, Plan, ReadFirst},
    screen::{Screen, Seen},
    session::Session,
    tools::{Needs, Outcome, Proposal, Toolbox, READ_RUN},
    transcript::{Approval, Body, End, ToolItem, ToolState},
};
use crate::{app::AppState, auth::Caller, text::cut_chars};

/// The most model calls one question takes.
const MAX_STEPS: usize = 40;
/// The most the assistant's own model calls for one question may cost, in dollars. What the
/// runs it starts cost is agreed to call by call.
const MAX_COST_USD: f64 = 3.0;
const MAX_TOKENS: u64 = 16_000;
/// What comes before the result of a call the person agreed to.
const AGREED: &str = "The person agreed, and this has been done. Result:";
/// What the model is told when what it asked for changed while the person decided.
const CHANGED: &str =
    "This changed after it was shown to the person, so nothing was done. Read the \
current version, then make the call again if it still makes sense.";
/// What it is told when a call broke in the middle.
const UNKNOWN: &str =
    "This broke while it was running, so its outcome is unknown. Check what is there \
before you make it again.";
/// How much of the last answer a router is shown, in characters.
const MAX_CONTEXT: usize = 600;

/// A question, and where it was asked.
pub struct Question {
    pub text: String,
    pub screen: Screen,
    /// The tab that asked: it does what the app tools ask for.
    pub tab: Tab,
}

/// Works on `question` until it is answered, stopped or fails, then saves the conversation.
/// `stopped` turns true when the person stops it.
pub async fn run(
    state: Arc<AppState>,
    caller: Arc<Caller>,
    session: Arc<Session>,
    question: Question,
    mut stopped: watch::Receiver<bool>,
) {
    let started = Instant::now();
    let turn = Turn {
        options: session.options(),
        state,
        caller,
        session,
        spent: Arc::default(),
        stopped: stopped.clone(),
        shown: AtomicBool::new(false),
        put: AtomicBool::new(false),
    };
    let text = question.text.clone();
    let end = tokio::select! {
        end = AssertUnwindSafe(turn.answer(question)).catch_unwind() => end,
        _ = stopped.wait_for(|s| *s) => Ok(End::Stopped),
    };
    // Whatever happened, the question is there and the conversation must be able to go on.
    turn.show_question(&text, None);
    let end = end.unwrap_or_else(|_| {
        eprintln!("shaked: the assistant's answer ended in a panic");
        turn.fail("Something went wrong in Shakedown. Try again.", true)
    });
    turn.close(&text, end, started).await;
}

/// What a question has used so far.
#[derive(Default)]
struct Spent {
    total: Usage,
    /// The part that went to routing and to reading runs.
    helpers: Usage,
}

struct Turn {
    state: Arc<AppState>,
    caller: Arc<Caller>,
    session: Arc<Session>,
    options: Options,
    spent: Arc<Mutex<Spent>>,
    stopped: watch::Receiver<bool>,
    /// True once the question is shown.
    shown: AtomicBool,
    /// True once the question is in what the model is sent.
    put: AtomicBool,
}

/// What was worked out for a question before its turn is put to the model.
struct Prepared<'a> {
    kit: &'a Kit,
    plan: &'a Plan,
    seen: &'a Seen,
    read: &'a [String],
}

/// A tool call the model made, and the item that shows it.
struct Made {
    name: String,
    input: Value,
    item: u64,
}

impl Turn {
    /// Shows the question, once. An answer can end while its screen is still looked up, and a
    /// page that asked waits to see its question.
    fn show_question(&self, text: &str, seeing: Option<String>) {
        if !self.shown.swap(true, Ordering::Relaxed) {
            self.session.show(Body::User {
                text: text.into(),
                seeing,
                at: chrono::Utc::now(),
            });
        }
    }

    /// Ends the answer: what it used is shown, and the conversation is saved.
    async fn close(&self, question: &str, end: End, started: Instant) {
        if !self.put.load(Ordering::Relaxed) {
            // It ended before the model was asked; a later question may be about this one.
            let text = json!({"type": "text", "text": question});
            self.session.push("user", vec![text]);
        }
        let (usage, helpers) = {
            let spent = self.spent.lock().unwrap_or_else(|e| e.into_inner());
            (spent.total.clone(), spent.helpers.clone())
        };
        self.session.show(Body::End {
            end,
            usage: usage.clone(),
            helpers,
            seconds: started.elapsed().as_secs_f64(),
        });
        self.session.finish(&usage);
        super::save(&self.state, &self.caller, &self.session).await;
    }

    fn add(&self, usage: &Usage, helper: bool) {
        add(&self.spent, usage, helper);
    }

    fn cost(&self) -> f64 {
        let spent = self.spent.lock().unwrap_or_else(|e| e.into_inner());
        spent.total.cost_usd
    }

    fn fail(&self, text: impl Into<String>, retry: bool) -> End {
        self.session.show(Body::Notice {
            text: text.into(),
            error: true,
            retry,
        });
        End::Failed
    }

    async fn answer(&self, question: Question) -> End {
        let ctx = crate::ops::OpCtx {
            blind: self.options.blind,
            ..crate::ops::OpCtx::as_caller(&self.state, self.caller.clone())
        };
        let seen = question.screen.look(&ctx).await;
        let seeing = (!seen.label.is_empty()).then(|| seen.label.clone());
        self.show_question(&question.text, seeing);
        let Some(models) = Models::of(&self.state, &self.caller).await else {
            return self.fail(NO_MODEL, false);
        };
        let models = models.routed_by(self.options.fast_router);
        let tools = self.toolbox(&models, &question.tab);
        self.session.use_frame(&frame(&tools.specs()));
        compact::if_long(&self.state, &self.session, &models, |u| self.add(u, true)).await;
        let kit = Kit::of(&tools.ctx().project).await;
        let plan = self.plan(&models, &seen, &question.text, &kit).await;
        let read = self.read_first(&tools, &plan, &seen).await;
        let prepared = Prepared {
            kit: &kit,
            plan: &plan,
            seen: &seen,
            read: &read,
        };
        self.put(&tools, &prepared, &question.text).await;
        self.work(models, &tools, plan.tier, &seen, &question.text)
            .await
    }

    /// Adds the question's turn to what the model is sent, after everything that is cached:
    /// the brief if the model doesn't have it as it is now, and the skill the plan loads.
    async fn put(&self, tools: &Toolbox, prepared: &Prepared<'_>, question: &str) {
        // A blind evaluation hides what the project's items say about the run.
        let brief = match self.options.brief && !self.options.blind {
            true => Some(brief::of(tools, prepared.kit).await),
            false => None,
        };
        let brief = brief.filter(|b| self.session.brief_is_new(b));
        let project = self.state.project_for(&self.caller).current().await;
        let skill = prepared.plan.skill.as_deref();
        let asked = prompt::Asked {
            project: &project.map_or("none open".into(), |p| p.config.name.clone()),
            seen: &prepared.seen.text,
            read_first: prepared.read,
            brief: brief.as_deref(),
            skill: skill.and_then(|name| prepared.kit.skill(name)),
            text: question,
        };
        let asked = json!({"type": "text", "text": prompt::question(&asked)});
        self.session.push_question(vec![asked], brief);
        self.put.store(true, Ordering::Relaxed);
    }

    /// The tools of this answer, for the tab that asked.
    fn toolbox(&self, models: &Models, tab: &Tab) -> Toolbox {
        Toolbox {
            state: self.state.clone(),
            caller: self.caller.clone(),
            options: self.options.clone(),
            helper: Arc::new(Mutex::new(models.helper().clone())),
            stopped: self.stopped.clone(),
            agreed: None,
            session: self.session.clone(),
            tab: tab.clone(),
            page_missed: Arc::default(),
        }
    }

    // ------------------------------------------------------------ before the first call

    /// How to work on the question, shown to the person. A skill the question names with
    /// `/name` at its start wins over the router, which then has none to pick.
    async fn plan(&self, models: &Models, seen: &Seen, question: &str, kit: &Kit) -> Plan {
        let named = kit.asked_for(question).map(|s| s.name.clone());
        let context = last_answer(&self.session.messages());
        let asked = Asked {
            seen,
            question,
            context: &cut_chars(&context, MAX_CONTEXT),
            skills: match named {
                Some(_) => &[],
                None => &kit.skills,
            },
        };
        let mut plan = match self.options.routing {
            Routing::Off => Plan::unrouted(Tier::Main),
            Routing::Question | Routing::Step => {
                route(&self.state.http, &models.routers, &asked).await
            }
        };
        plan.tier = self.options.tier.unwrap_or(plan.tier);
        plan.skill = named.or(plan.skill);
        self.add(&plan.usage, true);
        self.show_plan(models, &plan);
        plan
    }

    fn show_plan(&self, models: &Models, plan: &Plan) {
        self.session.show(Body::Plan {
            tier: plan.tier.as_str().into(),
            model: models.at(plan.tier).label(),
            read_first: plan.read_first.iter().map(|r| r.as_str().into()).collect(),
            skill: plan.skill.clone(),
            router: plan.router.clone(),
            seconds: plan.seconds,
        });
    }

    /// What the plan reads before the first call, all at once. Nothing here fails the question:
    /// what can't be read is left for the model to find out.
    async fn read_first(&self, tools: &Toolbox, plan: &Plan, seen: &Seen) -> Vec<String> {
        let mut reads: Vec<BoxFuture<'_, Option<String>>> = vec![];
        for what in &plan.read_first {
            let found = first_call(*what, plan, seen);
            if let Some((name, input)) = found.filter(|(name, _)| tools.offers(name)) {
                reads.push(self.read_one(tools, name, input).boxed());
            }
        }
        join_all(reads).await.into_iter().flatten().collect()
    }

    /// One read before the first call, with the call it answers; `None` when it failed.
    async fn read_one(&self, tools: &Toolbox, name: &'static str, input: Value) -> Option<String> {
        let item = self.show_call(name, &input, ToolState::Running);
        let outcome = self.run_call(tools, item, name, input.clone()).await;
        let text = format!("{name}({input}):\n{}", outcome.text);
        outcome.ok.then_some(text)
    }

    // ------------------------------------------------------------ the loop

    async fn work(
        &self,
        mut models: Models,
        tools: &Toolbox,
        mut tier: Tier,
        seen: &Seen,
        question: &str,
    ) -> End {
        let specs = tools.specs();
        let mut made_before = HashSet::new();
        for step in 1..=MAX_STEPS {
            if step > 1 && self.options.routing == Routing::Step && self.options.tier.is_none() {
                tier = self.next_tier(&models, seen, question).await;
            }
            let last = step == MAX_STEPS || self.cost() >= MAX_COST_USD;
            if last {
                self.session.push(
                    "user",
                    vec![json!({"type": "text", "text": prompt::LAST_STEP})],
                );
            }
            let reply = match self.call_or_switch(&mut models, tools, tier, &specs).await {
                Ok(reply) => reply,
                Err(f) => return self.fail(f.message, f.retry),
            };
            if let Some(end) = self.unfinished(&reply) {
                return end;
            }
            self.session.push("assistant", reply.blocks.clone());
            match self.after(tools, &reply, last, &mut made_before).await {
                Some(end) => return end,
                None => super::save(&self.state, &self.caller, &self.session).await,
            }
        }
        End::Limit
    }

    /// The end of the answer, for a reply that isn't whole. Nothing it asked for is run. A
    /// refused one is never sent back; of one that was cut off, only its words are.
    fn unfinished(&self, reply: &Reply) -> Option<End> {
        match reply.stop {
            Stop::End | Stop::Tools => None,
            Stop::Refused => Some(self.fail("The model declined to answer this.", false)),
            Stop::Length => {
                let words = reply.blocks.iter().filter(|b| b["type"] == "text");
                self.session.push("assistant", words.cloned().collect());
                let why = "The answer got too long and was cut off. Ask for a smaller part.";
                Some(self.fail(why, false))
            }
        }
    }

    /// What follows a reply: the end of the answer, or (`None`) the results of its calls.
    async fn after(
        &self,
        tools: &Toolbox,
        reply: &Reply,
        last: bool,
        made_before: &mut HashSet<String>,
    ) -> Option<End> {
        let calls = reply.tool_calls();
        if last && !calls.is_empty() {
            // The calls are answered when the turn closes, so the conversation can go on.
            self.session.show(Body::Notice {
                text: "Stopped at the limit for one question. Ask again to go on.".into(),
                error: false,
                retry: false,
            });
        }
        match calls.is_empty() {
            _ if last => return Some(End::Limit),
            true => return Some(End::Done),
            false => {}
        }
        let results = self.results(tools, calls, made_before).await;
        self.session.push_results(results);
        None
    }

    /// The tier for the next call, from what the last results show.
    async fn next_tier(&self, models: &Models, seen: &Seen, question: &str) -> Tier {
        let messages = self.session.messages();
        let context = messages.last().map(|m| m["content"].to_string());
        let context = format!("last results: {}", context.unwrap_or_default());
        let asked = Asked {
            seen,
            question,
            context: &context,
            skills: &[],
        };
        let plan = route(&self.state.http, &models.routers, &asked).await;
        self.add(&plan.usage, true);
        plan.tier
    }

    /// Calls the model; when its provider fails, goes on with the backup, if there is one.
    async fn call_or_switch(
        &self,
        models: &mut Models,
        tools: &Toolbox,
        tier: Tier,
        specs: &[Value],
    ) -> Result<Reply, Failure> {
        let failure = match self.call(models.at(tier), specs).await {
            Ok(reply) => return Ok(reply),
            Err(f) => f,
        };
        let Some(backup) = models.backup.take() else {
            return Err(failure);
        };
        let text = format!(
            "{} Going on with {} instead.",
            failure.message,
            backup.at(tier).label()
        );
        self.session.show(Body::Notice {
            text,
            error: false,
            retry: false,
        });
        *models = *backup;
        tools.use_helper(models.helper());
        self.call(models.at(tier), specs).await
    }

    /// One model call, its words shown as they come.
    async fn call(&self, model: &Model, specs: &[Value]) -> Result<Reply, Failure> {
        let messages = self.session.messages();
        let call = Call {
            model,
            tools: specs,
            system: prompt::system(),
            messages: &messages,
            max_tokens: MAX_TOKENS,
            cache: self.options.cache,
            schema: None,
        };
        let mut open = None;
        let mut show = |delta: Delta| open = Some(self.stream(open, delta));
        let reply = llm::call(&self.state.stream_http, &call, &mut show).await?;
        self.add(&reply.usage, false);
        Ok(reply)
    }

    /// Shows a piece of an answer: in the item that is growing (`open`: its id, and whether it
    /// shows thinking), or in a new one when the model goes over to the other kind.
    fn stream(&self, open: Option<(u64, bool)>, delta: Delta) -> (u64, bool) {
        let text = String::new();
        let (thinking, piece, body) = match delta {
            Delta::Thinking(t) => (true, t, Body::Thinking { text }),
            Delta::Text(t) => (false, t, Body::Text { text }),
        };
        let id = match open {
            Some((id, same)) if same == thinking => id,
            _ => self.session.show(body),
        };
        self.session.grow(id, &piece);
        (id, thinking)
    }

    // ------------------------------------------------------------ the calls it makes

    /// Runs the calls of one reply: those that only read all at once, then the others one by
    /// one. The results are in the order of the calls, as one turn.
    async fn results(
        &self,
        tools: &Toolbox,
        calls: Vec<(String, String, Value)>,
        made_before: &mut HashSet<String>,
    ) -> Vec<Value> {
        let mut slots: Vec<Option<(bool, String)>> = calls.iter().map(|_| None).collect();
        let (mut reads, mut others) = (vec![], vec![]);
        for (i, (_, name, input)) in calls.iter().enumerate() {
            let again = !made_before.insert(format!("{name} {input}"));
            let item = self.show_call(name, input, ToolState::Running);
            let made = Made {
                name: name.clone(),
                input: input.clone(),
                item,
            };
            if let Some(why) = unusable(input, again && may_not_repeat(name)) {
                slots[i] = Some(self.refuse(&made, Outcome::error(why)));
            } else if tools.only_reads(name, input) {
                reads.push((i, made));
            } else {
                others.push((i, made));
            }
        }
        for (i, result) in self.all(tools, reads).await {
            slots[i] = Some(result);
        }
        for (i, made) in others {
            slots[i] = Some(self.one(tools, made).await);
        }
        (calls.iter().zip(slots))
            .filter_map(|((id, ..), slot)| Some(tool_result(id, slot?)))
            .collect()
    }

    /// Runs calls that only read, all at once.
    async fn all(
        &self,
        tools: &Toolbox,
        calls: Vec<(usize, Made)>,
    ) -> impl Iterator<Item = (usize, (bool, String))> {
        let (at, made): (Vec<usize>, Vec<Made>) = calls.into_iter().unzip();
        let running: Vec<BoxFuture<'_, (bool, String)>> = (made.into_iter())
            .map(|made| self.one(tools, made).boxed())
            .collect();
        at.into_iter().zip(join_all(running).await)
    }

    /// One call, once the person has agreed if it needs them to: whether it worked, and its
    /// result for the model.
    async fn one(&self, tools: &Toolbox, made: Made) -> (bool, String) {
        let needs = tools.needs(&made.name, &made.input).await;
        let proposal = match &needs {
            Needs::Nothing => return self.without_asking(tools, made).await,
            Needs::Refused(why) => return self.refuse(&made, Outcome::error(why)),
            Needs::Yes(proposal) => proposal,
        };
        if let Err(answer) = self.ask(&made, proposal).await {
            return (false, answer);
        }
        // A yes is for what was shown. Meanwhile someone may have changed the same thing. The
        // operation checks it once more, against what it then uses.
        if tools.needs(&made.name, &made.input).await != needs {
            return self.refuse(&made, Outcome::error(CHANGED));
        }
        let (tools, input) = (tools.after_yes(proposal), proposal.input.clone());
        told(self.run_changing(&tools, made, input).await)
    }

    /// A call nobody is asked about: whether it worked, and its result for the model.
    async fn without_asking(&self, tools: &Toolbox, made: Made) -> (bool, String) {
        let input = made.input.clone();
        let outcome = match tools.only_reads(&made.name, &input) {
            true => self.run_call(tools, made.item, &made.name, input).await,
            false => self.run_changing(tools, made, input).await,
        };
        (outcome.ok, outcome.text)
    }

    /// Runs a call that may change something: apart from the answer, unless it ends with it.
    /// That it runs is saved first. After a restart, a call that may have changed something is
    /// then never taken for one that still waited, or forgotten.
    async fn run_changing(&self, tools: &Toolbox, made: Made, input: Value) -> Outcome {
        self.session
            .update(made.item, |t| t.state = ToolState::Running);
        super::save(&self.state, &self.caller, &self.session).await;
        match tools.runs_apart(&made.name) {
            true => self.run_apart(tools, made, input).await,
            false => self.run_call(tools, made.item, &made.name, input).await,
        }
    }

    /// Runs a call that changes something in a task of its own. If the answer is stopped, the
    /// work still comes to its end, and what came of it is shown and saved.
    async fn run_apart(&self, tools: &Toolbox, made: Made, input: Value) -> Outcome {
        let call = Running {
            session: self.session.clone(),
            spent: self.spent.clone(),
            tools: tools.clone(),
            item: made.item,
        };
        let scope = crate::secrets::current_scope();
        let work = crate::secrets::scoped(scope, async move {
            let outcome = call.run(&made.name, input).await;
            if *call.tools.stopped.borrow() {
                super::save(&call.tools.state, &call.tools.caller, &call.session).await;
            }
            outcome
        });
        let done = tokio::spawn(work).await;
        done.unwrap_or_else(|_| Outcome::error(UNKNOWN))
    }

    /// Shows the person what a call would do and waits for their decision; `Err` is what to
    /// tell the model when it is no.
    async fn ask(&self, made: &Made, proposal: &Proposal) -> Result<(), String> {
        // Ready to take the decision before it can be made.
        let decided = self.session.wait_for(made.item);
        self.session.update(made.item, |t| {
            t.state = ToolState::Waiting;
            t.input = proposal.input.clone();
            t.approval = Some(Approval {
                access: proposal.access.into(),
                facts: proposal.stakes.facts.clone(),
                diff: proposal.diff.clone(),
            });
        });
        super::save(&self.state, &self.caller, &self.session).await;
        let note = match decided.await {
            Ok(d) if d.allow => return Ok(()),
            Ok(d) => d.note.filter(|n| !n.trim().is_empty()),
            Err(_) => None,
        };
        self.session
            .update(made.item, |t| t.state = ToolState::Denied);
        Err(match note {
            Some(note) => format!("The person said no to this call, and said: {note}"),
            None => "The person said no to this call. It did not run.".into(),
        })
    }

    async fn run_call(&self, tools: &Toolbox, item: u64, name: &str, input: Value) -> Outcome {
        let call = Running {
            session: self.session.clone(),
            spent: self.spent.clone(),
            tools: tools.clone(),
            item,
        };
        call.run(name, input).await
    }

    /// Ends a call that never ran.
    fn refuse(&self, made: &Made, outcome: Outcome) -> (bool, String) {
        self.session.update(made.item, |t| {
            t.state = state_of(outcome.ok);
            t.result = Some(shown(&outcome));
        });
        (outcome.ok, outcome.text)
    }

    fn show_call(&self, name: &str, input: &Value, state: ToolState) -> u64 {
        self.session.show(Body::Tool(ToolItem {
            name: name.into(),
            input: input.clone(),
            state,
            progress: None,
            approval: None,
            result: None,
            seconds: None,
        }))
    }
}

/// A call being run, and the item that shows how far it is.
struct Running {
    session: Arc<Session>,
    spent: Arc<Mutex<Spent>>,
    tools: Toolbox,
    item: u64,
}

impl Running {
    async fn run(&self, name: &str, input: Value) -> Outcome {
        let started = Instant::now();
        let update = |change: &dyn Fn(&mut ToolItem)| self.session.update(self.item, change);
        update(&|t| t.state = ToolState::Running);
        let told = |what: String| update(&|t| t.progress = Some(what.clone()));
        let outcome = self.tools.run(name, input, &told).await;
        add(&self.spent, &outcome.usage, true);
        update(&|t| {
            t.state = state_of(outcome.ok);
            t.progress = None;
            t.seconds = Some(started.elapsed().as_secs_f64());
            t.result = Some(shown(&outcome));
        });
        outcome
    }
}

fn add(spent: &Mutex<Spent>, usage: &Usage, helper: bool) {
    let mut spent = spent.lock().unwrap_or_else(|e| e.into_inner());
    spent.total.add(usage);
    if helper {
        spent.helpers.add(usage);
    }
}

/// What tells two versions of the instructions and tools apart.
fn frame(specs: &[Value]) -> String {
    let made_of = format!("{}\n{}", prompt::system(), json!(specs));
    let hash = Sha256::digest(made_of.as_bytes());
    hash.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// The call that reads `what`, if what it needs is open.
fn first_call(what: ReadFirst, plan: &Plan, seen: &Seen) -> Option<(&'static str, Value)> {
    Some(match what {
        ReadFirst::Run => ("runs_overview", json!({"id": seen.branch.as_ref()?})),
        ReadFirst::Notes => (READ_RUN, json!({"branch": seen.branch.as_ref()?})),
        ReadFirst::Results => (
            "experiments_results",
            json!({"id": seen.experiment.as_ref()?}),
        ),
        ReadFirst::Docs => ("docs_search", json!({"query": plan.docs_query.as_ref()?})),
    })
}

fn state_of(ok: bool) -> ToolState {
    match ok {
        true => ToolState::Done,
        false => ToolState::Failed,
    }
}

/// The largest result a page is sent whole, in bytes of JSON.
const MAX_SHOWN: usize = 40_000;

/// The result a page draws; a very large one as the start of its text.
fn shown(outcome: &Outcome) -> Value {
    match outcome.shown.to_string().len() > MAX_SHOWN {
        true => json!(crate::text::cut(&outcome.text, MAX_SHOWN / 2)),
        false => outcome.shown.clone(),
    }
}

fn tool_result(id: &str, (ok, text): (bool, String)) -> Value {
    let mut block = json!({"type": "tool_result", "tool_use_id": id, "content": text});
    if !ok {
        block["is_error"] = json!(true);
    }
    block
}

/// Why a call isn't run at all: its input came out wrong, or it was made before.
fn unusable(input: &Value, repeated: bool) -> Option<String> {
    if let Some(text) = input[BAD_INPUT].as_str() {
        let why = "the input wasn't a whole JSON object, so nothing ran. Send it again, shorter \
                   if it was cut off. It was";
        return Some(format!("{why}: {text}"));
    }
    repeated.then(|| prompt::REPEATED.to_string())
}

/// True for a call that gives the same result every time in one question. Others read things
/// that change, or do something each time.
fn may_not_repeat(name: &str) -> bool {
    ["docs_search", "docs_read", "find_operations"].contains(&name)
}

/// The text of the model's last answer.
fn last_answer(messages: &[Value]) -> String {
    let mut answers = messages.iter().rev().filter(|m| m["role"] == "assistant");
    let blocks = answers.next().and_then(|m| m["content"].as_array());
    (blocks.into_iter().flatten())
        .filter(|b| b["type"] == "text")
        .filter_map(|b| b["text"].as_str())
        .collect()
}

/// What the model reads of a call the person agreed to. Some results show the change again, which
/// reads like a proposal that still waits, so a call that worked says first that it is done.
fn told(outcome: Outcome) -> (bool, String) {
    match outcome.ok {
        true => (true, format!("{AGREED}\n{}", outcome.text)),
        false => (false, outcome.text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_input_never_runs() {
        let why = unusable(&json!({ BAD_INPUT: "{\"id\": " }), false).unwrap();
        assert!(why.contains("{\"id\": ") && why.contains("nothing ran"));
        assert_eq!(unusable(&json!({"id": "b"}), false), None);
    }

    /// Reading a run's status twice is how one waits; searching the docs twice is a loop.
    #[test]
    fn only_calls_that_cannot_change_are_kept_from_repeating() {
        assert!(may_not_repeat("docs_search"));
        for name in [
            "runs_list",
            "experiments_results",
            "runs_fork",
            "wait_for_runs",
        ] {
            assert!(!may_not_repeat(name), "{name}");
        }
    }

    #[test]
    fn a_failed_call_is_marked_for_the_model() {
        assert_eq!(tool_result("t", (false, "no".into()))["is_error"], true);
        assert!(tool_result("t", (true, "ok".into()))["is_error"].is_null());
    }
}
