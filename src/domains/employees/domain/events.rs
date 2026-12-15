//! What a change to employees is kept as in the audit trail, and what the rest of the platform is
//! told about it. Every use case that writes picks from these, so both decisions are visible.

use std::fmt;

use laravel::time::civil::Date;
use serde_json::Value;

use super::{Employee, EmployeeStatus, Movement};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditAction {
    Created,
    Updated,
    Deleted,
    Imported,
    Exported,
    ProfileUpdated,
    IdentityViewed,
    IdentityUpdated,
    AccountLinked,
    AccountUnlinked,
    AccessInvited,
    AccessRevocationRequested,
    PermissionsUpdated,
    BranchAccessUpdated,
    EmploymentRecorded,
    EmploymentChangeCancelled,
    EmploymentApproved,
    EmploymentRejected,
    AssetHandedOver,
    AssetReturned,
    AssetRegistered,
    AssetUpdated,
    IdentityExportRequested,
    IdentityExportApproved,
    IdentityExportRejected,
    ReconciliationCompared,
    ReconciliationAssigned,
    ReconciliationResolved,
    DocumentUploaded,
    DocumentDownloaded,
    DocumentDeleted,
    IdentityExported,
    TemplateSaved,
    TemplateRemoved,
    SignatureRequested,
    SignatureSent,
    SignatureDiscarded,
    SignatureSigned,
    SignatureDeclined,
    OffboardingTicked,
    OffboardingUnticked,
    RecordsPurged,
    RetentionChanged,
    ProfileChangeRequested,
    ProfileChangeCancelled,
    ProfileChangeApproved,
    ProfileChangeRejected,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Created => "employee.created",
            Self::Updated => "employee.updated",
            Self::Deleted => "employee.deleted",
            Self::Imported => "employee.imported",
            Self::Exported => "employee.exported",
            Self::ProfileUpdated => "profile.updated",
            Self::IdentityViewed => "employee.identity_viewed",
            Self::IdentityUpdated => "employee.identity_updated",
            Self::AccountLinked => "employee.account_linked",
            Self::AccountUnlinked => "employee.account_unlinked",
            Self::AccessInvited => "employee.access_invited",
            Self::AccessRevocationRequested => "employee.access_revocation_requested",
            Self::PermissionsUpdated => "access.updated",
            Self::BranchAccessUpdated => "access.branches_updated",
            Self::EmploymentRecorded => "employee.employment_recorded",
            Self::EmploymentChangeCancelled => "employee.employment_change_cancelled",
            Self::EmploymentApproved => "employee.employment_approved",
            Self::EmploymentRejected => "employee.employment_rejected",
            Self::AssetHandedOver => "employee.asset_handed_over",
            Self::AssetReturned => "employee.asset_returned",
            Self::AssetRegistered => "employee.asset_registered",
            Self::AssetUpdated => "employee.asset_updated",
            Self::IdentityExportRequested => "employee.identity_export_requested",
            Self::IdentityExportApproved => "employee.identity_export_approved",
            Self::IdentityExportRejected => "employee.identity_export_rejected",
            Self::ReconciliationCompared => "reconciliation.compared",
            Self::ReconciliationAssigned => "reconciliation.issue_assigned",
            Self::ReconciliationResolved => "reconciliation.issue_resolved",
            Self::DocumentUploaded => "employee.document_uploaded",
            Self::DocumentDownloaded => "employee.document_downloaded",
            Self::DocumentDeleted => "employee.document_deleted",
            Self::IdentityExported => "employee.identity_exported",
            Self::TemplateSaved => "signature.template_saved",
            Self::TemplateRemoved => "signature.template_removed",
            Self::SignatureRequested => "signature.requested",
            Self::SignatureSent => "signature.sent",
            Self::SignatureDiscarded => "signature.discarded",
            Self::SignatureSigned => "signature.signed",
            Self::SignatureDeclined => "signature.declined",
            Self::OffboardingTicked => "employee.offboarding_ticked",
            Self::OffboardingUnticked => "employee.offboarding_unticked",
            Self::RecordsPurged => "employees.records_purged",
            Self::ProfileChangeRequested => "profile.change_requested",
            Self::ProfileChangeCancelled => "profile.change_cancelled",
            Self::ProfileChangeApproved => "profile.change_approved",
            Self::ProfileChangeRejected => "profile.change_rejected",
            Self::RetentionChanged => "employees.retention_changed",
        }
    }
}

/// One entry of the audit trail. `meta` names what changed, never the values of it. `before` and
/// `after` carry the record of a change so that the trail can keep a fingerprint of each.
#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
    pub before: Option<Snapshot>,
    pub after: Option<Snapshot>,
}

/// A record as it was or as it is. It holds personal data, so it never shows itself in a log.
#[derive(Clone)]
pub struct Snapshot(Value);

impl Snapshot {
    pub const fn new(record: Value) -> Self {
        Self(record)
    }

    pub const fn value(&self) -> &Value {
        &self.0
    }
}

impl fmt::Debug for Snapshot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Snapshot(..)")
    }
}

/// The events other parts of the platform may act on. The version is part of the name: a payload
/// that changes shape gets a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventName {
    Created,
    Updated,
    Terminated,
    /// A movement was approved, for payroll among others.
    Movement,
}

impl EventName {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Created => "hrms.employee.created.v1",
            Self::Updated => "hrms.employee.updated.v1",
            Self::Terminated => "hrms.employee.terminated.v1",
            Self::Movement => "hrms.employee.movement.v1",
        }
    }

    /// What a change from `before` to `after` is told as: employment ending is its own event.
    pub fn of_change(before: EmployeeStatus, after: EmployeeStatus) -> Self {
        if after.has_left() && !before.has_left() {
            Self::Terminated
        } else {
            Self::Updated
        }
    }
}

/// What happened to one employee. It names the record and the fields that changed, and carries none
/// of their values: a consumer that needs them asks for the employee.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmployeeEvent {
    pub name: EventName,
    pub employee_id: u64,
    pub employee_number: String,
    pub fields: Vec<&'static str>,
    /// Only on a movement.
    pub movement: Option<MovementFacts>,
}

/// What a movement means for pay: from which day, and whether that day is inside a pay period.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovementFacts {
    pub movement: Movement,
    pub effective_date: Date,
    pub prorate: bool,
    pub affects_salary: bool,
    /// An approved one that will not happen after all.
    pub cancelled: bool,
}

impl EmployeeEvent {
    pub fn new(name: EventName, employee: &Employee, fields: Vec<&'static str>) -> Self {
        Self {
            name,
            employee_id: employee.id,
            employee_number: employee.employee_number.clone(),
            fields,
            movement: None,
        }
    }
}
