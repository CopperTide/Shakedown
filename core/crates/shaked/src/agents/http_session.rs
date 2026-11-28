//! An http agent across the turns of a dispatch run (the runner of a stepped clock). Each turn is
//! one `run` POST, as in a chain run, with a token good for that turn only and a `turn` object
//! added: `{n, reason, lead, mail, clock}` (why it was woken, its mail with a world's alerts, the
//! world clock). The world waits while the agent works: the turn, and the agent's say in it, ends
//! when it answers. An agent that ignores `turn` still works: its `task` says the same in words.

use std::{sync::Arc, time::Duration};

use serde_json::{json, Value};

use super::{
    http::{HttpDriver, COST_SOURCE},
    session::{end_error, BoxFuture, Session, SessionStart, Turn, TurnInput},
    AgentResult, AgentRun, FailureKind,
};
use crate::{exec::BranchCtx, model::AgentSpec, model::TokenUsage};

pub struct HttpSession {
    driver: HttpDriver,
    branch: Arc<BranchCtx>,
    spec: AgentSpec,
    /// Turns taken so far.
    n: u32,
    tokens: TokenUsage,
    /// The cost the agent reported over its turns (none: it reported none).
    reported: Option<f64>,
    busy: Duration,
    error: Option<String>,
}

impl HttpSession {
    pub fn new(driver: HttpDriver, start: SessionStart) -> HttpSession {
        HttpSession {
            driver,
            branch: start.branch,
            spec: start.spec,
            n: 0,
            tokens: TokenUsage::default(),
            reported: None,
            busy: Duration::ZERO,
            error: None,
        }
    }

    async fn run_turn(&mut self, input: TurnInput) -> Turn {
        self.n += 1;
        let mut turn = match input.wake {
            Value::Object(_) => input.wake,
            _ => json!({}),
        };
        turn["n"] = json!(self.n);
        let run = AgentRun {
            branch: self.branch.clone(),
            spec: self.spec.clone(),
            input: input.text,
            resume: None,
        };
        let (r, text) = self.driver.request(&run, Some(&turn)).await;
        self.count(&r);
        match self.over_limit(&r) {
            Some(why) => self.failed(why, Some(FailureKind::Budget)),
            None if !r.ok => self.failed(r.error.unwrap_or_default(), r.failure),
            None => Turn::done(text),
        }
    }

    fn count(&mut self, r: &AgentResult) {
        let t = &mut self.tokens;
        *t = TokenUsage::summed(
            t.prompt_tokens + r.tokens.prompt_tokens,
            t.completion_tokens + r.tokens.completion_tokens,
        );
        if let Some(c) = r.cost_usd {
            self.reported = Some(self.reported.unwrap_or(0.0) + c);
        }
        self.busy += Duration::from_secs_f64(r.seconds);
    }

    /// Why the run is now over its spend limit, its reported cost settled in (it replaces the
    /// agent's live estimate, as for any agent that reports its cost).
    fn over_limit(&self, r: &AgentResult) -> Option<String> {
        if r.failure == Some(FailureKind::Budget) {
            return r.error.clone();
        }
        let total = self.reported.filter(|_| r.cost_usd.is_some())?;
        self.branch.budget.settle(&self.spec.id, total)
    }

    fn failed(&mut self, why: String, failure: Option<FailureKind>) -> Turn {
        self.error = Some(why.clone());
        Turn::failed(why, failure)
    }
}

impl Session for HttpSession {
    fn turn<'a>(&'a mut self, input: TurnInput) -> BoxFuture<'a, Turn> {
        Box::pin(self.run_turn(input))
    }

    fn end(self: Box<Self>, cut: bool) -> BoxFuture<'static, AgentResult> {
        let error = end_error(self.error, cut);
        let result = AgentResult {
            ok: error.is_none(),
            error,
            tokens: self.tokens,
            cost_usd: self.reported,
            cost_source: self.reported.map(|_| COST_SOURCE.to_string()),
            seconds: self.busy.as_secs_f64(),
            failure: None,
        };
        Box::pin(async move { result })
    }
}
