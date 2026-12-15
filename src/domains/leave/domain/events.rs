//! What is kept about a change.

use serde_json::Value;

#[derive(Clone, Copy, Debug)]
pub enum AuditAction {
    TypeSaved,
    TypeArchived,
    Granted,
    Requested,
    Approved,
    Rejected,
    Cancelled,
    AttachmentViewed,
    Accrued,
    CollectiveDeclared,
    CollectiveWithdrawn,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TypeSaved => "leave.type_saved",
            Self::TypeArchived => "leave.type_archived",
            Self::Granted => "leave.granted",
            Self::Requested => "leave.requested",
            Self::Approved => "leave.approved",
            Self::Rejected => "leave.rejected",
            Self::Cancelled => "leave.cancelled",
            Self::AttachmentViewed => "leave.attachment_viewed",
            Self::Accrued => "leave.accrued",
            Self::CollectiveDeclared => "leave.collective_declared",
            Self::CollectiveWithdrawn => "leave.collective_withdrawn",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
}
