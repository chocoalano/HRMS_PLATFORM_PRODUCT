//! What is kept about a change, and what the rest of the platform is told.

use serde_json::Value;

pub const CREATED: &str = "hrms.ats.requisition_created.v1";
pub const SUBMITTED: &str = "hrms.ats.requisition_submitted.v1";
pub const APPROVED: &str = "hrms.ats.requisition_approved.v1";
pub const REJECTED: &str = "hrms.ats.requisition_rejected.v1";
pub const OPENED: &str = "hrms.ats.requisition_opened.v1";
pub const HELD: &str = "hrms.ats.requisition_held.v1";
pub const RESUMED: &str = "hrms.ats.requisition_resumed.v1";
pub const CLOSED: &str = "hrms.ats.requisition_closed.v1";
pub const CANCELLED: &str = "hrms.ats.requisition_cancelled.v1";
pub const HEADCOUNT_CHANGED: &str = "hrms.ats.requisition_headcount_changed.v1";
pub const FILLED: &str = "hrms.ats.requisition_filled.v1";
pub const CANDIDATE_CREATED: &str = "hrms.ats.candidate_created.v1";
pub const CANDIDATE_UPDATED: &str = "hrms.ats.candidate_updated.v1";
pub const CV_UPLOADED: &str = "hrms.ats.candidate_cv_uploaded.v1";
pub const CONSENT_RECORDED: &str = "hrms.ats.candidate_consent_recorded.v1";
pub const TALENT_POOL_CHANGED: &str = "hrms.ats.candidate_talent_pool_changed.v1";
pub const CANDIDATES_MERGED: &str = "hrms.ats.candidates_merged.v1";
pub const APPLICATION_ADDED: &str = "hrms.ats.application_added.v1";
pub const APPLICATION_MOVED: &str = "hrms.ats.application_moved.v1";
pub const APPLICATION_WITHDRAWN: &str = "hrms.ats.application_withdrawn.v1";
pub const STAGES_CHANGED: &str = "hrms.ats.stages_changed.v1";
pub const INTERVIEW_SCHEDULED: &str = "hrms.ats.interview_scheduled.v1";
pub const INTERVIEW_CANCELLED: &str = "hrms.ats.interview_cancelled.v1";
pub const SCORECARD_SUBMITTED: &str = "hrms.ats.scorecard_submitted.v1";
pub const OFFER_CREATED: &str = "hrms.ats.offer_created.v1";
pub const OFFER_UPDATED: &str = "hrms.ats.offer_updated.v1";
pub const OFFER_SUBMITTED: &str = "hrms.ats.offer_submitted.v1";
pub const OFFER_APPROVED: &str = "hrms.ats.offer_approved.v1";
pub const OFFER_REJECTED: &str = "hrms.ats.offer_rejected.v1";
pub const OFFER_SENT: &str = "hrms.ats.offer_sent.v1";
pub const OFFER_ACCEPTED: &str = "hrms.ats.offer_accepted.v1";
pub const OFFER_DECLINED: &str = "hrms.ats.offer_declined.v1";
pub const OFFER_NO_RESPONSE: &str = "hrms.ats.offer_no_response.v1";
pub const OFFER_EXPIRED: &str = "hrms.ats.offer_expired.v1";
pub const OFFER_WITHDRAWN: &str = "hrms.ats.offer_withdrawn.v1";

#[derive(Clone, Copy, Debug)]
pub enum AuditAction {
    Created,
    Updated,
    Submitted,
    Approved,
    Rejected,
    Opened,
    Held,
    Resumed,
    Closed,
    Cancelled,
    HeadcountChanged,
    HireRecorded,
    Filled,
    CandidateCreated,
    CandidateUpdated,
    CandidateViewed,
    CvUploaded,
    CvDownloaded,
    ConsentRecorded,
    ConsentEvidenceViewed,
    TalentPoolChanged,
    CandidatesMerged,
    CandidatesImported,
    ApplicationAdded,
    ApplicationMoved,
    ApplicationWithdrawn,
    StageAdded,
    StageRenamed,
    StagesReordered,
    StageRemoved,
    InterviewScheduled,
    InterviewCancelled,
    ScorecardSubmitted,
    OfferCreated,
    OfferUpdated,
    OfferSubmitted,
    OfferApproved,
    OfferRejected,
    OfferSent,
    OfferAccepted,
    OfferDeclined,
    OfferUnanswered,
    OfferExpired,
    OfferWithdrawn,
    OfferDownloaded,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Created => "ats.requisition_created",
            Self::Updated => "ats.requisition_updated",
            Self::Submitted => "ats.requisition_submitted",
            Self::Approved => "ats.requisition_approved",
            Self::Rejected => "ats.requisition_rejected",
            Self::Opened => "ats.requisition_opened",
            Self::Held => "ats.requisition_held",
            Self::Resumed => "ats.requisition_resumed",
            Self::Closed => "ats.requisition_closed",
            Self::Cancelled => "ats.requisition_cancelled",
            Self::HeadcountChanged => "ats.requisition_headcount_changed",
            Self::HireRecorded => "ats.requisition_hire_recorded",
            Self::Filled => "ats.requisition_filled",
            Self::CandidateCreated => "ats.candidate_created",
            Self::CandidateUpdated => "ats.candidate_updated",
            Self::CandidateViewed => "ats.candidate_viewed",
            Self::CvUploaded => "ats.candidate_cv_uploaded",
            Self::CvDownloaded => "ats.candidate_cv_downloaded",
            Self::ConsentRecorded => "ats.candidate_consent_recorded",
            Self::ConsentEvidenceViewed => "ats.candidate_consent_evidence_viewed",
            Self::TalentPoolChanged => "ats.candidate_talent_pool_changed",
            Self::CandidatesMerged => "ats.candidates_merged",
            Self::CandidatesImported => "ats.candidates_imported",
            Self::ApplicationAdded => "ats.application_added",
            Self::ApplicationMoved => "ats.application_moved",
            Self::ApplicationWithdrawn => "ats.application_withdrawn",
            Self::StageAdded => "ats.stage_added",
            Self::StageRenamed => "ats.stage_renamed",
            Self::StagesReordered => "ats.stages_reordered",
            Self::StageRemoved => "ats.stage_removed",
            Self::InterviewScheduled => "ats.interview_scheduled",
            Self::InterviewCancelled => "ats.interview_cancelled",
            Self::ScorecardSubmitted => "ats.scorecard_submitted",
            Self::OfferCreated => "ats.offer_created",
            Self::OfferUpdated => "ats.offer_updated",
            Self::OfferSubmitted => "ats.offer_submitted",
            Self::OfferApproved => "ats.offer_approved",
            Self::OfferRejected => "ats.offer_rejected",
            Self::OfferSent => "ats.offer_sent",
            Self::OfferAccepted => "ats.offer_accepted",
            Self::OfferDeclined => "ats.offer_declined",
            Self::OfferUnanswered => "ats.offer_no_response",
            Self::OfferExpired => "ats.offer_expired",
            Self::OfferWithdrawn => "ats.offer_withdrawn",
            Self::OfferDownloaded => "ats.offer_downloaded",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
}
