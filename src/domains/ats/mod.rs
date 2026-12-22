//! Recruitment: requests for people to be hired, the candidates for them, the pipeline they go
//! through with its interviews and scorecards, the offers made to them, and in later phases
//! onboarding.
//!
//! This is the domain's public contract, and where its ports are wired to what serves them. It asks
//! approvals who answers a request or a second approval, reads the organization's departments, and
//! takes letter templates and the signature provider from employees.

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
        pub mod convert_candidate;
        pub mod import_candidates;
        pub mod manage_candidates;
        pub mod manage_interviews;
        pub mod manage_offers;
        pub mod manage_onboarding;
        pub mod manage_pipeline;
        pub mod manage_requisitions;
        pub mod manage_retention;
        pub mod manage_sourcing;
        pub mod report_recruitment;
        pub mod share_figures;
    }
}

mod domain {
    mod calendar;
    mod candidate;
    pub mod errors;
    mod events;
    mod interview;
    mod offer;
    mod onboarding;
    mod pipeline;
    pub mod policies;
    pub mod report;
    pub mod repositories;
    mod requisition;
    mod retention;
    mod sourcing;

    pub use calendar::{Invite, calendar_file};
    pub use interview::{Criterion, Interview, Moved, NewInterview, NewScorecard, Score, Scorecard, Viewer};
    pub use offer::{NewOffer, Offer, OfferStamp, OfferStatus, OfferTerms};
    pub use onboarding::{
        Completion, Conversion, ConversionMode, EmployeeContact, NewConversion, NewTask, Readiness, SameAs, Task,
        TaskEvidence, TaskGroup, TaskKind, TaskNotice, TaskStatus, Template, TemplateItem,
    };
    pub use pipeline::{
        Application, ApplicationStatus, HistoryEvent, NewApplication, NewStageChange, Stage, StageChange, StageKind,
    };

    pub use candidate::{
        Candidate, CandidateDetails, CandidateFilter, CandidateSource, CandidateStatus, Consent, ConsentMethod,
        ConsentTerm, Cv, Evidence, Identity, Match, NewCandidate, NewConsent, Search,
    };
    pub use errors::{
        CandidateRefusal, ConversionRefusal, OfferRefusal, OnboardingRefusal, PipelineRefusal, RequisitionRefusal,
        RetentionRefusal, SourcingRefusal,
    };
    pub use events::{
        APPLICATION_ADDED, APPLICATION_MOVED, APPLICATION_WITHDRAWN, INTERVIEW_CANCELLED, INTERVIEW_SCHEDULED,
        SCORECARD_SUBMITTED, STAGES_CHANGED,
    };
    pub use events::{
        APPROVED, AuditAction, AuditEntry, CANCELLED, CANDIDATE_CREATED, CANDIDATE_UPDATED, CANDIDATES_MERGED, CLOSED,
        CONSENT_RECORDED, CREATED, CV_UPLOADED, FILLED, HEADCOUNT_CHANGED, HELD, OPENED, REJECTED, RESUMED, SUBMITTED,
        TALENT_POOL_CHANGED,
    };
    pub use events::{CANDIDATE_CONVERTED, ONBOARDING_TASK_DONE};
    pub use events::{CANDIDATE_REMOVED, DATA_REQUEST_CANCELLED, DATA_REQUESTED, INTERVIEW_RESCHEDULED};
    pub use events::{
        OFFER_ACCEPTED, OFFER_APPROVED, OFFER_CREATED, OFFER_DECLINED, OFFER_EXPIRED, OFFER_NO_RESPONSE,
        OFFER_REJECTED, OFFER_SENT, OFFER_SUBMITTED, OFFER_UPDATED, OFFER_WITHDRAWN,
    };
    pub use policies::{
        Action, CONSENT_MONTHS, CONSENT_TEXT, CONSENT_VERSION, FileType, MAX_HEADCOUNT, MAX_SALARY,
        can_change_headcount, consent_covers, consent_expiry, download_name, duplicate_of, file_type, next_status,
        normalize_email, normalize_phone, numbered, prepare, validate, validate_range,
    };
    pub use policies::{
        Change, DEFAULT_STAGES, MAX_CRITERIA, MAX_INTERVIEWERS, MAX_STAGES, clock, criteria, may_change, scored,
        stage_name, standing, takes_over, visible_scores, weighted_score,
    };
    pub use policies::{
        DUE_DAYS, MAX_TEMPLATE_ITEMS, default_template, due_date, due_notice, may_complete, may_work, readiness,
        same_person, seat_free, starts_later, takes_hires, validate_template, waiting_on,
    };
    pub use policies::{
        MAX_COST, TERM_BOUND_VERSION, channel_link, channel_name, kept_until, removal_due, source_cost, valid_months,
    };
    pub use policies::{
        OfferAction, REMIND_DAYS, needs_approval, next_offer_status, offer_lapsed, reminder_due, stays_on_merge,
        validate_offer,
    };
    pub use requisition::{Details, HiringReason, NewRequisition, Reach, Requisition, RequisitionStatus, Stamp};
    pub use retention::{
        DataRequest, DataRequestKind, Held, MAX_RETENTION_MONTHS, NewDataRequest, Removal, RetentionMode,
        RetentionSettings,
    };
    pub use sourcing::{ChannelPost, NewChannelPost, NewSourceCost, SourceCost};
}

mod infrastructure {
    pub mod bell_team;
    pub mod employee_letters;
    pub mod employee_records;
    pub mod encrypted_disk;
    pub mod mappers;
    pub mod offer_signatures;
    pub mod payroll_salaries;
    pub mod postgres_candidate_repository;
    pub mod postgres_interview_repository;
    pub mod postgres_offer_repository;
    pub mod postgres_onboarding_repository;
    pub mod postgres_pipeline_repository;
    pub mod postgres_requisition_repository;
    pub mod postgres_retention_repository;
    pub mod postgres_sourcing_repository;
    pub mod records;
    pub mod seat_returns;
    pub mod tenant_journal;
}

use infrastructure::bell_team::BellTeam;
use infrastructure::employee_letters::EmployeeLetters;
use infrastructure::employee_records::EmployeeRecords;
use infrastructure::encrypted_disk::EncryptedDisk;
use infrastructure::payroll_salaries::PayrollSalaries;
use infrastructure::postgres_candidate_repository::PostgresCandidateRepository;
use infrastructure::postgres_interview_repository::PostgresInterviewRepository;
use infrastructure::postgres_offer_repository::PostgresOfferRepository;
use infrastructure::postgres_onboarding_repository::PostgresOnboardingRepository;
use infrastructure::postgres_pipeline_repository::PostgresPipelineRepository;
use infrastructure::postgres_requisition_repository::PostgresRequisitionRepository;
use infrastructure::postgres_retention_repository::PostgresRetentionRepository;
use infrastructure::postgres_sourcing_repository::PostgresSourcingRepository;
use infrastructure::tenant_journal::TenantJournal;

use crate::domains::approvals::ApprovalPorts;
use crate::domains::organization::OrganizationPorts;

pub use infrastructure::offer_signatures::OfferSignatures;
pub use infrastructure::seat_returns::SeatReturns;

pub use application::commands::{
    Becoming, CANDIDATE_FIELDS, Consenting, Converting, Drafting, Move, Outcome, Posting, Registration, Requesting,
    Rights, Spending, Templating, Upload, Writing,
};
pub use application::ports::{Journal, Letters, Ports, Staff, Team, Vault, Wages};
pub use application::services::convert_candidate;
pub use application::services::convert_candidate::{Matched, Preview};
pub use application::services::import_candidates;
pub use application::services::manage_candidates;
pub use application::services::manage_candidates::Download;
pub use application::services::manage_interviews;
pub use application::services::manage_interviews::{Looker, Rescheduling, Scheduling, Submitting};
pub use application::services::manage_offers;
pub use application::services::manage_offers::{OfferFile, Seats, Version};
pub use application::services::manage_onboarding;
pub use application::services::manage_onboarding::{
    Finishing, InviteRefusal, Listed, MAX_EVIDENCE_BYTES, Onboarding, Ready, Worker,
};
pub use application::services::manage_pipeline;
pub use application::services::manage_pipeline::{Ended, Moving, StageEdit};
pub use application::services::manage_requisitions;
pub use application::services::manage_requisitions::Refused;
pub use application::services::manage_retention;
pub use application::services::manage_retention::{Keeping, Removed};
pub use application::services::manage_sourcing;
pub use application::services::report_recruitment;
pub use application::services::report_recruitment::{Funnel, Period, Report};
pub use application::services::share_figures;

pub use domain::report;
pub use domain::repositories::{
    CandidateRepository, InterviewRepository, OfferRepository, OnboardingRepository, PipelineRepository,
    RequisitionRepository, RetentionRepository, SourcingRepository,
};
pub use domain::{
    Action, Details, HiringReason, MAX_HEADCOUNT, MAX_SALARY, NewRequisition, Reach, Requisition, RequisitionRefusal,
    RequisitionStatus, Stamp, can_change_headcount, next_status, numbered, validate, validate_range,
};
pub use domain::{
    Application, ApplicationStatus, Change, Criterion, DEFAULT_STAGES, HistoryEvent, Interview, Invite, MAX_CRITERIA,
    MAX_INTERVIEWERS, MAX_STAGES, PipelineRefusal, Score, Scorecard, Stage, StageChange, StageKind, Viewer,
    calendar_file, clock, criteria, may_change, scored, stage_name, standing, takes_over, visible_scores,
    weighted_score,
};
pub use domain::{CONSENT_MONTHS, CONSENT_TEXT, CONSENT_VERSION, Search};
pub use domain::{
    Candidate, CandidateDetails, CandidateFilter, CandidateRefusal, CandidateSource, CandidateStatus, Consent,
    ConsentMethod, ConsentTerm, Cv, Evidence, FileType, Identity, Match, NewCandidate, NewConsent, consent_covers,
    consent_expiry, download_name, duplicate_of, file_type, normalize_email, normalize_phone, prepare,
};
pub use domain::{
    ChannelPost, DataRequest, DataRequestKind, Held, MAX_COST, MAX_RETENTION_MONTHS, Moved, Removal, RetentionMode,
    RetentionRefusal, RetentionSettings, SourceCost, SourcingRefusal, TERM_BOUND_VERSION, channel_link, channel_name,
    kept_until, removal_due, source_cost, valid_months,
};
pub use domain::{
    Completion, Conversion, ConversionMode, ConversionRefusal, DUE_DAYS, EmployeeContact, MAX_TEMPLATE_ITEMS,
    NewConversion, NewTask, OnboardingRefusal, Readiness, SameAs, Task, TaskEvidence, TaskGroup, TaskKind, TaskNotice,
    TaskStatus, Template, TemplateItem, default_template, due_date, due_notice, may_complete, may_work, readiness,
    same_person, seat_free, starts_later, takes_hires, validate_template, waiting_on,
};
pub use domain::{
    NewOffer, Offer, OfferAction, OfferRefusal, OfferStamp, OfferStatus, OfferTerms, REMIND_DAYS, needs_approval,
    next_offer_status, offer_lapsed, reminder_due, stays_on_merge, validate_offer,
};

/// The tables, for tests that set rows up or look at them. The application goes through the
/// repositories.
#[cfg(test)]
pub mod records {
    pub use super::infrastructure::records::{
        AtsApplication as Application, AtsCandidate as Candidate, AtsConsent as Consent, AtsConversion as Conversion,
        AtsDataRequest as DataRequest, AtsInterview as Interview, AtsOffer as Offer,
        AtsOnboardingTask as OnboardingTask, AtsRequisition as Requisition, AtsScorecard as Scorecard,
        AtsStageChange as StageChange,
    };
}

/// The ports the use cases work through: the tenant's database and the other domains'.
pub fn ports() -> impl Ports {
    Wired {
        requisitions: PostgresRequisitionRepository,
        candidates: PostgresCandidateRepository,
        pipeline: PostgresPipelineRepository,
        interviews: PostgresInterviewRepository,
        offers: PostgresOfferRepository,
        onboarding: PostgresOnboardingRepository,
        retention: PostgresRetentionRepository,
        sourcing: PostgresSourcingRepository,
        staff: EmployeeRecords,
        wages: PayrollSalaries,
        letters: EmployeeLetters,
        team: BellTeam,
        vault: EncryptedDisk,
        journal: TenantJournal,
        approvals: crate::domains::approvals::ports(),
        organization: crate::domains::organization::ports(),
    }
}

struct Wired {
    requisitions: PostgresRequisitionRepository,
    candidates: PostgresCandidateRepository,
    pipeline: PostgresPipelineRepository,
    interviews: PostgresInterviewRepository,
    offers: PostgresOfferRepository,
    onboarding: PostgresOnboardingRepository,
    retention: PostgresRetentionRepository,
    sourcing: PostgresSourcingRepository,
    staff: EmployeeRecords,
    wages: PayrollSalaries,
    letters: EmployeeLetters,
    team: BellTeam,
    vault: EncryptedDisk,
    journal: TenantJournal,
    approvals: ApprovalPorts,
    organization: OrganizationPorts,
}

impl Ports for Wired {
    type Requisitions = PostgresRequisitionRepository;
    type Candidates = PostgresCandidateRepository;
    type Pipeline = PostgresPipelineRepository;
    type Interviews = PostgresInterviewRepository;
    type Offers = PostgresOfferRepository;
    type Onboarding = PostgresOnboardingRepository;
    type Retention = PostgresRetentionRepository;
    type Sourcing = PostgresSourcingRepository;
    type Staff = EmployeeRecords;
    type Wages = PayrollSalaries;
    type Letters = EmployeeLetters;
    type Team = BellTeam;
    type Vault = EncryptedDisk;
    type Journal = TenantJournal;

    fn requisitions(&self) -> &Self::Requisitions {
        &self.requisitions
    }

    fn candidates(&self) -> &Self::Candidates {
        &self.candidates
    }

    fn pipeline(&self) -> &Self::Pipeline {
        &self.pipeline
    }

    fn interviews(&self) -> &Self::Interviews {
        &self.interviews
    }

    fn offers(&self) -> &Self::Offers {
        &self.offers
    }

    fn onboarding(&self) -> &Self::Onboarding {
        &self.onboarding
    }

    fn retention(&self) -> &Self::Retention {
        &self.retention
    }

    fn sourcing(&self) -> &Self::Sourcing {
        &self.sourcing
    }

    fn staff(&self) -> &Self::Staff {
        &self.staff
    }

    fn wages(&self) -> &Self::Wages {
        &self.wages
    }

    fn letters(&self) -> &Self::Letters {
        &self.letters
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

    fn approvals(&self) -> &ApprovalPorts {
        &self.approvals
    }

    fn organization(&self) -> &OrganizationPorts {
        &self.organization
    }
}

#[cfg(test)]
mod tests {
    mod candidate_flow_tests;
    mod candidate_policy_tests;
    mod conversion_flow_tests;
    mod flow_tests;
    mod offer_flow_tests;
    mod offer_policy_tests;
    mod offer_signature_tests;
    mod onboarding_flow_tests;
    mod onboarding_policy_tests;
    mod pipeline_flow_tests;
    mod pipeline_policy_tests;
    mod policy_tests;
    mod reporting_flow_tests;
    mod reporting_policy_tests;
    mod repository_tests;
    mod retention_flow_tests;
    mod retention_policy_tests;
    mod service_tests;
    mod share_figures_tests;
}
