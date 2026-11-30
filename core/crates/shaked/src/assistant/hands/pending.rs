//! The requests that wait for a page. The network may drop at any moment, so each is done at
//! most once: only the tab that asked takes it, it is taken once, and its result counts once.
//! The pages that follow see only which calls wait and for which tab, never what to do.

use serde_json::{json, Value};
use tokio::sync::watch;

use super::page::{Report, Work};

/// How far a request is.
#[derive(Debug, Clone, PartialEq)]
pub enum Stage {
    Waiting,
    Taken,
    Answered(Report),
}

/// Why a page can't take a request or send its result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// It was answered, withdrawn, or never made.
    Gone,
    /// Another tab asked for it.
    NotYours,
    /// It was taken already.
    Taken,
    /// A result came before the request was taken.
    NotTaken,
}

struct Request {
    call: String,
    page: String,
    work: Work,
    stage: watch::Sender<Stage>,
}

/// The requests of one conversation. Never saved: after a restart nothing waits.
#[derive(Default)]
pub struct Requests {
    list: Vec<Request>,
}

impl Requests {
    /// Adds a request for tab `page`: its call id, and how far it is from now on.
    pub fn add(&mut self, page: &str, work: Work) -> (String, watch::Receiver<Stage>) {
        let call = uuid::Uuid::new_v4().simple().to_string();
        let (stage, seen) = watch::channel(Stage::Waiting);
        self.list.push(Request {
            call: call.clone(),
            page: page.to_string(),
            work,
            stage,
        });
        (call, seen)
    }

    /// What tab `page` is to do for `call`, once.
    pub fn take(&mut self, call: &str, page: &str) -> Result<Work, Refusal> {
        let request = self.mine(call, page)?;
        if *request.stage.borrow() != Stage::Waiting {
            return Err(Refusal::Taken);
        }
        request.stage.send_replace(Stage::Taken);
        Ok(request.work.clone())
    }

    /// Passes on how `call` went. It is then done: a second result changes nothing.
    pub fn answer(&mut self, call: &str, page: &str, report: Report) -> Result<(), Refusal> {
        if *self.mine(call, page)?.stage.borrow() == Stage::Waiting {
            return Err(Refusal::NotTaken);
        }
        let at = self.list.iter().position(|r| r.call == call);
        let request = self.list.remove(at.expect("mine() found it"));
        request.stage.send_replace(Stage::Answered(report));
        Ok(())
    }

    /// Takes `call` back; true when it was there. A page that took it stops before its next step.
    pub fn withdraw(&mut self, call: &str) -> bool {
        let before = self.list.len();
        self.list.retain(|r| r.call != call);
        self.list.len() < before
    }

    /// Takes every request back; true when there was one.
    pub fn clear(&mut self) -> bool {
        let had = !self.list.is_empty();
        self.list.clear();
        had
    }

    /// What the pages that follow are told: `[{call, page}]`.
    pub fn listed(&self) -> Value {
        let one = |r: &Request| json!({"call": r.call, "page": r.page});
        Value::Array(self.list.iter().map(one).collect())
    }

    fn mine(&self, call: &str, page: &str) -> Result<&Request, Refusal> {
        let request = self.list.iter().find(|r| r.call == call);
        let request = request.ok_or(Refusal::Gone)?;
        match request.page == page {
            true => Ok(request),
            false => Err(Refusal::NotYours),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::hands::Do;

    fn look() -> Work {
        Work {
            task: Do::Look {},
            agreed: false,
            warned: false,
        }
    }

    fn report() -> Report {
        Report {
            done: Some(1),
            ..Report::default()
        }
    }

    #[test]
    fn a_request_is_taken_once_by_its_own_tab() {
        let mut all = Requests::default();
        let (call, seen) = all.add("tab-a", look());
        assert_eq!(all.listed(), json!([{"call": call, "page": "tab-a"}]));
        assert_eq!(all.take(&call, "tab-b"), Err(Refusal::NotYours));
        assert_eq!(
            *seen.borrow(),
            Stage::Waiting,
            "another tab changes nothing"
        );
        assert_eq!(all.take(&call, "tab-a"), Ok(look()));
        assert_eq!(all.take(&call, "tab-a"), Err(Refusal::Taken));
        assert_eq!(*seen.borrow(), Stage::Taken);
        assert_eq!(all.take("nope", "tab-a"), Err(Refusal::Gone));
    }

    #[test]
    fn a_result_counts_once_and_only_after_the_take() {
        let mut all = Requests::default();
        let (call, seen) = all.add("tab-a", look());
        assert_eq!(all.answer(&call, "tab-a", report()), Err(Refusal::NotTaken));
        all.take(&call, "tab-a").unwrap();
        assert_eq!(all.answer(&call, "tab-b", report()), Err(Refusal::NotYours));
        assert_eq!(all.answer(&call, "tab-a", report()), Ok(()));
        assert_eq!(*seen.borrow(), Stage::Answered(report()));
        assert_eq!(
            all.answer(&call, "tab-a", Report::default()),
            Err(Refusal::Gone)
        );
        assert_eq!(
            *seen.borrow(),
            Stage::Answered(report()),
            "the first one counts"
        );
        assert_eq!(all.listed(), json!([]));
    }

    #[test]
    fn a_withdrawn_request_can_be_neither_taken_nor_answered() {
        let mut all = Requests::default();
        let (call, _) = all.add("tab-a", look());
        let (other, _) = all.add("tab-a", look());
        all.take(&call, "tab-a").unwrap();
        assert!(all.withdraw(&call));
        assert!(!all.withdraw(&call));
        assert_eq!(all.answer(&call, "tab-a", report()), Err(Refusal::Gone));
        assert!(all.clear());
        assert_eq!(all.take(&other, "tab-a"), Err(Refusal::Gone));
        assert!(!all.clear());
    }
}
