//! What the model is told of a look. The first look at a page is sent whole; a later one of the
//! same page as the lines that changed, when that is much shorter. Each carries a number, so the
//! model can tell which look a change is against. The conversation is only ever added to, so the
//! cached prompt stays valid.

use serde::{Deserialize, Serialize};
use similar::TextDiff;

use super::page::Look;

/// A change is sent instead of the whole look only if it is at most this share of its length.
const MOST_OF_FULL: f64 = 0.6;

/// The last look the model was given, kept with the conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Given {
    pub number: u64,
    pub look: Look,
}

/// What the model reads of `look`, its look number `number`. `before` is the last look it was
/// given; `full` asks for the whole look whatever came before.
pub fn told(look: &Look, number: u64, before: Option<&Given>, full: bool) -> String {
    let whole = body(look);
    let earlier = before.filter(|b| !full && b.look.path == look.path);
    let Some(earlier) = earlier else {
        return format!("Look {number} at {}:\n{whole}", look.path);
    };
    let diff = TextDiff::from_lines(&body(&earlier.look), &whole)
        .unified_diff()
        .context_radius(1)
        .to_string();
    let (path, then) = (&look.path, earlier.number);
    match diff.is_empty() {
        true => format!("Look {number} at {path}: nothing changed since look {then}."),
        false if diff.len() as f64 <= whole.len() as f64 * MOST_OF_FULL => {
            format!("Look {number} at {path}, what changed since look {then}:\n{diff}")
        }
        false => format!("Look {number} at {path}:\n{whole}"),
    }
}

/// The text of a look, without its number.
fn body(look: &Look) -> String {
    let mut out = format!("title: {}\n", look.title);
    if look.dirty {
        out.push_str("This page has unsaved changes.\n");
    }
    for line in &look.lines {
        out.push_str(line);
        out.push('\n');
    }
    if look.cut {
        out.push_str("(The page holds more than fits here.)\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(path: &str, lines: &[&str]) -> Look {
        Look {
            path: path.into(),
            title: "Runs".into(),
            lines: lines.iter().map(|l| l.to_string()).collect(),
            ..Look::default()
        }
    }

    fn given(look: Look) -> Given {
        Given { number: 1, look }
    }

    fn many(changed: usize) -> Vec<String> {
        let mut lines: Vec<String> = (0..40)
            .map(|i| format!("[e{i}] link \"Run {i}\""))
            .collect();
        lines[changed] = "[e99] button \"Stop\"".into();
        lines
    }

    #[test]
    fn the_first_look_at_a_page_is_whole() {
        let look = page("/runs", &["[e1] link \"Run 1\""]);
        let text = told(&look, 1, None, false);
        assert!(
            text.starts_with("Look 1 at /runs:\ntitle: Runs\n[e1] link"),
            "{text}"
        );
        let other = told(&look, 2, Some(&given(page("/", &["x"]))), false);
        assert!(
            other.starts_with("Look 2 at /runs:\n"),
            "another page: {other}"
        );
    }

    #[test]
    fn a_small_change_is_sent_as_the_lines_that_changed() {
        let before = page("/runs", &[]);
        let before = Look {
            lines: many(0)[1..].to_vec(),
            ..before
        };
        let now = Look {
            lines: many(20)[1..].to_vec(),
            ..before.clone()
        };
        let text = told(&now, 2, Some(&given(before.clone())), false);
        assert!(
            text.starts_with("Look 2 at /runs, what changed since look 1:\n@@"),
            "{text}"
        );
        assert!(
            text.contains("-[e20] link \"Run 20\"\n+[e99] button \"Stop\""),
            "{text}"
        );
        assert!(
            !text.contains("Run 5\""),
            "one line of context only: {text}"
        );
        let whole = told(&now, 3, Some(&given(before.clone())), true);
        assert!(whole.starts_with("Look 3 at /runs:\n") && whole.contains("Run 5\""));
        let same = told(&before, 4, Some(&given(before.clone())), false);
        assert_eq!(same, "Look 4 at /runs: nothing changed since look 1.");
    }

    #[test]
    fn a_large_change_is_sent_whole() {
        let before = page("/runs", &["a", "b", "c"]);
        let now = page("/runs", &["d", "e", "f"]);
        let text = told(&now, 2, Some(&given(before)), false);
        assert_eq!(text, "Look 2 at /runs:\ntitle: Runs\nd\ne\nf\n");
    }

    #[test]
    fn unsaved_work_and_a_cut_are_said() {
        let look = Look {
            dirty: true,
            cut: true,
            ..page("/x", &["a"])
        };
        let text = told(&look, 1, None, false);
        assert!(text.contains("unsaved changes") && text.contains("more than fits"));
    }
}
