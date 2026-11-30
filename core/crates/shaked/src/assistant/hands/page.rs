//! What passes between shaked and the page: what to do, what the page read and how it went.
//! A page is never trusted. Whatever it sends is bounded on arrival, and fields shaked doesn't
//! know are ignored.

use serde::{Deserialize, Serialize};

use crate::text::one_line;

/// The most characters of lines a look keeps.
pub const MAX_LOOK_TEXT: usize = 14_000;
/// The most characters of one line.
pub const MAX_LINE: usize = 2_000;
/// The most controls a look keeps.
pub const MAX_CONTROLS: usize = 500;
/// The most characters of `near`: the text of the closest row or list item.
pub const MAX_NEAR: usize = 120;
/// The most characters of a control's name, and of a value it holds or is given.
pub const MAX_NAME: usize = 300;
pub const MAX_VALUE: usize = 1_000;
/// The most characters of a ref and of a role.
const MAX_REF: usize = 16;
const MAX_ROLE: usize = 40;
/// The most characters of a path and of a title.
pub const MAX_PATH: usize = 2_000;
const MAX_TITLE: usize = 300;
/// The most bytes of the sentence a page sends when something didn't work.
const MAX_ERROR: usize = 300;

/// What a control can do, as the page sorts it. Anything else asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// It can only change what is shown.
    Free,
    /// It may save, start or delete something.
    #[default]
    #[serde(other)]
    Asks,
}

/// A control on the page, as it was shown to the model.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Control {
    /// Its ref, such as `e12`: the same for as long as the element exists.
    #[serde(rename = "ref")]
    pub id: String,
    pub role: String,
    pub name: String,
    pub value: Option<String>,
    /// The text of the closest row or list item, without what its fields hold.
    pub near: String,
    pub kind: Kind,
}

/// What the page reads.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub path: String,
    pub title: String,
    /// Headings, paragraphs and controls, such as `[e12] button "Deploy"`.
    pub lines: Vec<String>,
    pub controls: Vec<Control>,
    /// The page has unsaved work.
    pub dirty: bool,
    /// There was more than fits.
    pub cut: bool,
    /// The path was longer than is kept, so it doesn't say which page this is. Set on arrival.
    pub path_cut: bool,
}

/// How a request went, as the page says.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Report {
    pub look: Option<Look>,
    /// How many steps were done.
    pub done: Option<usize>,
    /// With an error: whether the step after those had begun, so it may have done something.
    /// Pages that don't say leave it open.
    pub tried: Option<bool>,
    /// A short sentence for the model.
    pub error: Option<String>,
}

/// What a page is asked to do.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Do {
    Look {},
    Open {
        path: String,
    },
    /// `path`: the page of the last look, as the page sent it. The page stops on another one.
    Act {
        path: String,
        steps: Vec<Step>,
    },
    /// `path` goes with a control, and is its page as for an act.
    Point {
        #[serde(skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        control: Option<Control>,
        note: String,
        wait: bool,
    },
}

/// One step of an act, with the whole control as it was shown: if the element has changed
/// since, the page stops there.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Step {
    #[serde(rename = "do")]
    pub action: Action,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    pub control: Control,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Click,
    Fill,
    Choose,
    Press,
}

/// What the tab that takes a request is given: what to do, and whether the person agreed to it
/// and was told that unsaved work may be lost.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Work {
    #[serde(rename = "do")]
    pub task: Do,
    pub agreed: bool,
    pub warned: bool,
}

impl Report {
    pub fn bounded(self) -> Report {
        Report {
            look: self.look.map(Look::bounded),
            done: self.done,
            tried: self.tried,
            error: self.error.map(|e| one_line(&e, MAX_ERROR)),
        }
    }
}

impl Look {
    /// The look cut to its limits. A control whose ref isn't in the kept lines is left out: the
    /// model never saw it.
    pub fn bounded(mut self) -> Look {
        self.path_cut = clip(&mut self.path, MAX_PATH);
        clip(&mut self.title, MAX_TITLE);
        let (lines, cut) = within(std::mem::take(&mut self.lines));
        self.lines = lines;
        self.cut |= cut;
        let shown = self.lines.join("\n");
        self.controls.iter_mut().for_each(Control::bound);
        let seen = |c: &Control| !c.id.is_empty() && shown.contains(&format!("[{}]", c.id));
        self.controls.retain(seen);
        self.controls.truncate(MAX_CONTROLS);
        self
    }

    /// The control with ref `id`.
    pub fn control(&self, id: &str) -> Option<&Control> {
        self.controls.iter().find(|c| c.id == id)
    }
}

impl Control {
    fn bound(&mut self) {
        clip(&mut self.id, MAX_REF);
        clip(&mut self.role, MAX_ROLE);
        clip(&mut self.name, MAX_NAME);
        clip(&mut self.near, MAX_NEAR);
        if let Some(value) = &mut self.value {
            clip(value, MAX_VALUE);
        }
    }
}

/// The lines that fit in [`MAX_LOOK_TEXT`], each at most [`MAX_LINE`]; true when some didn't.
fn within(lines: Vec<String>) -> (Vec<String>, bool) {
    let mut room = MAX_LOOK_TEXT;
    let mut kept = vec![];
    for mut line in lines {
        clip(&mut line, MAX_LINE);
        let size = line.chars().count() + 1;
        if size > room {
            return (kept, true);
        }
        room -= size;
        kept.push(line);
    }
    (kept, false)
}

/// Cuts `text` to `max` characters; true when it was longer.
fn clip(text: &mut String, max: usize) -> bool {
    let end = text.char_indices().nth(max).map(|(at, _)| at);
    if let Some(at) = end {
        text.truncate(at);
    }
    end.is_some()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn button(id: &str) -> Control {
        Control {
            id: id.into(),
            role: "button".into(),
            name: "Deploy".into(),
            ..Control::default()
        }
    }

    /// The page reads `{do, agreed, warned}`; `do` holds one of four shapes.
    #[test]
    fn a_request_has_the_shape_the_page_reads() {
        let step = Step {
            action: Action::Fill,
            value: Some("x".into()),
            control: button("e1"),
        };
        let work = Work {
            task: Do::Act {
                path: "/runs?step=3".into(),
                steps: vec![step],
            },
            agreed: true,
            warned: false,
        };
        let control = json!({"ref": "e1", "role": "button", "name": "Deploy", "value": null,
            "near": "", "kind": "asks"});
        let steps = json!([{"do": "fill", "value": "x", "control": control}]);
        assert_eq!(
            json!(work),
            json!({"do": {"act": {"path": "/runs?step=3", "steps": steps}},
                "agreed": true, "warned": false})
        );
    }

    /// A point at a control names the page it is on, so the page stops on another one.
    #[test]
    fn looking_opening_and_pointing_have_the_shapes_the_page_reads() {
        assert_eq!(json!(Do::Look {}), json!({"look": {}}));
        let point = Do::Point {
            path: None,
            control: None,
            note: "Here".into(),
            wait: false,
        };
        assert_eq!(
            json!(point),
            json!({"point": {"note": "Here", "wait": false}})
        );
        let at = Do::Point {
            path: Some("/runs".into()),
            control: Some(button("e1")),
            note: "Here".into(),
            wait: true,
        };
        assert_eq!(json!(at)["point"]["path"], "/runs");
        let open = Do::Open {
            path: "/runs".into(),
        };
        assert_eq!(json!(open), json!({"open": {"path": "/runs"}}));
    }

    /// An unknown kind, or none, asks; unknown fields are ignored.
    #[test]
    fn what_a_page_sends_is_read_with_care() {
        let sent = json!({"look": {"path": "/", "lines": ["[e1] button \"Go\""], "extra": 1,
            "controls": [{"ref": "e1", "role": "button", "name": "Go", "kind": "harmless"}]},
            "done": 1, "new": true});
        let report: Report = serde_json::from_value(sent).unwrap();
        let look = report.look.unwrap();
        assert_eq!(look.controls[0].kind, Kind::Asks);
        let free: Control = serde_json::from_value(json!({"ref": "e2", "kind": "free"})).unwrap();
        assert_eq!(free.kind, Kind::Free);
        assert_eq!(Control::default().kind, Kind::Asks);
    }

    #[test]
    fn a_look_is_bounded_whatever_the_page_sends() {
        let mut lines = vec!["[e1] button \"A\"".to_string(), "y".repeat(MAX_LINE * 3)];
        lines.extend((0..5_000).map(|i| format!("[e{i}] link \"x\"")));
        let mut controls: Vec<Control> = (0..5_000).map(|i| button(&format!("e{i}"))).collect();
        controls[1].near = "n".repeat(500);
        controls[1].name = "m".repeat(5_000);
        controls.push(button("e999999"));
        let look = Look {
            path: "/".repeat(9_000),
            lines,
            controls,
            ..Look::default()
        }
        .bounded();
        let text: usize = look.lines.iter().map(|l| l.chars().count() + 1).sum();
        assert!(text <= MAX_LOOK_TEXT && look.cut, "{text}");
        assert_eq!(look.lines[1].len(), MAX_LINE);
        assert!(look.controls.len() <= MAX_CONTROLS);
        assert!(look.control("e999999").is_none(), "its line was cut");
        let near = look.control("e1").unwrap();
        assert_eq!((near.near.len(), near.name.len()), (MAX_NEAR, MAX_NAME));
        assert_eq!((look.path.len(), look.path_cut), (MAX_PATH, true));
    }

    #[test]
    fn an_error_from_the_page_is_one_short_line() {
        let report = Report {
            error: Some(format!("no\n{}", "x".repeat(2_000))),
            ..Report::default()
        };
        let error = report.bounded().error.unwrap();
        assert!(
            error.len() < MAX_ERROR + 40 && !error.contains('\n'),
            "{error}"
        );
    }
}
