//! What the person is looking at, so a question can leave it out: "why did this fail?" is about
//! the run that is open, "what does this mean?" about the text they selected.
//!
//! The page says where it is and what it shows. shaked looks up what that stands for: the run's
//! task, how it ended, the selected step. All of it is data for the model, never instructions.

use serde::Deserialize;

use crate::{
    experiment,
    ops::OpCtx,
    text::{cut_chars, one_line},
    trace::{
        step::{render, Detail},
        Trace,
    },
};

/// Bounds on what a page may send, in characters, and how many lines of each list are kept.
const MAX_LINE: usize = 300;
const MAX_SELECTION: usize = 1_500;
const MAX_LINES: usize = 12;

/// What the page reports.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Screen {
    /// The path and query, such as `/runs/<run>/<branch>?step=17`.
    pub path: String,
    /// The page's heading.
    pub title: String,
    /// What is open or picked on it, as `name: value` lines (a tab, a section, a filter).
    pub details: Vec<String>,
    /// The text the person selected.
    pub selection: String,
    /// Errors and warnings it shows, and requests that just failed.
    pub problems: Vec<String>,
    /// What the person just did, oldest first.
    pub recent: Vec<String>,
}

/// What the page stands for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seen {
    /// For the model.
    pub text: String,
    /// For the person: what the assistant takes the question to be about.
    pub label: String,
    /// The branch that is open.
    pub branch: Option<String>,
    /// The experiment whose results are open.
    pub experiment: Option<String>,
}

/// A page of the app, from its path.
#[derive(Debug, PartialEq)]
enum Page<'a> {
    Run {
        branch: &'a str,
        step: Option<i64>,
    },
    Compare(Vec<&'a str>),
    Results(&'a str),
    /// A project item: its kind as operations name it, and its id.
    Item(&'static str, &'a str),
    Other,
}

fn page(path: &str) -> Page<'_> {
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let given = |key: &str| {
        let pairs = query.split('&').filter_map(|p| p.split_once('='));
        pairs.filter(|(k, _)| *k == key).map(|(_, v)| v).next()
    };
    let step = given("step").and_then(|s| s.parse().ok());
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    match parts[..] {
        ["runs" | "world" | "control", _, branch] => Page::Run { branch, step },
        ["run"] => match given("branch") {
            Some(branch) => Page::Run { branch, step },
            None => Page::Other,
        },
        ["compare", a, b] => Page::Compare(vec![a, b]),
        ["compare"] => match given("branches") {
            Some(ids) => Page::Compare(ids.split([',']).flat_map(|s| s.split("%2C")).collect()),
            None => Page::Other,
        },
        ["experiments", "file", id] => Page::Item("experiments", id),
        ["experiments", "new" | "compare", ..] | [_, "new", ..] => Page::Other,
        ["experiments", id] => Page::Results(id),
        ["worlds", id] => Page::Item("worlds", id),
        ["scenarios", id] => Page::Item("scenarios", id),
        ["setups", id] => Page::Item("setups", id),
        _ => Page::Other,
    }
}

impl Screen {
    /// What the page stands for, looked up for the caller. What can't be found is left out: a
    /// question never fails because of where it was asked.
    pub async fn look(&self, ctx: &OpCtx<'_>) -> Seen {
        let mut seen = match page(&self.path) {
            Page::Run { branch, step } => run(ctx, branch, step).await,
            Page::Compare(ids) => compared(ctx, &ids).await,
            Page::Results(id) => results(ctx, id).await,
            Page::Item(kind, id) => item(kind, id),
            Page::Other => None,
        }
        .unwrap_or_default();
        if seen.label.is_empty() {
            seen.label = one_line(&self.title, MAX_LINE);
        }
        seen.text = self.describe(&seen.text);
        seen
    }

    /// Everything known about the screen, as lines.
    fn describe(&self, facts: &str) -> String {
        let mut lines = vec![format!("page: {}", one_line(&self.path, MAX_LINE))];
        if !self.title.is_empty() {
            lines.push(format!("heading: {}", one_line(&self.title, MAX_LINE)));
        }
        if !facts.is_empty() {
            lines.push(facts.to_string());
        }
        let mut list = |name: &str, all: &[String]| {
            let last = &all[all.len().saturating_sub(MAX_LINES)..];
            let said = last.iter().map(|l| one_line(l, MAX_LINE));
            lines.extend(
                said.filter(|l| !l.is_empty())
                    .map(|l| format!("{name}: {l}")),
            );
        };
        list("showing", &self.details);
        list("problem shown", &self.problems);
        list("just did", &self.recent);
        let selection = self.selection.trim();
        if !selection.is_empty() {
            let text = cut_chars(selection, MAX_SELECTION);
            lines.push(format!("selected text:\n{text}"));
        }
        lines.join("\n")
    }
}

async fn run(ctx: &OpCtx<'_>, branch: &str, step: Option<i64>) -> Option<Seen> {
    let trace = Trace::load(ctx, branch).await.ok()?;
    let mut text = format!("open run: {}", line(&trace));
    let picked = step.and_then(|n| trace.step(n));
    if let Some(e) = picked {
        text.push_str(&format!("\nselected step: {}", render(e, Detail::Brief)));
    }
    let task = trace.task().unwrap_or_default();
    let at = picked.map(|e| format!(", step {}", e.seq));
    let label = format!("Run of task {task}{}", at.unwrap_or_default());
    Some(Seen {
        text,
        label,
        branch: Some(branch.to_string()),
        experiment: None,
    })
}

/// A branch in one line.
fn line(t: &Trace) -> String {
    let check = t.check().map(|e| &e.payload);
    let failed = check.filter(|c| c["passed"] == false).map(|c| {
        let named = c["checks"].as_array().into_iter().flatten();
        let names = named.filter(|n| n["passed"] == false);
        let names: Vec<&str> = names.filter_map(|n| n["name"].as_str()).collect();
        match (names.is_empty(), &c["differing_rows"]) {
            (false, _) => format!(", failed checks: {}", names.join(", ")),
            (true, rows) if rows.is_array() => format!(", rows that ended up wrong: {rows}"),
            _ => String::new(),
        }
    });
    let error = (t.branch.error.as_deref()).map(|e| format!(", error: {}", one_line(e, 200)));
    format!(
        "branch {}, task {}, team {}, status {}, {} steps{}{}",
        t.branch.id,
        t.task().unwrap_or_default(),
        t.branch.team.name,
        t.branch.status.as_str(),
        t.last(),
        failed.unwrap_or_default(),
        error.unwrap_or_default()
    )
}

/// The most compared runs to look up.
const MAX_COMPARED: usize = 4;

async fn compared(ctx: &OpCtx<'_>, ids: &[&str]) -> Option<Seen> {
    let mut lines = vec![];
    for id in ids.iter().take(MAX_COMPARED) {
        if let Ok(trace) = Trace::load(ctx, id).await {
            lines.push(format!("compared run: {}", line(&trace)));
        }
    }
    let first = ids.first()?;
    Some(Seen {
        text: lines.join("\n"),
        label: format!("Comparison of {} runs", ids.len()),
        branch: Some(first.to_string()),
        experiment: None,
    })
}

async fn results(ctx: &OpCtx<'_>, id: &str) -> Option<Seen> {
    let records = ctx.app?.store.at(&ctx.caller);
    let stored = records.experiment(id).await.ok()??;
    let detail = experiment::detail(records, &stored).await.ok()?;
    let head = &detail.head;
    let tasks = head.tasks.join(", ");
    Some(Seen {
        text: format!(
            "open experiment results: {} (id {id}), task {tasks}, status {}",
            one_line(&head.name, MAX_LINE),
            head.status
        ),
        label: format!("Experiment {}", one_line(&head.name, 60)),
        branch: None,
        experiment: Some(id.to_string()),
    })
}

fn item(kind: &'static str, id: &str) -> Option<Seen> {
    let one = kind.trim_end_matches('s');
    Some(Seen {
        text: format!("open {one}: {id} (its file: use_operation {kind}_get)"),
        label: format!("{}{} {id}", one[..1].to_uppercase(), &one[1..]),
        branch: None,
        experiment: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_says_what_is_open() {
        let run = |branch, step| Page::Run { branch, step };
        assert_eq!(page("/runs/r1/b1?step=17&fork=1"), run("b1", Some(17)));
        assert_eq!(page("/run?run=r1&branch=b1"), run("b1", None));
        assert_eq!(page("/world/r1/b1"), run("b1", None));
        assert_eq!(page("/compare/b1/b2"), Page::Compare(vec!["b1", "b2"]));
        assert_eq!(
            page("/compare?branches=b1%2Cb2,b3"),
            Page::Compare(vec!["b1", "b2", "b3"])
        );
        assert_eq!(page("/experiments/e1"), Page::Results("e1"));
        assert_eq!(
            page("/experiments/file/slip"),
            Page::Item("experiments", "slip")
        );
        for other in [
            "/",
            "/experiments/new",
            "/experiments/compare?ids=1",
            "/worlds/new",
        ] {
            assert_eq!(page(other), Page::Other, "{other}");
        }
    }

    #[test]
    fn what_a_page_sends_is_bounded() {
        let screen = Screen {
            path: "/x".repeat(5_000),
            recent: (0..500).map(|i| format!("clicked {i}")).collect(),
            selection: "y".repeat(90_000),
            problems: vec!["Couldn't\nsave".into(), " ".into()],
            ..Screen::default()
        };
        let text = screen.describe("");
        assert!(text.len() < 6_000, "{}", text.len());
        assert!(text.contains("just did: clicked 499") && !text.contains("clicked 480"));
        assert!(text.contains("problem shown: Couldn't save"));
    }

    #[test]
    fn an_item_is_named_for_the_person() {
        assert_eq!(item("setups", "solo").unwrap().label, "Setup solo");
    }
}
