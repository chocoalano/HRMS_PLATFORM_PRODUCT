//! Rows as the domain speaks of them.

use super::records;
use crate::domains::organization::domain::{
    Announcement, Attached, Audience, Delegation, Department, NewAnnouncement, Poll, Position, Receipt, ReportingLine,
    Vote,
};

impl From<records::Department> for Department {
    fn from(row: records::Department) -> Self {
        Self {
            id: row.id,
            code: row.code,
            name: row.name,
            parent_id: row.parent_id,
            head_employee_id: row.head_employee_id,
            archived: row.archived_at.is_some(),
        }
    }
}

impl From<records::Position> for Position {
    fn from(row: records::Position) -> Self {
        Self {
            id: row.id,
            code: row.code,
            title: row.title,
            level: i64::from(row.level),
            department_id: row.department_id,
            quota: row.quota.map(i64::from),
            archived: row.archived_at.is_some(),
        }
    }
}

impl From<records::ReportingLine> for ReportingLine {
    fn from(row: records::ReportingLine) -> Self {
        Self {
            id: row.id,
            employee_id: row.employee_id,
            manager_id: row.manager_id,
            kind: row.kind,
            effective_from: row.effective_from,
            effective_to: row.effective_to,
            reason: row.reason,
            recorded_by_sub: row.recorded_by_sub,
            approval: row.approval,
            prorate: row.prorate,
        }
    }
}

impl From<records::ApprovalDelegation> for Delegation {
    fn from(row: records::ApprovalDelegation) -> Self {
        Self {
            id: row.id,
            manager_id: row.manager_id,
            delegate_id: row.delegate_id,
            starts_on: row.starts_on,
            ends_on: row.ends_on,
            reason: row.reason,
            revoked: row.revoked_at.is_some(),
        }
    }
}

impl From<records::Announcement> for Announcement {
    fn from(row: records::Announcement) -> Self {
        // A kind this version does not know is kept from everyone rather than shown to all.
        let audience = match row.audience.as_str() {
            "company" => Audience::Company,
            "branch" => Audience::Branch {
                id: row.branch_id.unwrap_or_default(),
            },
            _ => Audience::Department {
                name: row.department.unwrap_or_default(),
            },
        };

        Self {
            id: row.id,
            content: NewAnnouncement {
                title: row.title,
                body: row.body,
                audience,
                poll: row.poll_question.map(|question| Poll {
                    question,
                    options: row
                        .poll_options
                        .as_deref()
                        .and_then(|list| serde_json::from_str(list).ok())
                        .unwrap_or_default(),
                }),
            },
            version: u32::try_from(row.version).unwrap_or(1),
            attachment: row
                .attachment_path
                .zip(row.attachment_name)
                .map(|(path, name)| Attached { path, name }),
            publish_at: row.publish_at,
            published_at: row.published_at,
            withdrawn_at: row.withdrawn_at,
        }
    }
}

impl From<records::AnnouncementVote> for Vote {
    fn from(row: records::AnnouncementVote) -> Self {
        Self {
            announcement_id: row.announcement_id,
            employee_id: row.employee_id,
            choice: usize::try_from(row.choice).unwrap_or(usize::MAX),
        }
    }
}

impl From<records::AnnouncementRead> for Receipt {
    fn from(row: records::AnnouncementRead) -> Self {
        Self {
            announcement_id: row.announcement_id,
            employee_id: row.employee_id,
            version: u32::try_from(row.version).unwrap_or_default(),
            read_at: row.read_at,
        }
    }
}
