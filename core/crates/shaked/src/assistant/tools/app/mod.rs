//! Using the app: look at the page the person has open, open another, act on it, and point at a
//! control. The page that asked does the work, so the person watches it happen ([`hands`]).
//! Operations stay the way to change the project and start runs: their cards show the exact
//! change or cost.
//!
//! [`hands`]: crate::assistant::hands

#[cfg(test)]
mod params;
mod plan;
mod wait;

use std::sync::atomic::Ordering;

use serde_json::{json, Value};
use wait::Unanswered;

use super::{spec, Needs, Outcome, Proposal, Stakes, Toolbox};
use crate::assistant::hands::{rules::MAX_STEPS, Do, Report, Work};

pub const LOOK: &str = "app_look";
pub const OPEN: &str = "app_open";
pub const ACT: &str = "app_act";
pub const POINT: &str = "app_point";
/// The tools, in the order the model sees them.
pub const NAMES: [&str; 4] = [LOOK, OPEN, ACT, POINT];

const LOOK_ABOUT: &str = "Reads the page the person has open: its headings, text and controls. \
Each control has a ref, such as e12, for app_act and app_point. A later look at the same page shows \
only the lines that changed; set `full` to get all of it.";
const OPEN_ABOUT: &str = "Opens a page of this app in the person's tab, such as /runs or \
/experiments/ID, then reads it. Opening changes nothing.";
const ACT_ABOUT: &str = "Does up to 10 steps on the open page, in order: click, fill (type a value \
into a field), choose (pick an option by its text) or press (Enter, Escape or an arrow key). Use refs \
from your last look. Stops at the first step that fails, says how far it came, then reads the page. A \
step that may save, start or delete something is shown to the person first. To change the project or \
start runs, use the operations instead: their approval shows the exact change or cost.";
const POINT_ABOUT: &str = "Highlights a control with a short note, to show the person where \
something is. Without a ref it points at the page. With `wait`, it goes on when the person presses \
Next, then reads the page.";

pub(super) fn specs() -> Vec<Value> {
    let steps = json!({"steps": {"type": "array", "minItems": 1, "maxItems": MAX_STEPS,
        "items": step_schema()}});
    let point = json!({"ref": {"type": "string"}, "note": {"type": "string"},
        "wait": {"type": "boolean"}});
    vec![
        spec(LOOK, LOOK_ABOUT, json!({"full": {"type": "boolean"}}), &[]),
        spec(
            OPEN,
            OPEN_ABOUT,
            json!({"path": {"type": "string"}}),
            &["path"],
        ),
        spec(ACT, ACT_ABOUT, steps, &["steps"]),
        spec(POINT, POINT_ABOUT, point, &["note"]),
    ]
}

fn step_schema() -> Value {
    let value = "For fill, the text. For choose, the option's text. For press: Enter, Escape, \
ArrowUp, ArrowDown, ArrowLeft or ArrowRight.";
    json!({"type": "object", "additionalProperties": false, "required": ["do", "ref"],
        "properties": {
            "do": {"type": "string", "enum": ["click", "fill", "choose", "press"]},
            "ref": {"type": "string", "description": "A control's ref from your last look."},
            "value": {"type": "string", "description": value}}})
}

/// What a call needs: a step that may change something, or any while there is unsaved work,
/// asks the person once for all its steps.
pub(super) fn needs(tools: &Toolbox, name: &str, input: &Value) -> Needs {
    if tools.page_missed.load(Ordering::Relaxed) {
        return Needs::Refused(wait::NOT_TAKEN.into());
    }
    let last = tools.session.last_look();
    match plan::plan(&tools.tab, last.as_ref(), name, input) {
        Err(why) => Needs::Refused(why),
        Ok(p) if !p.asks => Needs::Nothing,
        Ok(p) => Needs::Yes(Proposal {
            access: "app",
            diff: None,
            stakes: Stakes {
                facts: p.facts,
                files: vec![],
            },
            input: input.clone(),
            sends: None,
        }),
    }
}

/// Has the page do the call, and tells the model how it went. Once the page missed a request,
/// it is asked nothing more in this answer: it is likely closed, and each wait would be long.
pub(super) async fn run(tools: &Toolbox, name: &str, input: &Value) -> Outcome {
    if tools.page_missed.load(Ordering::Relaxed) {
        return Outcome::error(wait::NOT_TAKEN);
    }
    let last = tools.session.last_look();
    let planned = match plan::plan(&tools.tab, last.as_ref(), name, input) {
        Ok(planned) => planned,
        Err(why) => return Outcome::error(why),
    };
    let agreed = tools.agreed.is_some();
    let long = matches!(planned.task, Do::Point { wait: true, .. });
    let work = Work {
        task: planned.task,
        agreed,
        warned: agreed && planned.warns,
    };
    let limits = tools.state.assistant.app_limits();
    let asked = (planned.page.as_str(), work, long);
    match wait::ask_page(&tools.session, limits, asked).await {
        Ok(report) => said(tools, name, input, report),
        Err(why) => {
            if why == Unanswered::NotTaken {
                tools.page_missed.store(true, Ordering::Relaxed);
            }
            Outcome::error(why.told())
        }
    }
}

/// What the model is told of a report: how it went, then the look, whole or what changed.
fn said(tools: &Toolbox, name: &str, input: &Value, report: Report) -> Outcome {
    // A page opened while the screen isn't shared is never read.
    let sees = name != OPEN || tools.tab.shared;
    let head = headline(name, input, &report, sees);
    // An act that broke without saying how far it came may have done any of its steps.
    let unknown = name == ACT && report.error.is_some() && report.done.is_none();
    if unknown {
        tools.session.forget_look();
    }
    let look = report.look.filter(|_| sees && !unknown);
    let shown = json!({"path": look.as_ref().map(|l| &l.path), "done": report.done});
    let full = tools.options.full_looks || input["full"] == true;
    let seen = look.map(|l| tools.session.give_look(l, full));
    let (Ok(first) | Err(first)) = &head;
    let text = match seen {
        None => first.clone(),
        Some(seen) if first.is_empty() => seen,
        Some(seen) => format!("{first}\n\n{seen}"),
    };
    match head {
        Ok(_) => Outcome {
            text,
            shown,
            after: None,
            ok: true,
            unknown,
        },
        Err(why) => Outcome {
            text: format!("Error: {text}"),
            unknown,
            ..Outcome::error(why)
        },
    }
}

/// What is sure of an act of `steps` steps (`all` in words) that broke with `error`. Without
/// `done`, nothing is. With it, that many were done. The next one may have been done too, unless
/// the page says that it hadn't begun: in `tried`, or (a page that doesn't send it) in `error`.
fn broke((steps, all): (usize, &str), report: &Report, error: &str) -> String {
    let error = error.trim_end_matches('.');
    let Some(done) = report.done else {
        return format!(
            "It is unknown how many of the {all} were done: {error}. Look at the page \
             (app_look) before you do anything else."
        );
    };
    let next = done.saturating_add(1);
    match report.tried {
        _ if done >= steps => format!("Did {all}, but then: {error}."),
        Some(false) => format!("Did {done} of {all}. Step {next} was not started: {error}."),
        Some(true) => format!(
            "Did {done} of {all} for sure. Step {next} didn't work: {error}. It may have been \
             done anyway, so look before you do it again."
        ),
        None => format!(
            "Did {done} of {all} for sure; step {next} didn't work: {error}. Unless this says \
             that nothing was done, the step may have been done, so look before you do it again."
        ),
    }
}

/// How it went, in a sentence; Err when it didn't work.
fn headline(name: &str, input: &Value, report: &Report, sees: bool) -> Result<String, String> {
    let steps = input["steps"].as_array().map_or(0, Vec::len);
    let all = match steps {
        1 => "1 step".to_string(),
        n => format!("{n} steps"),
    };
    let path = input["path"].as_str().unwrap_or_default();
    match (report.error.as_deref(), name) {
        (Some(e), ACT) => Err(broke((steps, &all), report, e)),
        (Some(e), _) => Err(e.to_string()),
        (None, ACT) => Ok(format!("Did {all}.")),
        (None, OPEN) if !sees => Ok(format!(
            "Opened {path}. The person doesn't share their screen, so you can't see the page."
        )),
        (None, OPEN) => Ok(format!("Opened {path}.")),
        (None, POINT) if input["wait"] == true => Ok("The person pressed Next.".into()),
        (None, POINT) => Ok("Pointed it out to the person.".into()),
        (None, _) if report.look.is_none() => Err("The page sent nothing back. Look again.".into()),
        (None, _) => Ok(String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the model is told of an act of `steps` steps that ended with `result`.
    fn told(steps: usize, result: Value) -> String {
        let report: Report = serde_json::from_value(result).unwrap();
        let input = json!({"steps": vec![json!({"do": "click", "ref": "e1"}); steps]});
        headline(ACT, &input, &report, true).unwrap_err()
    }

    /// A page that says how far it came, but not whether the step that broke had begun, is
    /// neither contradicted nor taken to have done nothing.
    #[test]
    fn a_page_that_says_nothing_was_done_is_not_contradicted() {
        let busy = "This tab is busy. Nothing was done.";
        let text = told(2, json!({"done": 0, "error": busy}));
        assert!(text.contains("Nothing was done"), "{text}");
        assert!(!text.contains("It may have been done anyway"), "{text}");
        assert!(text.contains("Unless") && text.contains("look"), "{text}");
    }

    /// With `tried`, the page says whether the step that broke had begun.
    #[test]
    fn whether_the_step_had_begun_is_told_as_the_page_says() {
        let text = told(
            3,
            json!({"done": 1, "tried": false, "error": "e2 is disabled."}),
        );
        assert_eq!(
            text,
            "Did 1 of 3 steps. Step 2 was not started: e2 is disabled."
        );
        let text = told(3, json!({"done": 1, "tried": true, "error": "No option."}));
        assert!(text.contains("Step 2 didn't work: No option."), "{text}");
        assert!(text.contains("may have been done"), "{text}");
    }

    /// A page that broke after its last step has no next one.
    #[test]
    fn an_act_that_broke_after_its_last_step_did_all_of_them() {
        let text = told(1, json!({"done": 1, "error": "The page was closed."}));
        assert_eq!(text, "Did 1 step, but then: The page was closed.");
    }
}
