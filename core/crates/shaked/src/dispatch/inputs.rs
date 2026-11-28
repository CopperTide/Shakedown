//! What the dispatch runner tells an agent when it wakes it: on its first turn the task's ticket,
//! the benchmark's instructions and how a dispatch run works (with its history, on a fork); then
//! the mail that woke it, or the state of the team when the lead is woken for an idle team.

use serde_json::{json, Value};

use super::{
    board::{Mail, MailKind, Reason, State, Status},
    Crew,
};
use crate::model::Team;

impl Crew {
    /// The input of `agent`'s turn: on its first, the brief, how the run works and (on a fork)
    /// its history; then why it was woken, and on a later turn the world's time.
    pub(super) fn input_for(&self, agent: &str, reason: Reason, mail: &[Mail]) -> String {
        let team = &self.ctx.roster.team;
        let lead = self.board.lead_id();
        let mut input = String::new();
        let first = !self.slots.contains_key(agent);
        if first {
            input.push_str(&self.first_input(agent));
        }
        let max = self.limits.max_idle_wakes;
        input.push_str(&match reason {
            Reason::Start => String::new(),
            Reason::Resume => CARRY_ON.to_string(),
            Reason::Mail => mail_text(team, mail),
            Reason::Idle(n) => idle_text(team, lead, n, max, &self.board.statuses()),
            Reason::Look => LOOK.to_string(),
        });
        if let Some(c) = self.brief.clock.filter(|_| !first) {
            input.push_str(&c.now_line(self.ctx.clock.now_ms()));
        }
        input
    }

    /// Why `agent` is woken, as data, for an agent that takes it so (an http agent's `turn`):
    /// the reason, whether it leads, its mail (a world's alerts included) and the world clock.
    /// The same as the input's words, never more.
    pub(super) fn wake_data(&self, agent: &str, reason: Reason, mail: &[Mail]) -> Value {
        let mail: Vec<Value> = mail.iter().map(mail_data).collect();
        json!({"reason": reason.word(), "lead": agent == self.board.lead_id(), "mail": mail,
               "clock": self.clock_data()})
    }

    /// The world clock now: the branch clock in ms, whether it is stepped (and its horizon), and
    /// the world's local time when the task keeps its own calendar.
    fn clock_data(&self) -> Value {
        let now = self.ctx.clock.now_ms();
        let stepped = self.ctx.rules.stepped.as_ref();
        let mut c = json!({"ms": now, "stepped": stepped.is_some()});
        if let Some(h) = stepped.and_then(|s| s.horizon_ms) {
            c["horizon_ms"] = json!(h);
        }
        if let Some(w) = self.brief.clock {
            c["world_time"] = json!(w.at(now).format("%Y-%m-%dT%H:%M:%S").to_string());
            c["utc_offset_min"] = json!(w.utc_offset_min);
        }
        c
    }

    /// What opens `agent`'s first turn: the brief (with the world clock), how the run works (and
    /// how world time moves, on a stepped clock) and, on a fork, its history.
    fn first_input(&self, agent: &str) -> String {
        let (team, lead) = (&self.ctx.roster.team, self.board.lead_id());
        let mut input = self.brief.opening(self.ctx.clock.now_ms());
        input.push_str(&match agent == lead {
            true => how_for_lead(team, lead),
            false => how_for_member(team, lead),
        });
        if let Some(clock) = &self.ctx.rules.stepped {
            input.push_str(STEPPED);
            if agent == lead && clock.horizon_ms.is_some() {
                input.push_str(LEAD_STEPPED);
            }
        }
        if let Some(h) = self.history.get(agent) {
            input.push_str(&history_text(h));
        }
        input
    }
}

/// `id`'s name in `team` with its id: "Quality assurance (`quality`)".
fn named(team: &Team, id: &str) -> String {
    match team.agents.iter().find(|a| a.id == id) {
        Some(a) if a.name != a.id => format!("{} (`{id}`)", a.name),
        _ => format!("`{id}`"),
    }
}

/// How a dispatch run works, for the lead.
fn how_for_lead(team: &Team, lead: &str) -> String {
    let others: Vec<String> = (team.agents.iter())
        .filter(|a| a.id != lead)
        .map(|a| format!("- {}", named(team, &a.id)))
        .collect();
    format!(
        "\n# How this run works\n\nYou lead this run. Your team:\n{}\n\nGive each agent its work with \
         `delegate {{to, task}}`, with the facts and ids it needs: they work in parallel, report back \
         to you, and stay available for more. You are woken when a report or a message arrives. \
         Check what they report, follow up, and when everything is done and checked call \
         `finish {{summary}}`: only you can end the run, and nothing can be done after it.\n",
        others.join("\n")
    )
}

/// How a dispatch run works, for an agent the lead gives work.
fn how_for_member(team: &Team, lead: &str) -> String {
    format!(
        "\n# How this run works\n\n{} leads this run and gives you work. Do your part, then \
         `report {{text}}` to the lead with the facts and ids it needs. You then wait: you are woken \
         when more work or a message arrives. You may `message` another agent of the team directly.\n",
        named(team, lead)
    )
}

fn heading(team: &Team, m: &Mail) -> String {
    let from = named(team, &m.from);
    match m.kind {
        MailKind::Delegation => format!("Work from {from}, step {}", m.seq),
        MailKind::Report => format!("Report from {from}, step {}", m.seq),
        MailKind::Message => format!("Message from {from}, step {}", m.seq),
        MailKind::Notice => "Notice from Shakedown".to_string(),
        MailKind::Alert => format!("Alert from {from}, step {}", m.seq),
    }
}

/// One piece of mail as data: `{seq, from, kind, text}` (`from` a part for an alert,
/// `shakedown` for Shakedown's own notice).
fn mail_data(m: &Mail) -> Value {
    json!({"seq": m.seq, "from": m.from, "kind": m.kind.word(), "text": m.text})
}

/// The mail that woke an agent, oldest first.
fn mail_text(team: &Team, mail: &[Mail]) -> String {
    let each = mail
        .iter()
        .map(|m| format!("\n# {}\n\n{}\n", heading(team, m), m.text));
    each.collect()
}

/// The longest part of what an agent said last that the lead's idle wake quotes.
const QUOTE: usize = 400;

fn quoted(text: &str) -> String {
    let t = text.trim();
    match t.char_indices().nth(QUOTE) {
        Some((i, _)) => format!("{}…", &t[..i]),
        None => t.to_string(),
    }
}

fn status_line(team: &Team, s: &Status) -> String {
    let who = named(team, &s.id);
    match &s.state {
        State::Failed(why) => format!("- {who}: stopped working ({why})"),
        _ if s.last.trim().is_empty() => format!("- {who}: waiting, has not worked yet"),
        _ => format!("- {who}: waiting; said last: {}", quoted(&s.last)),
    }
}

/// The lead's `n`th wake (of `max`) for a team that waits with nothing to do.
fn idle_text(team: &Team, lead: &str, n: u32, max: u32, statuses: &[Status]) -> String {
    let lines: Vec<String> = (statuses.iter())
        .filter(|s| s.id != lead)
        .map(|s| status_line(team, s))
        .collect();
    format!(
        "\n# The team is waiting\n\nEvery agent is waiting and you have not finished the run (wake {n} \
         of {max}; after that the run ends as failed).\n{}\n\nDelegate what remains, follow up on \
         what is missing, or call `finish {{summary}}` if the work is done and checked.\n",
        lines.join("\n")
    )
}

/// The start of an agent's first turn after a fork: what it did and got before the fork point.
fn history_text(history: &str) -> String {
    format!(
        "\n# Your work so far\n\nThis run was forked: you are starting again from a recorded point. \
         Here is what you did and were told before it, oldest first; the world is as it was then.\n\n{history}\n"
    )
}

/// How world time moves on a stepped clock, for every agent's first turn.
pub const STEPPED: &str = "\n# World time\n\nThe world's clock moves when the team acts or waits: each \
     action in the world takes world time, thinking takes none. When the whole team waits, the world \
     moves on to the next thing that happens, and the lead is woken with the alerts it raises.\n\n\
     **To let time pass, end your turn.** Nothing you are waiting for (a report, a change taking \
     effect, a flight leaving) happens while you keep working; reading the same thing again only \
     costs time and money. End your turn and you are woken when it arrives.\n";

/// What opens the next turn of an agent whose last turn ended at the model-call limit. On a
/// stepped clock it says plainly that the world waits for the team: waiting means ending the turn.
pub fn turn_cut(stepped: bool) -> String {
    let max = crate::agents::open::max_model_calls();
    let mut s = format!(
        "\n# Your last turn was ended\n\nYour last turn made {max} model calls without ending, so \
         Shakedown ended it. Keep turns short: act, then end your turn."
    );
    if stepped {
        s.push_str(
            " The world's clock does not move while you work: what you are waiting for (a report, \
             a change taking effect, a flight leaving) can only happen after you end your turn. To \
             wait, end your turn; you are woken when mail, an alert or your next look arrives.",
        );
    }
    s.push('\n');
    s
}

/// What the lead is also told on a stepped clock with a horizon: finishing early hands the rest of
/// the day to nobody.
pub const LEAD_STEPPED: &str = "\n# Finishing\n\n`finish` ends your team's watch, not the day: the world \
     runs on to the end of the run's day with nobody deciding, and is scored there. Until then, to wait for \
     the next thing to happen, end your turn instead; you are woken by alerts, mail and your next look.\n";

/// What the lead is told when its epoch passed with no alert.
pub const LOOK: &str =
    "\n# A look at the world\n\nThe team has been waiting and no alert came. Look at \
     the world and act if it needs you; otherwise end your turn and the world moves on.\n";

/// What an agent that was working at the fork point is told.
pub const CARRY_ON: &str = "\n# Carry on\n\nCarry on with your work from where it stood.\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_turn_tells_the_agent_that_waiting_means_ending_its_turn() {
        let stepped = turn_cut(true);
        let calls = format!("{} model calls", crate::agents::open::max_model_calls());
        assert!(stepped.contains(&calls) && stepped.contains("To wait, end your turn"));
        assert!(
            !turn_cut(false).contains("clock"),
            "no world-time advice without a stepped clock"
        );
        assert!(STEPPED.contains("To let time pass, end your turn"));
        assert!(LEAD_STEPPED.contains("ends your team's watch, not the day"));
        assert!(LEAD_STEPPED.contains("end your turn instead"));
    }
}
