//! Who may decide what about someone's attendance.

use crate::domains::organization::Route;

/// Someone looking at requests.
#[derive(Clone, Debug)]
pub struct Reviewer {
    /// Their own record, when their account is linked to one.
    pub employee_id: Option<u64>,
    pub sub: String,
    /// They hold the permission to decide for anyone.
    pub approve: bool,
}

/// Whether this person decides for `subject`: by permission or as the first approver of their
/// route, and never for themselves or what they asked.
pub fn may_decide(reviewer: &Reviewer, subject: u64, requester_sub: Option<&str>, route: &Route) -> bool {
    reviewer.employee_id != Some(subject) && requester_sub != Some(reviewer.sub.as_str()) && reviews(reviewer, route)
}

/// Whether they are one of those who review this person, their own requests aside.
pub fn reviews(reviewer: &Reviewer, route: &Route) -> bool {
    reviewer.approve
        || route
            .steps
            .first()
            .is_some_and(|step| Some(step.employee_id) == reviewer.employee_id)
}
