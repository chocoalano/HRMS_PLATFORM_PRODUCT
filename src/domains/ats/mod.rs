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
        pub mod import_candidates;
        pub mod manage_candidates;
        pub mod manage_interviews;
        pub mod manage_offers;
        pub mod manage_pipeline;
        pub mod manage_requisitions;
    }
}

mod domain {
    mod calendar;
    mod candidate;
    pub mod errors;
    mod events;
    mod interview;
    mod offer;
    mod pipeline;
    pub mod policies;
    pub mod repositories;
    mod requisition;

    pub use calendar::{Invite, calendar_file};
    pub use interview::{Criterion, Interview, NewInterview, NewScorecard, Score, Scorecard, Viewer};
    pub use offer::{NewOffer, Offer, OfferStamp, OfferStatus, OfferTerms};
    pub use pipeline::{
        Application, ApplicationStatus, HistoryEvent, NewApplication, NewStageChange, Stage, StageChange, StageKind,
    };

    pub use candidate::{
        Candidate, CandidateDetails, CandidateFilter, CandidateSource, CandidateStatus, Consent, ConsentMethod,
        ConsentTerm, Cv, Evidence, Identity, Match, NewCandidate, NewConsent, Search,
    };
    pub use errors::{CandidateRefusal, OfferRefusal, PipelineRefusal, RequisitionRefusal};
    pub use events::{
        APPLICATION_ADDED, APPLICATION_MOVED, APPLICATION_WITHDRAWN, INTERVIEW_CANCELLED, INTERVIEW_SCHEDULED,
        SCORECARD_SUBMITTED, STAGES_CHANGED,
    };
    pub use events::{
        APPROVED, AuditAction, AuditEntry, CANCELLED, CANDIDATE_CREATED, CANDIDATE_UPDATED, CANDIDATES_MERGED, CLOSED,
        CONSENT_RECORDED, CREATED, CV_UPLOADED, FILLED, HEADCOUNT_CHANGED, HELD, OPENED, REJECTED, RESUMED, SUBMITTED,
        TALENT_POOL_CHANGED,
    };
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
        OfferAction, REMIND_DAYS, needs_approval, next_offer_status, offer_lapsed, reminder_due, stays_on_merge,
        validate_offer,
    };
    pub use requisition::{Details, HiringReason, NewRequisition, Reach, Requisition, RequisitionStatus, Stamp};
}

mod infrastructure {
    pub mod bell_team;
    pub mod employee_letters;
    pub mod encrypted_disk;
    pub mod mappers;
    pub mod postgres_candidate_repository;
    pub mod postgres_interview_repository;
    pub mod postgres_offer_repository;
    pub mod postgres_pipeline_repository;
    pub mod postgres_requisition_repository;
    pub mod records;
    pub mod tenant_journal;
}

use infrastructure::bell_team::BellTeam;
use infrastructure::employee_letters::EmployeeLetters;
use infrastructure::encrypted_disk::EncryptedDisk;
use infrastructure::postgres_candidate_repository::PostgresCandidateRepository;
use infrastructure::postgres_interview_repository::PostgresInterviewRepository;
use infrastructure::postgres_offer_repository::PostgresOfferRepository;
use infrastructure::postgres_pipeline_repository::PostgresPipelineRepository;
use infrastructure::postgres_requisition_repository::PostgresRequisitionRepository;
use infrastructure::tenant_journal::TenantJournal;

use crate::domains::approvals::ApprovalPorts;
use crate::domains::organization::OrganizationPorts;

pub use application::commands::{CANDIDATE_FIELDS, Consenting, Drafting, Move, Outcome, Registration, Upload, Writing};
pub use application::ports::{Journal, Letters, Ports, Team, Vault};
pub use application::services::import_candidates;
pub use application::services::manage_candidates;
pub use application::services::manage_candidates::Download;
pub use application::services::manage_interviews;
pub use application::services::manage_interviews::{Looker, Scheduling, Submitting};
pub use application::services::manage_offers;
pub use application::services::manage_offers::{OfferFile, Seats, Version};
pub use application::services::manage_pipeline;
pub use application::services::manage_pipeline::{Moving, StageEdit};
pub use application::services::manage_requisitions;
pub use application::services::manage_requisitions::Refused;

pub use domain::repositories::{
    CandidateRepository, InterviewRepository, OfferRepository, PipelineRepository, RequisitionRepository,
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
    NewOffer, Offer, OfferAction, OfferRefusal, OfferStamp, OfferStatus, OfferTerms, REMIND_DAYS, needs_approval,
    next_offer_status, offer_lapsed, reminder_due, stays_on_merge, validate_offer,
};

/// The ports the use cases work through: the tenant's database and the other domains'.
pub fn ports() -> impl Ports {
    Wired {
        requisitions: PostgresRequisitionRepository,
        candidates: PostgresCandidateRepository,
        pipeline: PostgresPipelineRepository,
        interviews: PostgresInterviewRepository,
        offers: PostgresOfferRepository,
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
    mod flow_tests;
    mod offer_flow_tests;
    mod offer_policy_tests;
    mod pipeline_flow_tests;
    mod pipeline_policy_tests;
    mod policy_tests;
    mod repository_tests;
    mod service_tests;
}
