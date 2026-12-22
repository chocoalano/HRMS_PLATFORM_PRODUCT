//! What is kept about a change, and what the rest of the platform is told.

use serde_json::Value;

pub const CLOCKED_IN: &str = "hrms.attendance.clocked_in.v1";
pub const CLOCKED_OUT: &str = "hrms.attendance.clocked_out.v1";
pub const CORRECTION_APPROVED: &str = "hrms.attendance.correction_approved.v1";
/// A correction was answered, yes or no.
pub const CORRECTION_DECIDED: &str = "hrms.attendance.correction_decided.v1";
/// Something waits for someone to look at it.
pub const EXCEPTION: &str = "hrms.attendance.exception.v1";

#[derive(Clone, Copy, Debug)]
pub enum AuditAction {
    SiteSaved,
    SiteArchived,
    SiteAssigned,
    SiteUnassigned,
    NetworksSaved,
    KioskAdded,
    KioskChanged,
    KioskTokenRenewed,
    KioskArchived,
    FaceEnrolled,
    FaceRemoved,
    ShiftSaved,
    ShiftArchived,
    RosterSet,
    RosterRemoved,
    ClockedIn,
    ClockedOut,
    CorrectionRequested,
    CorrectionApproved,
    CorrectionRejected,
    CorrectionWithdrawn,
    PunchApproved,
    PunchRejected,
    SelfieViewed,
    EvidenceViewed,
    RecapExported,
    SelfiesPurged,
    EvidencePurged,
    PunchesPurged,
    RetentionChanged,
    HolidayAdded,
    HolidayRemoved,
    WorkWeekSaved,
    SwapAsked,
    SwapAgreed,
    SwapDeclined,
    SwapCancelled,
    SwapApproved,
    SwapRejected,
    MachineAdded,
    MachineChanged,
    MachineResendAsked,
    MachineArchived,
    PinSet,
    LogImported,
    LogProfileSaved,
    LogProfileRemoved,
    PunchReleased,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SiteSaved => "attendance.site_saved",
            Self::SiteArchived => "attendance.site_archived",
            Self::SiteAssigned => "attendance.site_assigned",
            Self::SiteUnassigned => "attendance.site_unassigned",
            Self::NetworksSaved => "attendance.networks_saved",
            Self::KioskAdded => "attendance.kiosk_added",
            Self::KioskChanged => "attendance.kiosk_changed",
            Self::KioskTokenRenewed => "attendance.kiosk_token_renewed",
            Self::KioskArchived => "attendance.kiosk_archived",
            Self::FaceEnrolled => "attendance.face_enrolled",
            Self::FaceRemoved => "attendance.face_removed",
            Self::ShiftSaved => "attendance.shift_saved",
            Self::ShiftArchived => "attendance.shift_archived",
            Self::RosterSet => "attendance.roster_set",
            Self::RosterRemoved => "attendance.roster_removed",
            Self::ClockedIn => "attendance.clocked_in",
            Self::ClockedOut => "attendance.clocked_out",
            Self::CorrectionRequested => "attendance.correction_requested",
            Self::CorrectionApproved => "attendance.correction_approved",
            Self::CorrectionRejected => "attendance.correction_rejected",
            Self::CorrectionWithdrawn => "attendance.correction_withdrawn",
            Self::PunchApproved => "attendance.punch_approved",
            Self::PunchRejected => "attendance.punch_rejected",
            Self::SelfieViewed => "attendance.selfie_viewed",
            Self::EvidenceViewed => "attendance.evidence_viewed",
            Self::RecapExported => "attendance.recap_exported",
            Self::SelfiesPurged => "attendance.selfies_purged",
            Self::EvidencePurged => "attendance.evidence_purged",
            Self::PunchesPurged => "attendance.punches_purged",
            Self::RetentionChanged => "attendance.retention_changed",
            Self::HolidayAdded => "attendance.holiday_added",
            Self::HolidayRemoved => "attendance.holiday_removed",
            Self::WorkWeekSaved => "attendance.work_week_saved",
            Self::SwapAsked => "attendance.swap_asked",
            Self::SwapAgreed => "attendance.swap_agreed",
            Self::SwapDeclined => "attendance.swap_declined",
            Self::SwapCancelled => "attendance.swap_cancelled",
            Self::SwapApproved => "attendance.swap_approved",
            Self::SwapRejected => "attendance.swap_rejected",
            Self::MachineAdded => "attendance.machine_added",
            Self::MachineChanged => "attendance.machine_changed",
            Self::MachineResendAsked => "attendance.machine_resend_asked",
            Self::MachineArchived => "attendance.machine_archived",
            Self::PinSet => "attendance.pin_set",
            Self::LogImported => "attendance.log_imported",
            Self::LogProfileSaved => "attendance.log_profile_saved",
            Self::LogProfileRemoved => "attendance.log_profile_removed",
            Self::PunchReleased => "attendance.punch_released",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
}
