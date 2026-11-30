//! Working on one question: look at the screen, decide how to work, then call the model and the
//! tools it asks for until it has an answer, or reaches a limit.

use std::{
    collections::HashSet,
    panic::AssertUnwindSafe,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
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
    brief, compact, decide,
    hands::Tab,
    kit::Kit,
    llm::{self, Call, Delta, Failure, Model, Reply, Stop},
    models::{Models, NO_MODEL},
    options::{Options, Routing, Tier},
    prompt,
    router::{route, Asked, Plan, ReadFirst},
    screen::{Screen, Seen},
    session::Session,
    spending::{bytes_of, estimate, Estimate, Measured, Spending},
    tools::{
        tool_result, unusable, Needs, Outcome, Proposal, Told, Toolbox, MAX_RESULT, MAX_SHOWN,
        READ_RUN,
    },
    transcript::{
        Approval, Body, CallOutcome, Decisions, End, Subagent, Switched, ToolItem, ToolState,
    },
};
use crate::{app::AppState, auth::Caller, text::cut_chars};

/// The most model calls one question takes.
const MAX_STEPS: usize = 40;
const MAX_TOKENS: u64 = 16_000;
/// The most bytes a whole answer adds to what is sent: [`MAX_TOKENS`] at six bytes a token,
/// for JSON's escapes and a thinking block's signature.
const REPLY_BYTES: usize = MAX_TOKENS as usize * 6;
/// How many calls that end in an error make the fast tier hand the answer to the main one.
const ESCALATE_ERRORS: usize = 3;
/// After how many model calls the fast tier hands the answer to the main one.
const ESCALATE_STEPS: usize = 8;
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
/// Why a call that no longer fits isn't made.
const AT_LIMIT: &str = "This question has reached its spending limit. Ask again to go on.";
/// What takes the place of results the last call can't pay to read.
const LEFT_OUT: &str = "This result was left out: the question is at its spending limit, and \
this is its last call. Answer with what you have, and say what is still open.";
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
        spending: Spending::default(),
        measured: Mutex::default(),
        stopped: stopped.clone(),
        shown: AtomicBool::new(false),
        put: AtomicBool::new(false),
        failed: AtomicUsize::new(0),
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

struct Turn {
    state: Arc<AppState>,
    caller: Arc<Caller>,
    session: Arc<Session>,
    options: Options,
    spending: Spending,
    /// Its prompt as the provider last counted it.
    measured: Mutex<Measured>,
    stopped: watch::Receiver<bool>,
    /// True once the question is shown.
    shown: AtomicBool,
    /// True once the question is in what the model is sent.
    put: AtomicBool,
    /// How many of its calls ended in an error. A person's no is none.
    failed: AtomicUsize,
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
        let (usage, helpers) = self.spending.totals();
        self.session.show(Body::End {
            end,
            usage: usage.clone(),
            helpers,
            decisions: self.decisions(),
            seconds: started.elapsed().as_secs_f64(),
        });
        self.session.finish(&usage);
        super::save(&self.state, &self.caller, &self.session).await;
    }

    /// What decision models used, when one was asked.
    fn decisions(&self) -> Option<Decisions> {
        let usage = self.spending.decisions();
        (usage.calls > 0).then(|| Decisions {
            model: decide::label(),
            usage,
        })
    }

    fn fail(&self, text: impl Into<String>, retry: bool) -> End {
        self.session.show(Body::Notice {
            text: text.into(),
            error: true,
            retry,
            switched: None,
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
        self.ready(&models, &tools).await;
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

    /// Makes what the model is sent fit the next calls: without thinking made under other
    /// instructions, and summarized once it got long.
    async fn ready(&self, models: &Models, tools: &Toolbox) {
        let frame = frame(&self.options, &tools.specs());
        self.session.use_frame(&frame);
        compact::if_long(&self.state, &self.session, models, &self.spending).await;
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
            models: Arc::new(Mutex::new(models.clone())),
            decider: models.decider.clone(),
            spending: self.spending.clone(),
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
        let started = Instant::now();
        let routed = self.routed(models, &asked);
        let (mut plan, picked) = tokio::join!(routed, self.picked(models, &asked));
        if self.options.decide_skill {
            plan.seconds = started.elapsed().as_secs_f64();
            plan.skill_by = named.is_none().then(|| plan.router.clone()).flatten();
        }
        if let Some(decide::skill::Pick(skill)) = picked {
            plan.skill = skill;
            plan.skill_by = Some(decide::label());
        }
        plan.tier = self.options.tier.unwrap_or(plan.tier);
        plan.skill = named.or(plan.skill);
        self.show_plan(models, &plan);
        plan
    }

    async fn routed(&self, models: &Models, asked: &Asked<'_>) -> Plan {
        match self.options.routing {
            Routing::Off => Plan::unrouted(Tier::Main),
            Routing::Question | Routing::Step => {
                route(&self.state.http, &models.routers, asked, &self.spending).await
            }
        }
    }

    /// The skill a decision model picked beside the router, if it has a say: with routing off,
    /// nothing is picked.
    async fn picked(&self, models: &Models, asked: &Asked<'_>) -> Option<decide::skill::Pick> {
        let on = self.options.decide_skill && self.options.routing != Routing::Off;
        let decider = models.decider.as_ref().filter(|_| on)?;
        decide::skill::choose(decider, &self.state.http, asked, &self.spending).await
    }

    fn show_plan(&self, models: &Models, plan: &Plan) {
        self.session.show(Body::Plan {
            tier: plan.tier.as_str().into(),
            model: models.at(plan.tier).label(),
            read_first: plan.read_first.iter().map(|r| r.as_str().into()).collect(),
            skill: plan.skill.clone(),
            skill_by: plan.skill_by.clone(),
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
        let text = format!("{name}({input}):\n{}", outcome.read(usize::MAX));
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
            tier = self.tier_for(&models, tier, step, (seen, question)).await;
            let Some(last) = self.next_call(&models, tier, &specs, step == MAX_STEPS) else {
                self.say_limit();
                return End::Limit;
            };
            let call = (tier, specs.as_slice(), last);
            let reply = match self.call_or_switch(&mut models, tools, call).await {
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
            self.say_limit();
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

    /// The tier of model call `step`: the router's choice before every call with
    /// `Routing::Step`, else the tier so far, unless the fast tier struggles.
    async fn tier_for(
        &self,
        models: &Models,
        tier: Tier,
        step: usize,
        (seen, question): (&Seen, &str),
    ) -> Tier {
        if step > 1 && self.routed_each_step() {
            return self.next_tier(models, tier, seen, question).await;
        }
        let Some(why) = self.struggles(tier, step) else {
            return tier;
        };
        let main = models.at(Tier::Main).label();
        self.session.show(Body::Notice {
            text: format!(
                "The Fast model is having trouble with this ({why}), so the answer goes on \
                 with the Standard model, {main}."
            ),
            error: false,
            retry: false,
            switched: Some(Switched::to(Tier::Main, main)),
        });
        Tier::Main
    }

    /// Why the answer should go on at the main tier before call `step`, if it should. The router
    /// can't know how hard a question turns out to be, so the fast tier it picked hands over
    /// once (after that the tier is no longer fast). A tier the options fix never changes.
    fn struggles(&self, tier: Tier, step: usize) -> Option<String> {
        if !self.may_hand_over(tier) {
            return None;
        }
        let failed = self.failed.load(Ordering::Relaxed);
        match () {
            _ if failed >= ESCALATE_ERRORS => Some(format!("{failed} of its calls failed")),
            _ if step > ESCALATE_STEPS => Some(format!("it took more than {ESCALATE_STEPS} steps")),
            _ => None,
        }
    }

    /// True when `tier` is the fast one the router picked, which may hand over to the main tier.
    fn may_hand_over(&self, tier: Tier) -> bool {
        let options = &self.options;
        let picked = options.routing == Routing::Question && options.tier.is_none();
        options.escalate && picked && tier == Tier::Fast
    }

    /// True when the router picks the tier before every call.
    fn routed_each_step(&self) -> bool {
        self.options.routing == Routing::Step && self.options.tier.is_none()
    }

    /// The tier for the next call, from what the last results show; `tier` when no router
    /// answered, or the question can't pay for one.
    async fn next_tier(&self, models: &Models, tier: Tier, seen: &Seen, question: &str) -> Tier {
        let messages = self.session.messages();
        let context = messages.last().map(|m| m["content"].to_string());
        let context = format!("last results: {}", context.unwrap_or_default());
        let asked = Asked {
            seen,
            question,
            context: &context,
            skills: &[],
        };
        let plan = route(&self.state.http, &models.routers, &asked, &self.spending).await;
        match plan.router {
            Some(_) => plan.tier,
            None => tier,
        }
    }

    /// Calls the model; when its provider fails, goes on with the backup, if there is one.
    async fn call_or_switch(
        &self,
        models: &mut Models,
        tools: &Toolbox,
        (tier, specs, last): (Tier, &[Value], bool),
    ) -> Result<Reply, Failure> {
        let failure = match self.call(models, tier, specs, last).await {
            Ok(reply) => return Ok(reply),
            Err(f) => f,
        };
        let Some(backup) = models.backup.take() else {
            return Err(failure);
        };
        let to = backup.at(tier).label();
        self.session.show(Body::Notice {
            text: format!("{} Going on with {to} instead.", failure.message),
            error: false,
            retry: false,
            switched: Some(Switched::to(tier, to)),
        });
        *models = *backup;
        tools.use_models(models);
        self.call(models, tier, specs, last).await
    }

    /// Whether the next call must be the last, or `None` when not even a last one fits: what it
    /// may cost and, unless it is the last anyway, what a last call after it may cost. A last
    /// call that can't pay to read the results of the step before is made without them, on what
    /// was kept back for it. The model is told when it is the last.
    fn next_call(&self, models: &Models, tier: Tier, specs: &[Value], last: bool) -> Option<bool> {
        let (now, then) = self.estimates(models, tier, specs);
        let fits_without = || {
            self.session.leave_out_results(LEFT_OUT)
                && self
                    .spending
                    .fits(self.estimates(models, tier, specs).0.most)
        };
        let last = match () {
            _ if !last && self.spending.fits(now.most + then) => false,
            _ if self.spending.fits(now.most) => true,
            _ if fits_without() => true,
            _ => return None,
        };
        if last {
            let text = json!({"type": "text", "text": prompt::LAST_STEP});
            self.session.push("user", vec![text]);
        }
        Some(last)
    }

    /// What the next call, to the model of `tier`, may cost; and what a last call after it may
    /// cost, after a whole answer and a whole result more, at the dearest model the answer may
    /// use by then.
    fn estimates(&self, models: &Models, tier: Tier, specs: &[Value]) -> (Estimate, f64) {
        let messages = self.session.messages();
        let bytes = bytes_of(prompt::system(&self.options), specs, &messages);
        let measured = self
            .measured
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let cost =
            |model: &Model, bytes| estimate(model, measured.prompt(model, bytes), MAX_TOKENS);
        let later = bytes + REPLY_BYTES + MAX_RESULT;
        let then = (self.reachable(models, tier).into_iter())
            .map(|model| cost(model, later).most)
            .fold(0.0, f64::max);
        (cost(models.at(tier), bytes), then)
    }

    /// The models the answer may use from `tier` on: any tier when the router picks one before
    /// each call, the main one too when the fast one may hand over, and the same on the backup
    /// provider.
    fn reachable<'m>(&self, models: &'m Models, tier: Tier) -> Vec<&'m Model> {
        let tiers = match () {
            _ if self.routed_each_step() => vec![Tier::Fast, Tier::Main, Tier::Deep],
            _ if self.may_hand_over(tier) => vec![tier, Tier::Main],
            _ => vec![tier],
        };
        let all = std::iter::once(models).chain(models.backup.as_deref());
        all.flat_map(|m| tiers.iter().map(move |t| m.at(*t)))
            .collect()
    }

    fn say_limit(&self) {
        self.session.show(Body::Notice {
            text: "Stopped at the limit for one question. Ask again to go on.".into(),
            error: false,
            retry: false,
            switched: None,
        });
    }

    /// One model call, its words shown as they come. It first holds what it may cost, and
    /// keeps back what a last call after it may cost, unless it is the `last`.
    async fn call(
        &self,
        models: &Models,
        tier: Tier,
        specs: &[Value],
        last: bool,
    ) -> Result<Reply, Failure> {
        let model = models.at(tier);
        self.session.use_model(&model.label(), model.is_claude());
        let (now, then) = self.estimates(models, tier, specs);
        let hold = (self.spending.hold_own(now, (!last).then_some(then)))
            .ok_or_else(|| Failure::fatal(AT_LIMIT))?;
        let messages = self.session.messages();
        let call = Call {
            model,
            tools: specs,
            system: prompt::system(&self.options),
            messages: &messages,
            max_tokens: MAX_TOKENS,
            cache: self.options.cache,
            schema: None,
        };
        let mut open = None;
        let mut show = |delta: Delta| open = Some(self.stream(open, delta));
        let reply = llm::call(&self.state.stream_http, &call, &mut show).await;
        hold.ended(reply.as_ref().map(|r| &r.usage));
        let reply = reply?;
        let bytes = bytes_of(call.system, specs, &messages);
        let mut measured = self.measured.lock().unwrap_or_else(|e| e.into_inner());
        measured.counted(model, &reply.usage, bytes);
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
        let (mut reads, mut others, mut items) = (vec![], vec![], vec![]);
        for (i, (_, name, input)) in calls.iter().enumerate() {
            let again = !made_before.insert(format!("{name} {input}"));
            let made = self.made(name, input);
            items.push(made.item);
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
        self.count_failed(&items);
        (calls.iter().zip(slots))
            .filter_map(|((id, ..), slot)| Some(tool_result(id, slot?)))
            .collect()
    }

    /// A call the model made, shown as running.
    fn made(&self, name: &str, input: &Value) -> Made {
        Made {
            name: name.into(),
            input: input.clone(),
            item: self.show_call(name, input, ToolState::Running),
        }
    }

    /// Counts the calls of `items` that ended in an error. One the person said no to didn't.
    fn count_failed(&self, items: &[u64]) {
        let failed = |item: &&u64| self.session.tool_state(**item) == Some(ToolState::Failed);
        let failed = items.iter().filter(failed).count();
        self.failed.fetch_add(failed, Ordering::Relaxed);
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
        (outcome.ok, outcome.read(usize::MAX))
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
        done.unwrap_or_else(|_| Outcome::unknown(UNKNOWN))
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
            subagents: None,
            approval: None,
            result: None,
            seconds: None,
            outcome: None,
        }))
    }
}

/// A call being run, and the item that shows how far it is.
struct Running {
    session: Arc<Session>,
    tools: Toolbox,
    item: u64,
}

impl Running {
    async fn run(&self, name: &str, input: Value) -> Outcome {
        let started = Instant::now();
        let update = |change: &dyn Fn(&mut ToolItem)| self.session.update(self.item, change);
        update(&|t| t.state = ToolState::Running);
        let doing = |what: String| update(&|t| t.progress = Some(what.clone()));
        let subagents = |rows: Vec<Subagent>| update(&|t| t.subagents = Some(rows.clone()));
        let told = Told {
            doing: &doing,
            subagents: &subagents,
        };
        let outcome = self.tools.run(name, input, &told).await;
        update(&|t| {
            t.state = state_of(outcome.ok);
            t.progress = None;
            t.seconds = Some(started.elapsed().as_secs_f64());
            t.result = Some(shown(&outcome));
            t.outcome = CallOutcome::of(outcome.unknown);
        });
        outcome
    }
}

/// What tells two versions of the instructions and tools apart.
fn frame(options: &Options, specs: &[Value]) -> String {
    let made_of = format!("{}\n{}", prompt::system(options), json!(specs));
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

/// The result a page draws; a very large one as the start of its text.
fn shown(outcome: &Outcome) -> Value {
    match outcome.shown.to_string().len() > MAX_SHOWN {
        true => json!(crate::text::cut(&outcome.text, MAX_SHOWN / 2)),
        false => outcome.shown.clone(),
    }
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

    /// Every limit of escalation is a named constant.
    #[test]
    fn escalation_has_named_limits() {
        assert_eq!((ESCALATE_ERRORS, ESCALATE_STEPS), (3, 8));
    }
}
