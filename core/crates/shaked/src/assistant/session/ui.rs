//! A conversation's part in using the app: the requests that wait for a page, told to the pages
//! that follow in order with every other change, and the last look the model was given.

use serde_json::json;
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

    /// The last look the model was given.
    pub fn last_look(&self) -> Option<Look> {
        self.state().saved.look.as_ref().map(|g| g.look.clone())
    }

    /// Gives the model `look`; what it reads. `full` sends it whole whatever came before.
    pub fn give_look(&self, look: Look, full: bool) -> String {
        let mut s = self.state();
        s.saved.looks += 1;
        let number = s.saved.looks;
        let text = looks::told(&look, number, s.saved.look.as_ref(), full);
        s.saved.look = Some(Given { number, look });
        text
    }

    /// Forgets the last look: what the page shows is unknown until the next one.
    pub fn forget_look(&self) {
        self.state().saved.look = None;
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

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

    /// After a summary the model no longer has the last look, so the next one is whole.
    #[test]
    fn a_look_is_forgotten_when_the_conversation_starts_over() {
        let s = session();
        s.give_look(page("/runs"), false);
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
