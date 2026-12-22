//! What is kept about a change, and what the rest of the platform is told. Neither carries a number
//! of a goal or a word of a note.

use serde_json::Value;

pub const CYCLE_CREATED: &str = "hrms.performance.cycle_created.v1";
pub const CYCLE_ADVANCED: &str = "hrms.performance.cycle_advanced.v1";
pub const PARTICIPANTS_CHANGED: &str = "hrms.performance.participants_changed.v1";
pub const GOAL_SAVED: &str = "hrms.performance.goal_saved.v1";
pub const GOAL_REMOVED: &str = "hrms.performance.goal_removed.v1";
pub const PLAN_SUBMITTED: &str = "hrms.performance.plan_submitted.v1";
pub const PLAN_APPROVED: &str = "hrms.performance.plan_approved.v1";
pub const PLAN_RETURNED: &str = "hrms.performance.plan_returned.v1";
pub const CHECKIN_RECORDED: &str = "hrms.performance.checkin_recorded.v1";
pub const PEERS_PROPOSED: &str = "hrms.performance.peers_proposed.v1";
pub const PEER_DECIDED: &str = "hrms.performance.peer_decided.v1";
pub const REVIEW_SUBMITTED: &str = "hrms.performance.review_submitted.v1";
pub const MEETING_SCHEDULED: &str = "hrms.performance.meeting_scheduled.v1";
pub const ACTION_ITEM_SAVED: &str = "hrms.performance.action_item_saved.v1";
pub const FEEDBACK_GIVEN: &str = "hrms.performance.feedback_given.v1";
pub const RESULT_CALIBRATED: &str = "hrms.performance.result_calibrated.v1";
pub const RESULTS_PUBLISHED: &str = "hrms.performance.results_published.v1";
pub const RESULT_ACKNOWLEDGED: &str = "hrms.performance.result_acknowledged.v1";

#[derive(Clone, Copy, Debug)]
pub enum AuditAction {
    CycleCreated,
    CycleUpdated,
    CycleRemoved,
    CycleAdvanced,
    ParticipantsAdded,
    ParticipantRemoved,
    ParticipantManagerChanged,
    CompetencySaved,
    CompetencyArchived,
    CycleCompetenciesSaved,
    GoalCreated,
    GoalUpdated,
    GoalRemoved,
    PlanSubmitted,
    PlanApproved,
    PlanReturned,
    CheckinRecorded,
    EvidenceViewed,
    PeersProposed,
    PeerApproved,
    PeerRejected,
    PeerWithdrawn,
    ReviewsOpened,
    ReviewsClosed,
    ReviewerChanged,
    ReviewSubmitted,
    ResultViewed,
    MeetingScheduled,
    MeetingUpdated,
    MeetingStatusChanged,
    PrivateNoteSaved,
    ActionItemCreated,
    ActionItemUpdated,
    ActionItemStatusChanged,
    FeedbackGiven,
    FeedbackRemoved,
    CommitteeAppointed,
    CommitteeDismissed,
    PotentialRated,
    ResultCalibrated,
    CalibrationViewed,
    ResultsPublished,
    ResultAcknowledged,
    ReportExported,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CycleCreated => "performance.cycle_created",
            Self::CycleUpdated => "performance.cycle_updated",
            Self::CycleRemoved => "performance.cycle_removed",
            Self::CycleAdvanced => "performance.cycle_advanced",
            Self::ParticipantsAdded => "performance.participants_added",
            Self::ParticipantRemoved => "performance.participant_removed",
            Self::ParticipantManagerChanged => "performance.participant_manager_changed",
            Self::CompetencySaved => "performance.competency_saved",
            Self::CompetencyArchived => "performance.competency_archived",
            Self::CycleCompetenciesSaved => "performance.cycle_competencies_saved",
            Self::GoalCreated => "performance.goal_created",
            Self::GoalUpdated => "performance.goal_updated",
            Self::GoalRemoved => "performance.goal_removed",
            Self::PlanSubmitted => "performance.plan_submitted",
            Self::PlanApproved => "performance.plan_approved",
            Self::PlanReturned => "performance.plan_returned",
            Self::CheckinRecorded => "performance.checkin_recorded",
            Self::EvidenceViewed => "performance.evidence_viewed",
            Self::PeersProposed => "performance.peers_proposed",
            Self::PeerApproved => "performance.peer_approved",
            Self::PeerRejected => "performance.peer_rejected",
            Self::PeerWithdrawn => "performance.peer_withdrawn",
            Self::ReviewsOpened => "performance.reviews_opened",
            Self::ReviewsClosed => "performance.reviews_closed",
            Self::ReviewerChanged => "performance.reviewer_changed",
            Self::ReviewSubmitted => "performance.review_submitted",
            Self::ResultViewed => "performance.result_viewed",
            Self::MeetingScheduled => "performance.meeting_scheduled",
            Self::MeetingUpdated => "performance.meeting_updated",
            Self::MeetingStatusChanged => "performance.meeting_status_changed",
            Self::PrivateNoteSaved => "performance.private_note_saved",
            Self::ActionItemCreated => "performance.action_item_created",
            Self::ActionItemUpdated => "performance.action_item_updated",
            Self::ActionItemStatusChanged => "performance.action_item_status_changed",
            Self::FeedbackGiven => "performance.feedback_given",
            Self::FeedbackRemoved => "performance.feedback_removed",
            Self::CommitteeAppointed => "performance.committee_appointed",
            Self::CommitteeDismissed => "performance.committee_dismissed",
            Self::PotentialRated => "performance.potential_rated",
            Self::ResultCalibrated => "performance.result_calibrated",
            Self::CalibrationViewed => "performance.calibration_viewed",
            Self::ResultsPublished => "performance.results_published",
            Self::ResultAcknowledged => "performance.result_acknowledged",
            Self::ReportExported => "performance.report_exported",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
}
