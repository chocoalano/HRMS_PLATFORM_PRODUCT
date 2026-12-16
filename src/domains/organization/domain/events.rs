//! What a change to the structure is kept as in the audit trail, and what the platform is told.

use serde_json::Value;

/// The one event for every change to departments and positions; the payload says which.
pub const CHANGED: &str = "hrms.organization.changed.v1";
/// Who someone reports to changed, or will from the day named.
pub const LINE_CHANGED: &str = "hrms.organization.reporting_line_changed.v1";
/// An announcement became visible to those it is meant for.
pub const ANNOUNCED: &str = "hrms.organization.announcement_published.v1";
/// The time zone the company's calendar days are read by changed.
pub const TIME_ZONE_CHANGED: &str = "hrms.organization.time_zone_changed.v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditAction {
    DepartmentSaved,
    DepartmentArchived,
    PositionSaved,
    PositionArchived,
    LineProposed,
    LineApproved,
    LineRejected,
    LineEnded,
    LineWithdrawn,
    Delegated,
    DelegationRevoked,
    AnnouncementSaved,
    AnnouncementPublished,
    AnnouncementWithdrawn,
    TimeZoneChanged,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DepartmentSaved => "organization.department_saved",
            Self::DepartmentArchived => "organization.department_archived",
            Self::PositionSaved => "organization.position_saved",
            Self::PositionArchived => "organization.position_archived",
            Self::LineProposed => "organization.line_proposed",
            Self::LineApproved => "organization.line_approved",
            Self::LineRejected => "organization.line_rejected",
            Self::LineEnded => "organization.line_ended",
            Self::LineWithdrawn => "organization.line_withdrawn",
            Self::Delegated => "organization.delegated",
            Self::DelegationRevoked => "organization.delegation_revoked",
            Self::AnnouncementSaved => "organization.announcement_saved",
            Self::AnnouncementPublished => "organization.announcement_published",
            Self::AnnouncementWithdrawn => "organization.announcement_withdrawn",
            Self::TimeZoneChanged => "organization.time_zone_changed",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
}
