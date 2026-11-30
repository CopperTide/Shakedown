//! What a call would have the page do, checked before anyone is asked: a page of the app, refs
//! from the last look the model was given, nothing on the pages that hold keys. Each step holds
//! the whole control as it was shown, so the page can stop if it has changed since.

use serde::{de::DeserializeOwned, Deserialize};
use serde_json::Value;

use super::{ACT, LOOK, OPEN, POINT};
use crate::assistant::hands::{
    page::{MAX_PATH, MAX_VALUE},
    rules::{self, KEYS, MAX_STEPS, UNSAVED},
    Action, Control, Do, Look, Step, Tab,
};

/// The most characters of a note.
pub const MAX_NOTE: usize = 500;

const NO_PAGE: &str = "This question didn't come from a page of the app, so you can't look at or \
use it now. Say in words where to go and what to do.";
const NOT_SHARED: &str = "The person doesn't share their screen with you, so you can't look at, \
act on or point at the page. Say in words what to do, or ask them to share their screen.";
const LOOK_FIRST: &str = "What the page shows is unknown. Look at it (app_look) first.";

/// A call, ready for the page.
#[derive(Debug, PartialEq)]
pub struct Planned {
    /// The tab that does it.
    pub page: String,
    pub task: Do,
    /// The person must agree first.
    pub asks: bool,
    /// What they read if they are asked, a line each.
    pub facts: Vec<String>,
    /// They are told that unsaved work may be lost.
    pub warns: bool,
}

#[derive(Deserialize)]
struct OpenInput {
    path: String,
}

#[derive(Deserialize)]
struct ActInput {
    steps: Vec<StepInput>,
}

#[derive(Deserialize)]
struct StepInput {
    #[serde(rename = "do")]
    action: Action,
    #[serde(rename = "ref")]
    at: String,
    #[serde(default)]
    value: Option<String>,
}

#[derive(Deserialize)]
struct PointInput {
    #[serde(default, rename = "ref")]
    at: Option<String>,
    note: String,
    #[serde(default)]
    wait: bool,
}

/// What call `name` would have tab `tab` do, given the last look the model had; Err says why
/// it can't, and what to do instead.
pub fn plan(tab: &Tab, last: Option<&Look>, name: &str, input: &Value) -> Result<Planned, String> {
    let page = tab.id.clone().ok_or(NO_PAGE)?;
    if name != OPEN && !tab.shared {
        return Err(NOT_SHARED.into());
    }
    let (task, asks, facts) = match name {
        LOOK => (Do::Look {}, false, vec![]),
        OPEN => open(input)?,
        ACT => act(input, last)?,
        POINT => (point(input, last)?, false, vec![]),
        _ => return Err(format!("There is no tool {name:?}.")),
    };
    // Unsaved work can be lost by any step and by leaving the page.
    let warns = matches!(task, Do::Open { .. } | Do::Act { .. }) && last.is_some_and(|l| l.dirty);
    let mut planned = Planned {
        page,
        task,
        asks: asks || warns,
        facts,
        warns,
    };
    if warns {
        planned.facts.push(UNSAVED.into());
    }
    Ok(planned)
}

/// What a call is to do, whether a step of it asks, and what the person reads if they are asked.
type Parts = (Do, bool, Vec<String>);

/// Opening a page changes nothing: it asks only when there is unsaved work.
fn open(input: &Value) -> Result<Parts, String> {
    let i: OpenInput = parse(OPEN, input)?;
    if let Some(why) = rules::app_path(&i.path) {
        let path = i.path.escape_debug();
        return Err(format!(
            "The path {path} {why}. Give a path of this app, such as /runs."
        ));
    }
    let facts = vec![format!("Open the page {}", i.path)];
    Ok((Do::Open { path: i.path }, false, facts))
}

fn act(input: &Value, last: Option<&Look>) -> Result<Parts, String> {
    let i: ActInput = parse(ACT, input)?;
    let look = last.ok_or(LOOK_FIRST)?;
    if rules::locked(&look.path) {
        return Err(format!(
            "Nothing can be done on {}: it holds keys and your own permissions. Point at what \
             the person should do there, and let them do it.",
            look.path
        ));
    }
    if i.steps.is_empty() || i.steps.len() > MAX_STEPS {
        return Err(format!(
            "Send 1 to {MAX_STEPS} steps; for more, act again after this."
        ));
    }
    let steps: Vec<Step> = i
        .steps
        .into_iter()
        .map(|s| step(s, look))
        .collect::<Result<_, _>>()?;
    let asks = steps
        .iter()
        .any(|s| rules::asks(s.action, s.value.as_deref(), &s.control));
    let path = whole_path(look)?;
    let facts = facts(&path, &steps);
    Ok((Do::Act { path, steps }, asks, facts))
}

fn step(s: StepInput, look: &Look) -> Result<Step, String> {
    let control = control(&s.at, Some(look))?;
    let value = match (s.action, s.value) {
        (Action::Click, _) => None,
        (Action::Fill | Action::Choose, None) => {
            return Err("A fill or choose step needs a value.".into());
        }
        (Action::Press, v) if !v.as_deref().is_some_and(|k| KEYS.contains(&k)) => {
            return Err(format!(
                "press takes one of these keys: {}.",
                KEYS.join(", ")
            ));
        }
        (_, Some(v)) if v.chars().count() > MAX_VALUE => {
            return Err(format!("A value may be at most {MAX_VALUE} characters."));
        }
        (_, v) => v,
    };
    Ok(Step {
        action: s.action,
        value,
        control,
    })
}

fn point(input: &Value, last: Option<&Look>) -> Result<Do, String> {
    let i: PointInput = parse(POINT, input)?;
    let note = i.note.trim();
    if note.is_empty() || note.chars().count() > MAX_NOTE {
        return Err(format!("Write a note of 1 to {MAX_NOTE} characters."));
    }
    let control = i.at.map(|at| control(&at, last)).transpose()?;
    // A control was found, so there is a last look.
    let path = control.as_ref().and(last).map(whole_path).transpose()?;
    Ok(Do::Point {
        path,
        control,
        note: note.to_string(),
        wait: i.wait,
    })
}

/// The path of `look`, for the page to compare with its own. One that was cut would never be
/// the same, and could name another page.
fn whole_path(look: &Look) -> Result<String, String> {
    match look.path_cut {
        false => Ok(look.path.clone()),
        true => Err(format!(
            "This page's address is too long for you to act on it or point at a control (over \
             {MAX_PATH} characters). Looking again won't help. Open the page at a shorter \
             address (app_open), or tell the person what to do; you can still point at the page \
             as a whole, without a ref."
        )),
    }
}

/// The control with ref `at` in the last look.
fn control(at: &str, last: Option<&Look>) -> Result<Control, String> {
    let look = last.ok_or(LOOK_FIRST)?;
    let found = look.control(at).cloned();
    found.ok_or_else(|| {
        let at = at.escape_debug();
        format!("There is no {at} in your last look. Look again (app_look) and use a ref from it.")
    })
}

/// Each step in plain words, on which page.
fn facts(path: &str, steps: &[Step]) -> Vec<String> {
    let each = steps
        .iter()
        .enumerate()
        .map(|(n, s)| format!("{}. {}", n + 1, said(s)));
    std::iter::once(format!("On the page {path}:"))
        .chain(each)
        .collect()
}

fn said(step: &Step) -> String {
    let c = &step.control;
    let mut what = format!("the {} \"{}\"", c.role, c.name);
    if let Some(now) = c.value.as_deref().filter(|v| !v.is_empty()) {
        what.push_str(&format!(" (now \"{now}\")"));
    }
    if !c.near.is_empty() {
        what.push_str(&format!(" in \"{}\"", c.near));
    }
    let value = step.value.as_deref().unwrap_or_default();
    match step.action {
        Action::Click => format!("Click {what}"),
        Action::Fill => format!("Type \"{value}\" into {what}"),
        Action::Choose => format!("Choose \"{value}\" in {what}"),
        Action::Press => format!("Press {value} on {what}"),
    }
}

fn parse<T: DeserializeOwned>(name: &str, input: &Value) -> Result<T, String> {
    let parsed = serde_json::from_value(input.clone());
    parsed.map_err(|e| format!("The input of {name} doesn't fit its schema: {e}"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::assistant::hands::Kind;

    fn tab(shared: bool) -> Tab {
        Tab {
            id: Some("tab".into()),
            shared,
        }
    }

    fn control(id: &str, role: &str, kind: Kind) -> Control {
        Control {
            id: id.into(),
            role: role.into(),
            name: format!("{role} {id}"),
            near: "Order desk".into(),
            kind,
            ..Control::default()
        }
    }

    fn page(path: &str, dirty: bool) -> Look {
        let controls = vec![
            control("e1", "link", Kind::Free),
            control("e2", "button", Kind::Asks),
            control("e3", "textbox", Kind::Asks),
        ];
        Look {
            path: path.into(),
            lines: controls
                .iter()
                .map(|c| format!("[{}] {}", c.id, c.role))
                .collect(),
            controls,
            dirty,
            ..Look::default()
        }
    }

    fn act(steps: Value) -> Value {
        json!({ "steps": steps })
    }

    fn planned(look: &Look, steps: Value) -> Result<Planned, String> {
        plan(&tab(true), Some(look), ACT, &act(steps))
    }

    #[test]
    fn without_a_page_or_a_shared_screen_only_opening_goes() {
        let none = Tab::default();
        let err = plan(&none, None, LOOK, &json!({})).unwrap_err();
        assert!(err.contains("didn't come from a page"), "{err}");
        let look = page("/runs", false);
        let click = act(json!([{"do": "click", "ref": "e1"}]));
        let point = json!({"note": "Here"});
        for (name, input) in [(LOOK, json!({})), (ACT, click), (POINT, point)] {
            let err = plan(&tab(false), Some(&look), name, &input).unwrap_err();
            assert!(err.contains("doesn't share their screen"), "{name}: {err}");
        }
        let open = plan(&tab(false), None, OPEN, &json!({"path": "/runs"})).unwrap();
        assert_eq!(
            open.task,
            Do::Open {
                path: "/runs".into()
            }
        );
        assert!(!open.asks);
    }

    #[test]
    fn a_free_step_runs_without_asking_and_holds_the_whole_control() {
        let look = page("/runs", false);
        let p = planned(
            &look,
            json!([{"do": "click", "ref": "e1", "value": "ignored"}]),
        )
        .unwrap();
        assert!(!p.asks && !p.warns);
        let step = Step {
            action: Action::Click,
            value: None,
            control: look.controls[0].clone(),
        };
        let path = "/runs".to_string();
        assert_eq!(
            p.task,
            Do::Act {
                path,
                steps: vec![step]
            }
        );
    }

    /// An act, and a point at a control, name the page of the last look as the page sent it,
    /// so the page stops if the person went elsewhere meanwhile.
    #[test]
    fn what_acts_on_a_control_names_its_page() {
        let look = page("/worlds/a?tab=data", false);
        let p = planned(&look, json!([{"do": "click", "ref": "e1"}])).unwrap();
        assert!(matches!(p.task, Do::Act { path, .. } if path == "/worlds/a?tab=data"));
        let at = |input: Value| plan(&tab(true), Some(&look), POINT, &input).unwrap().task;
        let pointed = at(json!({"ref": "e1", "note": "Here"}));
        assert!(matches!(pointed, Do::Point { path: Some(p), .. } if p == "/worlds/a?tab=data"));
        let page_only = at(json!({"note": "Here"}));
        assert!(matches!(page_only, Do::Point { path: None, .. }));
    }

    /// The page compares its whole path, so nothing is planned on one that was cut. Pointing at
    /// the page as a whole still works.
    #[test]
    fn nothing_is_planned_on_a_path_that_was_cut() {
        let long = |n: usize| page(&format!("/{}", "x".repeat(n)), false).bounded();
        let cut = long(crate::assistant::hands::page::MAX_PATH);
        let err = planned(&cut, json!([{"do": "click", "ref": "e1"}])).unwrap_err();
        assert!(err.contains("address is too long"), "{err}");
        let at = |input: Value| plan(&tab(true), Some(&cut), POINT, &input);
        let err = at(json!({"ref": "e1", "note": "Here"})).unwrap_err();
        assert!(err.contains("address is too long"), "{err}");
        assert!(at(json!({"note": "Here"})).is_ok());
        let whole = long(crate::assistant::hands::page::MAX_PATH - 1);
        assert!(planned(&whole, json!([{"do": "click", "ref": "e1"}])).is_ok());
    }

    /// One step that asks makes the person decide on all of them, each in plain words.
    #[test]
    fn a_step_that_may_change_something_asks_for_all() {
        let look = page("/runs", false);
        let steps = json!([{"do": "click", "ref": "e1"},
            {"do": "fill", "ref": "e3", "value": "Desk 2"}, {"do": "click", "ref": "e2"}]);
        let p = planned(&look, steps).unwrap();
        assert!(p.asks && !p.warns);
        assert_eq!(
            p.facts,
            [
                "On the page /runs:",
                "1. Click the link \"link e1\" in \"Order desk\"",
                "2. Type \"Desk 2\" into the textbox \"textbox e3\" in \"Order desk\"",
                "3. Click the button \"button e2\" in \"Order desk\"",
            ]
        );
    }

    /// While there is unsaved work every step and every page change asks, and says so.
    #[test]
    fn unsaved_work_makes_everything_ask_with_a_warning() {
        let look = page("/runs", true);
        let p = planned(&look, json!([{"do": "click", "ref": "e1"}])).unwrap();
        assert!(p.asks && p.warns);
        assert_eq!(p.facts.last().unwrap(), UNSAVED);
        let open = plan(&tab(true), Some(&look), OPEN, &json!({"path": "/x"})).unwrap();
        assert!(open.asks && open.warns);
        assert_eq!(open.facts, ["Open the page /x", UNSAVED]);
        let seen = plan(&tab(true), Some(&look), LOOK, &json!({})).unwrap();
        assert!(!seen.asks && !seen.warns, "looking loses nothing");
    }

    #[test]
    fn a_ref_must_be_in_the_last_look() {
        let look = page("/runs", false);
        let err = planned(&look, json!([{"do": "click", "ref": "e9"}])).unwrap_err();
        assert!(err.contains("no e9 in your last look"), "{err}");
        let err = plan(
            &tab(true),
            None,
            ACT,
            &act(json!([{"do": "click", "ref": "e1"}])),
        );
        assert!(err.unwrap_err().contains("Look at it"));
        let point = json!({"ref": "e9", "note": "Here"});
        assert!(plan(&tab(true), Some(&look), POINT, &point).is_err());
    }

    /// Not even a free link, and not even after a yes.
    #[test]
    fn nothing_is_done_on_the_pages_that_hold_keys() {
        for path in [
            "/settings",
            "/settings/assistant",
            "/get-started",
            "/connect",
        ] {
            let look = page(path, false);
            let err = planned(&look, json!([{"do": "click", "ref": "e1"}])).unwrap_err();
            assert!(err.contains("Nothing can be done on"), "{path}: {err}");
            let point = json!({"ref": "e1", "note": "Add your key here"});
            assert!(
                plan(&tab(true), Some(&look), POINT, &point).is_ok(),
                "{path}"
            );
        }
    }

    #[test]
    fn steps_are_bounded_and_checked() {
        let look = page("/runs", false);
        let click = json!({"do": "click", "ref": "e1"});
        let eleven = Value::Array(vec![click.clone(); MAX_STEPS + 1]);
        assert!(planned(&look, eleven)
            .unwrap_err()
            .contains("1 to 10 steps"));
        assert!(planned(&look, Value::Array(vec![click; MAX_STEPS])).is_ok());
        assert!(planned(&look, json!([])).is_err());
        let long = "x".repeat(MAX_VALUE + 1);
        for (bad, says) in [
            (json!({"do": "fill", "ref": "e3"}), "needs a value"),
            (json!({"do": "fill", "ref": "e3", "value": long}), "at most"),
            (
                json!({"do": "press", "ref": "e1", "value": "Tab"}),
                "Enter, Escape",
            ),
            (json!({"do": "press", "ref": "e1"}), "Enter, Escape"),
            (
                json!({"do": "hover", "ref": "e1"}),
                "doesn't fit its schema",
            ),
        ] {
            let err = planned(&look, json!([bad])).unwrap_err();
            assert!(err.contains(says), "{bad}: {err}");
        }
    }

    #[test]
    fn only_paths_of_the_app_open() {
        for bad in [
            "https://evil.example",
            "https://evil.example/runs?scenario=27",
            "//evil.example",
            "//evil.example/runs?step=1",
            "/api/assistant/sessions",
            "/api/runs?scenario=27",
            "/runs/../api/runs?step=1",
            "/runs?q=https://evil.example",
        ] {
            let err = plan(&tab(true), None, OPEN, &json!({ "path": bad })).unwrap_err();
            assert!(err.contains("Give a path of this app"), "{bad}: {err}");
        }
    }

    /// An address with a page's filters opens as it is, so the page restores the whole view.
    #[test]
    fn a_page_opens_with_the_filters_in_its_address() {
        for path in [
            "/runs?scenario=27&setup=Solo&model=gpt-5&from=2026-11-01&to=2026-11-08",
            "/runs/R/B?step=17&fork=1&action=Message&agent=ops&outcome=error,refused&q=refund%20id",
            "/compare?branches=b1,b2,b3",
            "/experiments/compare?ids=e1,e2",
        ] {
            let open = plan(&tab(true), None, OPEN, &json!({ "path": path })).unwrap();
            let path = path.to_string();
            assert_eq!(open.task, Do::Open { path: path.clone() });
            assert_eq!(open.facts, [format!("Open the page {path}")]);
        }
    }

    #[test]
    fn a_note_is_short_and_a_point_needs_no_control() {
        let look = page("/runs", false);
        let at = |input: Value| plan(&tab(true), Some(&look), POINT, &input);
        let p = at(json!({"note": " Press this ", "wait": true})).unwrap();
        let shown = Do::Point {
            path: None,
            control: None,
            note: "Press this".into(),
            wait: true,
        };
        assert_eq!((p.task, p.asks), (shown, false));
        assert!(at(json!({"note": " "})).is_err());
        assert!(at(json!({ "note": "x".repeat(MAX_NOTE + 1) })).is_err());
    }
}
