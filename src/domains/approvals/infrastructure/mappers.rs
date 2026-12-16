//! Rows to what the domain works with.

use super::records::{ApprovalRequest, ApprovalStep};
use crate::domains::approvals::domain::{Request, Step, Terms};

impl From<ApprovalStep> for Step {
    fn from(row: ApprovalStep) -> Self {
        Self {
            level: u8::try_from(row.level).unwrap_or(1),
            approver_id: row.approver_id,
            standing_in_for: row.standing_in_for,
            pool: row.pool,
            approved: row.approved,
            decided_by_sub: row.decided_by_sub,
            decided_at: row.decided_at,
            note: row.note,
            due_at: row.due_at,
            reminded_at: row.reminded_at,
            overdue_at: row.overdue_at,
        }
    }
}

/// A request with its turns, which the repository has read by level.
pub fn request(row: ApprovalRequest, steps: Vec<Step>) -> Request {
    Request {
        id: row.id,
        subject: row.subject,
        subject_id: row.subject_id,
        employee_id: row.employee_id,
        requested_by_sub: row.requested_by_sub,
        title: row.title,
        detail: row.detail,
        evidence_url: row.evidence_url,
        checks: row.checks.map(|checks| checks.0).unwrap_or_default(),
        adjustable: row.adjustable_amount,
        state: row.state,
        terms: Terms {
            version: u32::try_from(row.rule_version).unwrap_or_default(),
            hours: row.hours.and_then(|hours| u16::try_from(hours).ok()),
            on_overdue: row.on_overdue,
        },
        steps,
        created_at: row.created_at,
    }
}
