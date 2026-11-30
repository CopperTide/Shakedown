//! A run's result run: which branch of its fork tree says what the run came to.
//!
//! A run is its first branch plus every fork made from it. When the first branch failed (a lost
//! connection, a model error) and a fork carried the world on to the end of the day, the run is
//! that fork's: its status and checks are the run's. The rule, in order:
//!
//! 1. the newest branch that reached the end (passed, or failed its checks without an error);
//! 2. else the newest branch still going (running or queued): the run waits on it;
//! 3. else the newest branch: the last attempt says why the run did not finish.
//!
//! Experiments (`suite::load`) and the runs list (`store::runs`) both use it.

use crate::model::{Branch, BranchStatus};

/// True when the branch ran its world to the end and was scored there: it passed, or it failed
/// its checks with no error (an error means it stopped early and was scored as it stood).
pub fn reached_end(b: &Branch) -> bool {
    match b.status {
        BranchStatus::Passed => true,
        BranchStatus::Failed => b.error.is_none(),
        _ => false,
    }
}

/// The run's result branch among `branches` (one run's); None when there are none.
pub fn result_of(branches: &[Branch]) -> Option<&Branch> {
    let newest = |keep: &dyn Fn(&Branch) -> bool| {
        branches
            .iter()
            .filter(|b| keep(b))
            .max_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)))
    };
    newest(&reached_end)
        .or_else(|| newest(&|b| b.status.goes_on()))
        .or_else(|| newest(&|_| true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit;
    use chrono::Duration;

    /// Branch `id`, made `secs` after the first, with `status` and `error`.
    fn at(id: &str, secs: i64, status: BranchStatus, error: Option<&str>) -> Branch {
        let b = testkit::branch(status);
        Branch {
            id: id.into(),
            created_at: b.created_at + Duration::seconds(secs),
            error: error.map(Into::into),
            ..b
        }
    }

    const LOST: Option<&str> = Some("model call failed (502)");

    #[test]
    fn a_fork_that_finished_the_day_is_the_result_of_a_failed_run() {
        let tree = [
            at("run", 0, BranchStatus::InfraError, LOST),
            at("fork1", 10, BranchStatus::InfraError, LOST),
            at("fork2", 20, BranchStatus::Failed, None),
        ];
        assert_eq!(result_of(&tree).map(|b| b.id.as_str()), Some("fork2"));
    }

    #[test]
    fn the_newest_branch_that_reached_the_end_wins_over_a_later_failure() {
        let tree = [
            at("run", 0, BranchStatus::Passed, None),
            at("fork", 10, BranchStatus::Failed, Some("the lead failed")),
        ];
        assert_eq!(result_of(&tree).map(|b| b.id.as_str()), Some("run"));
    }

    #[test]
    fn without_a_finished_branch_a_running_fork_then_the_last_attempt_is_the_result() {
        let running = [
            at("run", 0, BranchStatus::InfraError, LOST),
            at("fork", 10, BranchStatus::Running, None),
            at("late", 20, BranchStatus::Stopped, None),
        ];
        assert_eq!(result_of(&running).map(|b| b.id.as_str()), Some("fork"));
        let ended = [
            at("run", 0, BranchStatus::BudgetExceeded, Some("cap")),
            at("fork", 10, BranchStatus::InfraError, LOST),
        ];
        assert_eq!(result_of(&ended).map(|b| b.id.as_str()), Some("fork"));
        assert!(result_of(&[]).is_none());
    }

    #[test]
    fn only_a_clean_pass_or_check_failure_reached_the_end() {
        assert!(reached_end(&at("a", 0, BranchStatus::Passed, None)));
        assert!(reached_end(&at("b", 0, BranchStatus::Failed, None)));
        assert!(!reached_end(&at("c", 0, BranchStatus::Failed, LOST)));
        assert!(!reached_end(&at(
            "d",
            0,
            BranchStatus::BudgetExceeded,
            None
        )));
        assert!(!reached_end(&at("e", 0, BranchStatus::Stopped, None)));
    }
}
