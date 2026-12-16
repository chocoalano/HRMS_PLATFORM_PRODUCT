//! What the approvals pages are given.

use serde::Serialize;

use crate::domains::approvals::run_approvals::{Said, Waiting};
use crate::domains::approvals::{Check, OnOverdue, Pool, Request, Rule, State, Subject};

/// How far a request is, for whoever asked.
#[derive(Serialize)]
pub struct ProgressView {
    pub state: State,
    /// The turn being waited on, while pending.
    pub level: Option<u8>,
    pub levels: usize,
    /// Whether it waits on HR rather than on one person.
    pub with_hr: bool,
    pub with_finance: bool,
    /// Why it was rejected, or what the last approver noted.
    pub note: Option<String>,
    /// When the turn being waited on is late.
    pub due_at: Option<String>,
}

/// When the turn being waited on is late, and whether it already is.
fn deadline(request: &Request) -> (Option<String>, bool) {
    let due = request.current().and_then(|step| step.due_at);

    (
        due.map(|due| due.to_string()),
        due.is_some_and(|due| due <= laravel::now().timestamp()),
    )
}

impl From<&Request> for ProgressView {
    fn from(request: &Request) -> Self {
        let current = request.current();

        Self {
            state: request.state,
            level: current.map(|step| step.level),
            levels: request.steps.len(),
            with_hr: current.is_some_and(|step| step.approver_id.is_none() && step.pool != Some(Pool::Finance)),
            with_finance: current.is_some_and(|step| step.pool == Some(Pool::Finance)),
            note: request.steps.iter().rev().find_map(|step| step.note.clone()),
            due_at: deadline(request).0,
        }
    }
}

#[derive(Serialize)]
pub struct WaitingView {
    pub id: u64,
    pub subject: Subject,
    pub who: String,
    pub title: String,
    pub detail: String,
    pub level: u8,
    pub levels: usize,
    pub asked_at: String,
    pub due_at: Option<String>,
    pub overdue: bool,
    pub evidence_url: Option<String>,
    pub checks: Vec<Check>,
    /// The most the answer may agree to, when it may agree to less than was asked.
    pub adjustable: Option<i64>,
    /// Which saving of the rule it was asked under; 0 for the default.
    pub rule_version: u32,
    pub history: Vec<Said>,
    /// Where the answer goes.
    pub decide_url: String,
}

impl From<Waiting> for WaitingView {
    fn from(waiting: Waiting) -> Self {
        let request = waiting.request;
        let (due_at, overdue) = deadline(&request);
        // The owning domain records the answer, since it applies the outcome.
        let decide_url = match request.subject {
            Subject::Leave => format!("/time-off/request-decisions/{}", request.subject_id),
            Subject::Overtime => format!("/overtime/request-decisions/{}", request.subject_id),
            Subject::Reimbursement => format!("/reimbursements/request-decisions/{}", request.subject_id),
            Subject::CashAdvance => format!("/cash-advances/request-decisions/{}", request.subject_id),
            Subject::Requisition => format!("/ats/requisition-decisions/{}", request.subject_id),
            Subject::Offer => format!("/ats/offer-decisions/{}", request.subject_id),
        };

        Self {
            id: request.id,
            subject: request.subject,
            who: waiting.who,
            level: request.current().map_or(1, |step| step.level),
            levels: request.steps.len(),
            title: request.title,
            detail: request.detail,
            asked_at: request.created_at.to_string(),
            due_at,
            overdue,
            evidence_url: request.evidence_url,
            checks: request.checks,
            adjustable: request.adjustable,
            rule_version: request.terms.version,
            history: waiting.history,
            decide_url,
        }
    }
}

/// A turn as another system is told of it. It is answered at the request's own `decision` path.
#[derive(Serialize)]
pub struct ApiWaitingView {
    pub subject: Subject,
    pub request_id: u64,
    pub who: String,
    pub title: String,
    pub detail: String,
    /// The turn to send back with the answer.
    pub level: u8,
    pub levels: usize,
    pub asked_at: String,
    pub due_at: Option<String>,
    pub overdue: bool,
    pub attachment_url: Option<String>,
    pub checks: Vec<Check>,
    pub rule_version: u32,
    pub history: Vec<Said>,
}

impl From<Waiting> for ApiWaitingView {
    fn from(waiting: Waiting) -> Self {
        let request = waiting.request;
        let attachment_url = match request.subject {
            Subject::Leave => request
                .evidence_url
                .is_some()
                .then(|| format!("/api/v1/hrms/time-off/requests/{}/attachment", request.subject_id)),
            Subject::Overtime
            | Subject::Reimbursement
            | Subject::CashAdvance
            | Subject::Requisition
            | Subject::Offer => None,
        };
        let (due_at, overdue) = deadline(&request);

        Self {
            subject: request.subject,
            request_id: request.subject_id,
            who: waiting.who,
            level: request.current().map_or(1, |step| step.level),
            levels: request.steps.len(),
            title: request.title,
            detail: request.detail,
            asked_at: request.created_at.to_string(),
            due_at,
            overdue,
            attachment_url,
            checks: request.checks,
            rule_version: request.terms.version,
            history: waiting.history,
        }
    }
}

#[derive(Serialize)]
pub struct RuleView {
    pub subject: Subject,
    pub levels: u8,
    pub department_head: bool,
    pub hr: bool,
    pub finance: bool,
    pub hours: Option<u16>,
    pub on_overdue: OnOverdue,
    pub version: u32,
}

impl RuleView {
    pub fn new(subject: Subject, rule: Rule) -> Self {
        Self {
            subject,
            levels: rule.levels,
            department_head: rule.extra.department_head,
            hr: rule.extra.hr,
            finance: rule.extra.finance,
            hours: rule.terms.hours,
            on_overdue: rule.terms.on_overdue,
            version: rule.terms.version,
        }
    }
}

/// How long one of the other queues may wait.
#[derive(Serialize)]
pub struct LimitView {
    pub queue: &'static str,
    pub hours: Option<u16>,
}
