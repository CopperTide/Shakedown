//! Using the app: the page the person has open does the work in its own DOM, so they watch it
//! happen, and it has exactly their access. shaked decides what may be done and keeps each
//! request until that page has taken it, once.
//!
//! - [`page`]: what passes between shaked and the page, bounded on arrival.
//! - [`rules`]: which paths and steps the assistant may use, and which ask the person first.
//! - [`pending`]: the requests that wait for a page, each done at most once.
//! - [`looks`]: what the model is told of a look: all of it, or only what changed.

pub mod looks;
pub mod page;
pub mod pending;
pub mod rules;

use std::time::Duration;

pub use looks::Given;
pub use page::{Action, Control, Do, Kind, Look, Report, Step, Work};
pub use pending::{Refusal, Requests, Stage};

/// How long a request may wait to be taken: longer than a lost stream takes to come back.
pub const TAKE: Duration = Duration::from_secs(35);
/// How long a page that took a request may take to say how it went.
pub const RESULT: Duration = Duration::from_secs(30);
/// How long a page may wait for the person to press **Next**.
pub const POINT_WAIT: Duration = Duration::from_secs(10 * 60);
/// The longest tab id a question may carry, in bytes.
pub const MAX_TAB_ID: usize = 64;

/// How long each part of a request may take. Tests make them short.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub take: Duration,
    pub result: Duration,
    pub point: Duration,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            take: TAKE,
            result: RESULT,
            point: POINT_WAIT,
        }
    }
}

/// The tab that asked a question: its id, made when the page loaded and never stored, and
/// whether the person shares their screen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tab {
    pub id: Option<String>,
    pub shared: bool,
}

impl Tab {
    /// Why a tab id can't be used; none for one that can.
    pub fn refused(&self) -> Option<&'static str> {
        let id = self.id.as_deref()?;
        let fine = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        match id.len() <= MAX_TAB_ID && !id.is_empty() && id.chars().all(fine) {
            true => None,
            false => Some("the page id must be 1 to 64 letters, digits, '-' or '_'"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_id_is_short_and_plain() {
        let tab = |id: &str| Tab {
            id: Some(id.into()),
            shared: true,
        };
        assert_eq!(tab("4f0c-a_1").refused(), None);
        assert_eq!(Tab::default().refused(), None, "a question from elsewhere");
        for bad in ["", "a b", "a\"b", &"x".repeat(MAX_TAB_ID + 1)] {
            assert!(tab(bad).refused().is_some(), "{bad}");
        }
        assert!(tab(&"x".repeat(MAX_TAB_ID)).refused().is_none());
    }

    /// A request waits longer than a lost stream takes to come back (its pings come every 10
    /// seconds), and a point waits long enough for the person to read.
    #[test]
    fn the_time_limits_are_the_ones_the_design_names() {
        let secs = Duration::from_secs;
        assert_eq!((TAKE, RESULT, POINT_WAIT), (secs(35), secs(30), secs(600)));
        let limits = Limits::default();
        assert_eq!(
            (limits.take, limits.result, limits.point),
            (TAKE, RESULT, POINT_WAIT)
        );
    }
}
