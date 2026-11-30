//! A conversation's part in using the app: the requests that wait for a page, told to the pages
//! that follow in order with every other change, and the last look the model was given.

use serde_json::{json, Value};
use tokio::sync::watch;

use super::{Session, State};
use crate::assistant::hands::{looks, Given, Look, Refusal, Report, Stage, Work};

impl Session {
    /// Asks tab `page` to do `work`: the call id, and how far it is from now on.
    pub fn ui_request(&self, page: &str, work: Work) -> (String, watch::Receiver<Stage>) {
        let mut s = self.state();
        let made = s.ui.add(page, work);
        self.tell_ui(&s);
        made
    }

    /// What tab `page` is to do for `call`, once.
    pub fn ui_take(&self, call: &str, page: &str) -> Result<Work, Refusal> {
        self.state().ui.take(call, page)
    }

    /// How `call` went, from the tab that took it; once.
    pub fn ui_answer(&self, call: &str, page: &str, report: Report) -> Result<(), Refusal> {
        let mut s = self.state();
        s.ui.answer(call, page, report)?;
        self.tell_ui(&s);
        Ok(())
    }

    /// Takes `call` back, if it still waits.
    pub fn ui_withdraw(&self, call: &str) {
        let mut s = self.state();
        if s.ui.withdraw(call) {
            self.tell_ui(&s);
        }
    }

    /// Tells the pages that follow which calls wait: the whole list, each time it changes.
    pub(super) fn tell_ui(&self, s: &State) {
        self.tell(json!({"type": "ui", "requests": s.ui.listed()}));
    }

    /// The last look the model was given: its refs are the ones it can name. It has unsaved
    /// work also when a newer look, not yet given, shows some.
    pub fn last_look(&self) -> Option<Look> {
        let s = self.state();
        let mut look = s.saved.look.as_ref()?.look.clone();
        look.dirty |= s.unsent_look.as_ref().is_some_and(|g| g.look.dirty);
        Some(look)
    }

    /// The text that gives the model `look`; `full` sends it whole whatever came before. It is
    /// told against the look before it: the last one given, or one of the same reply, whose
    /// result reaches the model before this one.
    pub fn give_look(&self, look: Look, full: bool) -> String {
        let mut s = self.state();
        s.saved.looks += 1;
        let number = s.saved.looks;
        let before = s.unsent_look.as_ref().or(s.saved.look.as_ref());
        let text = looks::told(&look, number, before, full);
        s.unsent_look = Some(Given { number, look });
        text
    }

    /// Adds the results of a reply's calls. The newest look among them counts as given from
    /// now on, in the same step, so what is saved never holds a look the model didn't get.
    pub fn push_results(&self, blocks: Vec<Value>) {
        if blocks.is_empty() {
            return;
        }
        let mut s = self.state();
        s.saved
            .messages
            .push(json!({"role": "user", "content": blocks}));
        if let Some(given) = s.unsent_look.take() {
            s.saved.look = Some(given);
        }
    }

    /// Forgets the last look and any newer one: what the page shows is unknown until the next.
    pub fn forget_look(&self) {
        let mut s = self.state();
        s.saved.look = None;
        s.unsent_look = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::{llm::Usage, options::Options};

    fn session() -> Session {
        let s = Session::new("s".into(), Options::default());
        s.begin("Look").unwrap();
        s
    }

    fn look() -> Work {
        Work {
            task: crate::assistant::hands::Do::Look {},
            agreed: false,
            warned: false,
        }
    }

    fn page(path: &str) -> Look {
        Look {
            path: path.into(),
            lines: vec!["[e1] button \"Go\"".into()],
            ..Look::default()
        }
    }

    /// The list is in the view and in the events, in order with every other change.
    #[test]
    fn the_pages_that_follow_see_what_waits() {
        let s = session();
        let (_, mut changes) = s.follow();
        let (call, _) = s.ui_request("tab", look());
        let listed = json!([{"call": call, "page": "tab"}]);
        assert_eq!(s.view()["ui"], listed);
        let told = changes.try_recv().unwrap();
        assert_eq!(told, json!({"type": "ui", "requests": listed}));
        s.ui_withdraw(&call);
        assert_eq!(changes.try_recv().unwrap()["requests"], json!([]));
        s.ui_withdraw(&call);
        assert!(changes.try_recv().is_err(), "nothing changed");
    }

    /// Whatever ends the answer takes back what still waits, and nothing of it is saved.
    #[test]
    fn the_end_of_an_answer_withdraws_its_requests() {
        let s = session();
        let (call, _) = s.ui_request("tab", look());
        let (_, doc) = s.document();
        assert!(!doc.contains(&call), "never saved");
        s.finish(&Usage::default());
        assert_eq!(s.view()["ui"], json!([]));
        assert_eq!(s.ui_take(&call, "tab"), Err(Refusal::Gone));
    }

    fn result(text: String) -> Vec<Value> {
        vec![json!({"type": "tool_result", "tool_use_id": "t", "content": text})]
    }

    /// A look counts as given only once its result is in what the model is sent. One whose
    /// answer ended first is never saved, and never the base of what a later look tells.
    #[test]
    fn a_look_counts_as_given_only_with_its_result() {
        let s = session();
        s.give_look(page("/runs"), false);
        assert_eq!(s.last_look(), None, "not given yet");
        assert!(!s.document().1.contains("[e1]"), "not saved");
        s.finish(&Usage::default());
        s.begin("Again").unwrap();
        let text = s.give_look(page("/runs"), false);
        assert!(text.starts_with("Look 2 at /runs:\n"), "whole: {text}");
        s.push_results(result(text));
        assert_eq!(s.last_look(), Some(page("/runs")));
    }

    /// The looks of one reply reach the model together and in order, so a later one is told
    /// against an earlier one. Unsaved work seen in the newest counts at once.
    #[test]
    fn the_looks_of_one_reply_build_on_each_other() {
        let s = session();
        let first = s.give_look(page("/runs"), false);
        s.push_results(result(first));
        let second = s.give_look(page("/x"), false);
        let third = s.give_look(page("/x"), false);
        assert!(second.starts_with("Look 2 at /x:\n"), "{second}");
        assert_eq!(third, "Look 3 at /x: nothing changed since look 2.");
        let dirty = Look {
            dirty: true,
            ..page("/x")
        };
        s.give_look(dirty, false);
        let known = s.last_look().unwrap();
        assert_eq!((known.path.as_str(), known.dirty), ("/runs", true));
        s.forget_look();
        s.push_results(result(second));
        assert_eq!(s.last_look(), None, "forgetting takes the newest too");
    }

    /// After a summary the model no longer has the last look, so the next one is whole.
    #[test]
    fn a_look_is_forgotten_when_the_conversation_starts_over() {
        let s = session();
        let text = s.give_look(page("/runs"), false);
        s.push_results(result(text));
        let (title, doc) = s.document();
        let back = Session::open("s", &title, &doc).unwrap();
        assert_eq!(
            back.last_look(),
            Some(page("/runs")),
            "kept with the conversation"
        );
        let again = s.give_look(page("/runs"), false);
        assert_eq!(again, "Look 2 at /runs: nothing changed since look 1.");
        s.restart_from(Vec::<Value>::new());
        assert_eq!(s.last_look(), None);
        assert!(s
            .give_look(page("/runs"), false)
            .starts_with("Look 3 at /runs:\n"));
    }
}
