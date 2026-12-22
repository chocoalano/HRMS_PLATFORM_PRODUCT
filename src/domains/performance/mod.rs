//! Performance: cycles and who takes part, the competencies a cycle asks about, goals with their
//! approval, check-ins, the peers a person asks for, reviews, the scores they give, their
//! calibration by a committee, publication and reports; and, outside any cycle, 1-on-1 meetings
//! with their action items, feedback and kudos.
//!
//! This is the domain's public contract, and where its ports are wired to what serves them. It reads
//! people, their managers and the departments from the organization.

// The folders below are declared here, so that they hold only what the architecture draws.

pub mod delivery {
    pub mod http {
        pub mod handlers;
        pub mod requests;
        pub mod responses;
    }
}

mod application {
    pub mod commands;
    pub mod jobs;
    pub mod ports;

    pub mod services {
        pub mod calibrate_results;
        pub mod manage_action_items;
        pub mod manage_checkins;
        pub mod manage_competencies;
        pub mod manage_cycles;
        pub mod manage_feedback;
        pub mod manage_goals;
        pub mod manage_meetings;
        pub mod manage_participants;
        pub mod manage_peers;
        pub mod publish_results;
        pub mod report_performance;
        pub mod run_reviews;
        pub mod score_reviews;
        pub mod send_reminders;
        pub mod share_figures;
    }
}

mod domain {
    mod calibration;
    mod checkin;
    mod competency;
    mod cycle;
    pub mod errors;
    mod events;
    mod feedback;
    mod goal;
    mod meeting;
    pub mod policies;
    pub mod repositories;
    mod review;

    pub use calibration::{
        ApprovedResult, Calibration, CommitteeMember, CompetencyResult, Level, NewCalibration, NewResult, ResultRecord,
        ResultSheet,
    };
    pub use checkin::{Checkin, CheckinValue, Evidence, FileType, NewCheckin};
    pub use competency::{Competency, CompetencyChoice, CompetencyDetails, CompetencyTarget, CycleCompetency};
    pub use cycle::{
        Cadence, Cycle, CycleDetails, CycleSettings, CycleStatus, NewParticipant, Participant, ParticipantScope,
        PlanState, PlanStatus, RelationWeights, Viewer,
    };
    pub use errors::{
        CalibrationRefusal, CheckinRefusal, CompetencyRefusal, CycleRefusal, FeedbackRefusal, GoalRefusal,
        MeetingRefusal, ProposalRefusal, ResultRefusal, ReviewRefusal,
    };
    pub use events::{
        ACTION_ITEM_SAVED, AuditAction, AuditEntry, CHECKIN_RECORDED, CYCLE_ADVANCED, CYCLE_CREATED, FEEDBACK_GIVEN,
        GOAL_REMOVED, GOAL_SAVED, MEETING_SCHEDULED, PARTICIPANTS_CHANGED, PEER_DECIDED, PEERS_PROPOSED, PLAN_APPROVED,
        PLAN_RETURNED, PLAN_SUBMITTED, RESULT_ACKNOWLEDGED, RESULT_CALIBRATED, RESULTS_PUBLISHED, REVIEW_SUBMITTED,
    };
    pub use feedback::{Feedback, NewFeedback, Visibility};
    pub use goal::{
        Decimal, Direction, Goal, GoalDetails, GoalKind, GoalLevel, Measure, MeasureDetails, NewGoal, NewPlanReview,
        PlanAction, PlanReview, SnapshotGoal,
    };
    pub use meeting::{
        ActionAge, ActionItem, ActionStatus, Meeting, MeetingContent, MeetingStatus, NewActionItem, NewMeeting, Side,
    };
    pub use review::{
        Answers, Assignment, Group, GroupScore, NewAssignment, PeerProposal, ProposalStatus, Rating, Relation,
        Response, ShownGroup,
    };
}

mod infrastructure {
    pub mod bell_team;
    pub mod encrypted_disk;
    pub mod mappers;
    pub mod named_records;
    pub mod postgres_checkin_repository;
    pub mod postgres_competency_repository;
    pub mod postgres_cycle_repository;
    pub mod postgres_feedback_repository;
    pub mod postgres_goal_repository;
    pub mod postgres_meeting_repository;
    pub mod postgres_result_repository;
    pub mod postgres_review_repository;
    pub mod records;
    pub mod tenant_journal;
}

pub use infrastructure::named_records::CycleNames;

use infrastructure::bell_team::BellTeam;
use infrastructure::encrypted_disk::EncryptedDisk;
use infrastructure::postgres_checkin_repository::PostgresCheckinRepository;
use infrastructure::postgres_competency_repository::PostgresCompetencyRepository;
use infrastructure::postgres_cycle_repository::PostgresCycleRepository;
use infrastructure::postgres_feedback_repository::PostgresFeedbackRepository;
use infrastructure::postgres_goal_repository::PostgresGoalRepository;
use infrastructure::postgres_meeting_repository::PostgresMeetingRepository;
use infrastructure::postgres_result_repository::PostgresResultRepository;
use infrastructure::postgres_review_repository::PostgresReviewRepository;
use infrastructure::tenant_journal::TenantJournal;

use crate::domains::organization::OrganizationPorts;

pub use application::commands::{
    Adjusting, Appointing, CONVERSATION_FIELDS, Creating, Drafting, RESULT_FIELDS, REVIEW_FIELDS, Recording, Upload,
};
pub use application::ports::{Journal, Ports, Team, Vault};
pub use application::services::calibrate_results;
pub use application::services::calibrate_results::Board;
pub use application::services::manage_action_items;
pub use application::services::manage_action_items::Assigning;
pub use application::services::manage_checkins;
pub use application::services::manage_checkins::MAX_EVIDENCE_BYTES;
pub use application::services::manage_competencies;
pub use application::services::manage_cycles;
pub use application::services::manage_feedback;
pub use application::services::manage_feedback::Giving;
pub use application::services::manage_goals;
pub use application::services::manage_goals::Plan;
pub use application::services::manage_meetings;
pub use application::services::manage_meetings::Scheduling;
pub use application::services::manage_participants;
pub use application::services::manage_peers;
pub use application::services::publish_results;
pub use application::services::report_performance;
pub use application::services::report_performance::Audience;
pub use application::services::run_reviews;
pub use application::services::run_reviews::Completion;
pub use application::services::score_reviews;
pub use application::services::score_reviews::Score;
pub use application::services::send_reminders;
pub use application::services::share_figures;

pub use domain::policies;
pub use domain::repositories::{
    CheckinRepository, CompetencyRepository, CycleRepository, FeedbackRepository, GoalRepository, MeetingRepository,
    ResultRepository, ReviewRepository,
};
pub use domain::{
    ActionAge, ActionItem, ActionStatus, Answers, Assignment, Cadence, Checkin, CheckinRefusal, CheckinValue,
    Competency, CompetencyChoice, CompetencyDetails, CompetencyRefusal, CompetencyTarget, Cycle, CycleCompetency,
    CycleDetails, CycleRefusal, CycleSettings, CycleStatus, Decimal, Direction, Evidence, FileType, Goal, GoalDetails,
    GoalKind, GoalLevel, GoalRefusal, Group, GroupScore, Measure, MeasureDetails, NewAssignment, NewCheckin, NewGoal,
    NewParticipant, NewPlanReview, Participant, ParticipantScope, PeerProposal, PlanAction, PlanReview, PlanState,
    PlanStatus, ProposalRefusal, ProposalStatus, Rating, Relation, RelationWeights, Response, ReviewRefusal,
    ShownGroup, SnapshotGoal, Viewer,
};
pub use domain::{
    ApprovedResult, Calibration, CalibrationRefusal, CommitteeMember, CompetencyResult, Level, NewCalibration,
    NewResult, ResultRecord, ResultRefusal, ResultSheet,
};
pub use domain::{
    Feedback, FeedbackRefusal, Meeting, MeetingContent, MeetingRefusal, MeetingStatus, NewActionItem, NewFeedback,
    NewMeeting, Side, Visibility,
};

/// The results of a published cycle, for whatever decides bonuses or promotions: nothing before
/// publication, and nothing here writes to payroll. Call it in the tenant's context.
pub async fn approved_results(
    scope: crate::shared::tenancy::TenantScope,
    cycle_id: u64,
) -> laravel::Result<Vec<ApprovedResult>> {
    publish_results::approved(&ports(), scope, cycle_id).await
}

/// The ports the use cases work through: the tenant's database and the organization's.
pub fn ports() -> impl Ports {
    Wired {
        cycles: PostgresCycleRepository,
        competencies: PostgresCompetencyRepository,
        goals: PostgresGoalRepository,
        checkins: PostgresCheckinRepository,
        reviews: PostgresReviewRepository,
        meetings: PostgresMeetingRepository,
        feedback: PostgresFeedbackRepository,
        results: PostgresResultRepository,
        team: BellTeam,
        vault: EncryptedDisk,
        journal: TenantJournal,
        organization: crate::domains::organization::ports(),
    }
}

struct Wired {
    cycles: PostgresCycleRepository,
    competencies: PostgresCompetencyRepository,
    goals: PostgresGoalRepository,
    checkins: PostgresCheckinRepository,
    reviews: PostgresReviewRepository,
    meetings: PostgresMeetingRepository,
    feedback: PostgresFeedbackRepository,
    results: PostgresResultRepository,
    team: BellTeam,
    vault: EncryptedDisk,
    journal: TenantJournal,
    organization: OrganizationPorts,
}

impl Ports for Wired {
    type Cycles = PostgresCycleRepository;
    type Competencies = PostgresCompetencyRepository;
    type Goals = PostgresGoalRepository;
    type Checkins = PostgresCheckinRepository;
    type Reviews = PostgresReviewRepository;
    type Meetings = PostgresMeetingRepository;
    type Feedback = PostgresFeedbackRepository;
    type Results = PostgresResultRepository;
    type Team = BellTeam;
    type Vault = EncryptedDisk;
    type Journal = TenantJournal;

    fn cycles(&self) -> &Self::Cycles {
        &self.cycles
    }

    fn competencies(&self) -> &Self::Competencies {
        &self.competencies
    }

    fn goals(&self) -> &Self::Goals {
        &self.goals
    }

    fn checkins(&self) -> &Self::Checkins {
        &self.checkins
    }

    fn reviews(&self) -> &Self::Reviews {
        &self.reviews
    }

    fn meetings(&self) -> &Self::Meetings {
        &self.meetings
    }

    fn feedback(&self) -> &Self::Feedback {
        &self.feedback
    }

    fn results(&self) -> &Self::Results {
        &self.results
    }

    fn team(&self) -> &Self::Team {
        &self.team
    }

    fn vault(&self) -> &Self::Vault {
        &self.vault
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn organization(&self) -> &OrganizationPorts {
        &self.organization
    }
}

#[cfg(test)]
mod tests {
    mod calibration_flow_tests;
    mod calibration_policy_tests;
    mod conversation_flow_tests;
    mod conversation_policy_tests;
    mod flow_tests;
    mod policy_tests;
    mod repository_tests;
    mod review_flow_tests;
    mod review_policy_tests;
    mod service_tests;
    mod share_figures_tests;
}
