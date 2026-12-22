//! The rows of the performance tables. Only the repositories read and write them.

use laravel::crypt::Encrypted;
use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::domains::performance::domain::{
    ActionStatus, Cadence, CheckinValue, CompetencyTarget, CycleSettings, CycleStatus, Direction, GoalKind, GoalLevel,
    Level, MeetingStatus, PlanAction, PlanStatus, ProposalStatus, Relation, SnapshotGoal, Visibility,
};

#[model(table = "performance_cycles")]
pub struct PerformanceCycle {
    pub id: u64,
    pub tenant_id: u64,
    pub name: String,
    pub starts_on: Date,
    pub ends_on: Date,
    pub join_until: Date,
    pub scope_kind: String,
    pub scope_names: Json<Vec<String>>,
    pub cadence: Cadence,
    pub settings: Json<CycleSettings>,
    pub status: CycleStatus,
    pub opened_on: Option<Date>,
    pub started_on: Option<Date>,
    pub review_opened_on: Option<Date>,
    pub client_key: Option<String>,
    pub created_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "performance_participants")]
pub struct PerformanceParticipant {
    pub id: u64,
    pub tenant_id: u64,
    pub cycle_id: u64,
    pub employee_id: u64,
    pub manager_employee_id: Option<u64>,
    pub department: Option<String>,
    pub position: Option<String>,
    pub branch: Option<String>,
    pub plan_status: PlanStatus,
    pub plan_version: i32,
    #[serde(skip)]
    pub plan_note: Option<Encrypted<String>>,
    pub submitted_on: Option<Date>,
    pub decided_on: Option<Date>,
    pub decided_by_sub: Option<String>,
    pub potential: Option<Level>,
    pub potential_by_sub: Option<String>,
    pub asked_at_opening: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "performance_committee_members")]
pub struct PerformanceCommitteeMember {
    pub id: u64,
    pub tenant_id: u64,
    pub cycle_id: u64,
    pub employee_id: u64,
    pub member_sub: String,
    pub all_departments: bool,
    pub departments: Json<Vec<String>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "performance_results")]
pub struct PerformanceResult {
    pub id: u64,
    pub tenant_id: u64,
    pub cycle_id: u64,
    pub employee_id: u64,
    pub department: Option<String>,
    pub plan_version: i32,
    pub kpi_score: Option<i64>,
    pub competency_score: Option<i64>,
    pub raw_score: Option<i64>,
    pub potential: Option<Level>,
    pub calibrated_score: Option<i64>,
    pub calibrated_potential: Option<Level>,
    pub revision: i32,
    #[serde(skip)]
    pub sheet: Encrypted<String>,
    pub box_number: Option<i32>,
    pub published_on: Option<Date>,
    pub acknowledged_on: Option<Date>,
    #[serde(skip)]
    pub response: Option<Encrypted<String>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "performance_calibrations")]
pub struct PerformanceCalibration {
    pub id: u64,
    pub tenant_id: u64,
    pub cycle_id: u64,
    pub employee_id: u64,
    pub by_employee_id: u64,
    pub by_sub: String,
    pub score_before: Option<i64>,
    pub score_after: Option<i64>,
    pub potential_before: Option<Level>,
    pub potential_after: Option<Level>,
    #[serde(skip)]
    pub reason: Encrypted<String>,
    pub made_on: Date,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "performance_competencies")]
pub struct PerformanceCompetency {
    pub id: u64,
    pub tenant_id: u64,
    pub name: String,
    pub description: String,
    pub levels: Json<Vec<String>>,
    pub archived_at: Option<Timestamp>,
    pub created_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "performance_cycle_competencies")]
pub struct PerformanceCycleCompetency {
    pub id: u64,
    pub tenant_id: u64,
    pub cycle_id: u64,
    pub competency_id: u64,
    pub target: CompetencyTarget,
    pub target_name: String,
    pub name: String,
    pub description: String,
    pub levels: Json<Vec<String>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "performance_goals")]
pub struct PerformanceGoal {
    pub id: u64,
    pub tenant_id: u64,
    pub cycle_id: u64,
    pub level: GoalLevel,
    pub department: Option<String>,
    pub employee_id: Option<u64>,
    pub parent_id: Option<u64>,
    pub kind: GoalKind,
    pub title: String,
    pub description: String,
    pub weight: i32,
    pub client_key: Option<String>,
    pub created_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "performance_measures")]
pub struct PerformanceMeasure {
    pub id: u64,
    pub tenant_id: u64,
    pub goal_id: u64,
    pub position: i32,
    pub title: String,
    pub direction: Direction,
    pub target: i64,
    pub unit: String,
    pub actual: Option<i64>,
    pub actual_on: Option<Date>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "performance_plan_reviews")]
pub struct PerformancePlanReview {
    pub id: u64,
    pub tenant_id: u64,
    pub cycle_id: u64,
    pub employee_id: u64,
    pub action: PlanAction,
    pub version: i32,
    #[serde(skip)]
    pub note: Option<Encrypted<String>>,
    pub actor_sub: String,
    pub actor_employee_id: Option<u64>,
    pub snapshot: Json<Vec<SnapshotGoal>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "performance_checkins")]
pub struct PerformanceCheckin {
    pub id: u64,
    pub tenant_id: u64,
    pub cycle_id: u64,
    pub goal_id: u64,
    pub author_sub: String,
    pub author_employee_id: Option<u64>,
    pub checked_on: Date,
    #[serde(skip)]
    pub note: Option<Encrypted<String>>,
    pub recorded: Json<Vec<CheckinValue>>,
    pub evidence_path: Option<String>,
    pub evidence_name: Option<String>,
    pub evidence_mime: Option<String>,
    pub evidence_sha256: Option<String>,
    pub client_key: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "performance_peer_proposals")]
pub struct PerformancePeerProposal {
    pub id: u64,
    pub tenant_id: u64,
    pub cycle_id: u64,
    pub subject_employee_id: u64,
    pub peer_employee_id: u64,
    pub status: ProposalStatus,
    pub decided_by_sub: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// No timestamps: when a peer sent their answers is not kept.
#[model(table = "performance_review_assignments")]
pub struct PerformanceReviewAssignment {
    pub id: u64,
    pub tenant_id: u64,
    pub cycle_id: u64,
    pub subject_employee_id: u64,
    pub reviewer_employee_id: u64,
    pub relation: Relation,
    pub submitted: bool,
    #[serde(skip)]
    pub answers: Option<Encrypted<String>>,
    pub drafted_by_sub: Option<String>,
}

/// Nothing here names a reviewer, an assignment or a time. The key is a random (version 4) UUID, so
/// it says nothing about when the row was written.
#[model(table = "performance_anonymous_responses")]
pub struct PerformanceAnonymousResponse {
    pub id: String,
    pub tenant_id: u64,
    pub cycle_id: u64,
    pub subject_employee_id: u64,
    pub relation: Relation,
    #[serde(skip)]
    pub answers: Encrypted<String>,
}

#[model(table = "performance_meetings")]
pub struct PerformanceMeeting {
    pub id: u64,
    pub tenant_id: u64,
    pub manager_employee_id: u64,
    pub report_employee_id: u64,
    pub manager_sub: String,
    pub report_sub: String,
    pub scheduled_on: Date,
    pub scheduled_time: Option<String>,
    pub status: MeetingStatus,
    #[serde(skip)]
    pub agenda: Option<Encrypted<String>>,
    #[serde(skip)]
    pub shared_notes: Option<Encrypted<String>>,
    pub revision: i32,
    pub created_by_sub: String,
    pub client_key: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "performance_private_notes")]
pub struct PerformancePrivateNote {
    pub id: u64,
    pub tenant_id: u64,
    pub meeting_id: u64,
    pub author_sub: String,
    #[serde(skip)]
    pub body: Encrypted<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "performance_action_items")]
pub struct PerformanceActionItem {
    pub id: u64,
    pub tenant_id: u64,
    pub meeting_id: u64,
    pub owner_employee_id: u64,
    #[serde(skip)]
    pub title: Encrypted<String>,
    pub due_on: Date,
    pub status: ActionStatus,
    pub created_on: Date,
    pub done_on: Option<Date>,
    pub created_by_sub: String,
    pub client_key: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "performance_feedback")]
pub struct PerformanceFeedback {
    pub id: u64,
    pub tenant_id: u64,
    pub author_employee_id: u64,
    pub author_sub: String,
    pub recipient_employee_id: u64,
    pub recipient_sub: String,
    pub visibility: Visibility,
    #[serde(skip)]
    pub body: Encrypted<String>,
    pub given_on: Date,
    pub client_key: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
