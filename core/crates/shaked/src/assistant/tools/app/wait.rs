//! Handing a request to the page and waiting for how it went. The request is withdrawn however
//! the wait ends: done, timed out, or dropped because the answer was stopped. So it never runs
//! apart from the answer, as other changes do.

use tokio::{sync::watch, time::timeout};

use crate::assistant::{
    hands::{Limits, Report, Stage, Work},
    session::Session,
};

pub const NOT_TAKEN: &str = "Nothing happened: the page that asked didn't pick this up in time. \
It may have been closed or reloaded (a reloaded page is a new one), or busy with a request of \
another conversation. Tell the person, and that they can ask again from the page they have open \
once it is free.";
const UNKNOWN: &str = "The page took this but didn't say how it went, so the outcome is unknown. \
Look at the page (app_look) before you do anything else.";

/// Why a request came to no report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unanswered {
    /// No page took it: nothing happened.
    NotTaken,
    /// The page took it and said nothing: it may have been done.
    Unknown,
}

impl Unanswered {
    /// What the model is told.
    pub fn told(self) -> &'static str {
        match self {
            Unanswered::NotTaken => NOT_TAKEN,
            Unanswered::Unknown => UNKNOWN,
        }
    }
}

/// Asks tab `page` to do `work` and waits for its report. A page that waits for the person
/// (`long`) may take longer.
pub async fn ask_page(
    session: &Session,
    limits: Limits,
    (page, work, long): (&str, Work, bool),
) -> Result<Report, Unanswered> {
    let (call, mut stage) = session.ui_request(page, work);
    let _withdraw = Withdraw {
        session,
        call: &call,
    };
    if reached(&mut stage, limits.take, |s| *s != Stage::Waiting)
        .await
        .is_none()
    {
        return Err(Unanswered::NotTaken);
    }
    let patience = if long { limits.point } else { limits.result };
    let answered = |s: &Stage| matches!(s, Stage::Answered(_));
    match reached(&mut stage, patience, answered).await {
        Some(Stage::Answered(report)) => Ok(report),
        _ => {
            // What the page shows now is unknown, so the next step can't rely on the last look.
            session.forget_look();
            Err(Unanswered::Unknown)
        }
    }
}

/// The stage the request reached that `wanted` accepts, if it did within `limit`.
async fn reached(
    stage: &mut watch::Receiver<Stage>,
    limit: std::time::Duration,
    wanted: impl FnMut(&Stage) -> bool,
) -> Option<Stage> {
    let waited = timeout(limit, stage.wait_for(wanted)).await;
    waited.ok()?.ok().map(|seen| seen.clone())
}

/// Takes the request back when the wait ends in any way.
struct Withdraw<'a> {
    session: &'a Session,
    call: &'a str,
}

impl Drop for Withdraw<'_> {
    fn drop(&mut self) {
        self.session.ui_withdraw(self.call);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use futures_util::FutureExt;
    use serde_json::json;

    use super::*;
    use crate::assistant::{
        hands::{Do, Look},
        options::Options,
    };

    fn session() -> Session {
        let s = Session::new("s".into(), Options::default());
        s.begin("Look").unwrap();
        s
    }

    fn look() -> Work {
        Work {
            task: Do::Look {},
            agreed: false,
            warned: false,
        }
    }

    fn short() -> Limits {
        let ms = Duration::from_millis;
        Limits {
            take: ms(40),
            result: ms(40),
            point: ms(400),
        }
    }

    /// The call that waits, once there is one.
    async fn call_of(s: &Session) -> String {
        loop {
            if let Some(call) = s.view()["ui"][0]["call"].as_str() {
                return call.to_string();
            }
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test]
    async fn a_report_comes_back_once_and_the_request_is_gone() {
        let s = session();
        let asked = ask_page(&s, short(), ("tab", look(), false));
        let page = async {
            let call = call_of(&s).await;
            assert_eq!(s.ui_take(&call, "tab"), Ok(look()));
            let report = crate::assistant::hands::Report {
                done: Some(0),
                ..Default::default()
            };
            s.ui_answer(&call, "tab", report).unwrap();
        };
        let (report, ()) = tokio::join!(asked, page);
        assert_eq!(report.unwrap().done, Some(0));
        assert_eq!(s.view()["ui"], json!([]));
    }

    #[tokio::test]
    async fn a_request_nobody_takes_did_nothing() {
        let s = session();
        let err = ask_page(&s, short(), ("tab", look(), false)).await;
        assert_eq!(err.unwrap_err(), Unanswered::NotTaken);
        let told = Unanswered::NotTaken.told();
        assert!(told.starts_with("Nothing happened"), "{told}");
        // One tab does one request at a time, so another conversation may hold it.
        assert!(
            told.contains("busy with a request of another conversation"),
            "{told}"
        );
        assert_eq!(s.view()["ui"], json!([]));
    }

    /// A late result is dropped, and the model must look again before it acts.
    #[tokio::test]
    async fn a_request_taken_and_never_answered_has_an_unknown_outcome() {
        let s = session();
        s.give_look(Look::default(), false);
        let asked = ask_page(&s, short(), ("tab", look(), false));
        let page = async {
            let call = call_of(&s).await;
            s.ui_take(&call, "tab").unwrap();
            call
        };
        let (err, call) = tokio::join!(asked, page);
        assert_eq!(err.unwrap_err(), Unanswered::Unknown);
        assert!(Unanswered::Unknown.told().contains("outcome is unknown"));
        assert_eq!(s.last_look(), None);
        let late = s.ui_answer(&call, "tab", Default::default());
        assert_eq!(late, Err(crate::assistant::hands::Refusal::Gone));
    }

    /// Stopping the answer drops the wait, and that takes the request back.
    #[tokio::test]
    async fn a_dropped_wait_withdraws_its_request() {
        let s = session();
        let mut asked = Box::pin(ask_page(&s, short(), ("tab", look(), true)));
        assert!((&mut asked).now_or_never().is_none());
        let call = call_of(&s).await;
        drop(asked);
        assert_eq!(s.view()["ui"], json!([]));
        assert!(s.ui_take(&call, "tab").is_err());
    }
}
