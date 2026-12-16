//! What the use cases read and write. Implementations are in the infrastructure layer.

use std::collections::HashMap;

use laravel::pagination::Paginator;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use super::{
    Application, ApplicationStatus, Candidate, CandidateDetails, CandidateFilter, CandidateStatus, Consent, Cv,
    Details, Identity, Interview, NewApplication, NewCandidate, NewConsent, NewInterview, NewOffer, NewRequisition,
    NewScorecard, NewStageChange, Offer, OfferStamp, OfferStatus, OfferTerms, Reach, Requisition, RequisitionStatus,
    Scorecard, Search, Stage, StageChange, StageKind, Stamp,
};
use crate::shared::tenancy::TenantScope;

pub trait RequisitionRepository: Send + Sync {
    /// Makes the numbering of one year take turns until the transaction ends.
    fn lock_numbering(&self, scope: TenantScope, year: i32) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Makes one requisition take turns until the transaction ends.
    fn lock(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The sequence number the next requisition of the year takes.
    fn next_sequence(&self, scope: TenantScope, year: i32) -> impl Future<Output = laravel::Result<u32>> + Send;

    fn add(&self, scope: TenantScope, new: NewRequisition)
    -> impl Future<Output = laravel::Result<Requisition>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Requisition>>> + Send;

    /// What this account's form made before, by the key it was opened with.
    fn by_client_key(
        &self,
        scope: TenantScope,
        requested_by_sub: &str,
        client_key: &str,
    ) -> impl Future<Output = laravel::Result<Option<Requisition>>> + Send;

    /// The newest first.
    fn list(
        &self,
        scope: TenantScope,
        reach: &Reach,
        status: Option<RequisitionStatus>,
    ) -> impl Future<Output = laravel::Result<Vec<Requisition>>> + Send;

    /// Rewrites what is asked for, while it is still a draft. `false` when it is not one.
    fn update_draft(
        &self,
        scope: TenantScope,
        id: u64,
        details: &Details,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Moves it from `from` to `to`. `false` when it was no longer at `from`.
    fn transition(
        &self,
        scope: TenantScope,
        id: u64,
        from: RequisitionStatus,
        to: RequisitionStatus,
        stamp: Stamp,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Sets how many are asked for and how many were hired, and the status that follows, while it is
    /// still at `from`.
    fn set_counts(
        &self,
        scope: TenantScope,
        id: u64,
        from: RequisitionStatus,
        headcount: u32,
        hired: u32,
        to: RequisitionStatus,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;
}

pub trait CandidateRepository: Send + Sync {
    /// Makes the writers of one tenant's candidates take turns until the transaction ends, so that
    /// looking for a duplicate and keeping a record cannot interleave.
    fn lock(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<()>> + Send;

    fn add(&self, scope: TenantScope, new: NewCandidate) -> impl Future<Output = laravel::Result<Candidate>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Candidate>>> + Send;

    /// What this account's form made before, by the key it was opened with.
    fn by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> impl Future<Output = laravel::Result<Option<Candidate>>> + Send;

    /// Every record that still holds a person and shares an email, a phone number or a birth date
    /// with one of `identities`, the oldest first. Who is the same person is the rules' to say.
    fn sharing(
        &self,
        scope: TenantScope,
        identities: &[Identity],
    ) -> impl Future<Output = laravel::Result<Vec<Candidate>>> + Send;

    /// The records that still hold a person, the newest first. An email or phone in `search` matches
    /// only as a whole; its text matches any part of a name.
    fn search(
        &self,
        scope: TenantScope,
        filter: &CandidateFilter,
        search: Option<&Search>,
        per_page: u64,
        page: Option<u64>,
    ) -> impl Future<Output = laravel::Result<Paginator<Candidate>>> + Send;

    fn save_details(
        &self,
        scope: TenantScope,
        id: u64,
        details: &CandidateDetails,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn set_cv(&self, scope: TenantScope, id: u64, cv: Option<&Cv>) -> impl Future<Output = laravel::Result<()>> + Send;

    fn set_talent_pool(
        &self,
        scope: TenantScope,
        id: u64,
        on: bool,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The records among `ids`, in no particular order.
    fn by_ids(&self, scope: TenantScope, ids: &[u64]) -> impl Future<Output = laravel::Result<Vec<Candidate>>> + Send;

    /// Sets where the candidate stands, and since when they have not been considered.
    fn set_standing(
        &self,
        scope: TenantScope,
        id: u64,
        status: CandidateStatus,
        closed_on: Option<Date>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Leaves nothing of the person in the record, which now only points at `into`. Records folded
    /// into it before point there too.
    fn empty_into(&self, scope: TenantScope, id: u64, into: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    fn add_consent(
        &self,
        scope: TenantScope,
        candidate_id: u64,
        new: NewConsent,
    ) -> impl Future<Output = laravel::Result<Consent>> + Send;

    /// The consents of these candidates, the newest first.
    fn consents(
        &self,
        scope: TenantScope,
        candidate_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<Consent>>> + Send;

    fn move_consents(&self, scope: TenantScope, from: u64, to: u64)
    -> impl Future<Output = laravel::Result<()>> + Send;

    /// The names of the accounts that recorded something, by their platform id.
    fn account_names(&self, subs: &[String]) -> impl Future<Output = laravel::Result<HashMap<String, String>>> + Send;
}

/// The stages of each requisition, the applications on them and their history.
pub trait PipelineRepository: Send + Sync {
    /// The stages of these requisitions, each requisition's in their order.
    fn stages(
        &self,
        scope: TenantScope,
        requisition_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<Stage>>> + Send;

    fn add_stage(
        &self,
        scope: TenantScope,
        requisition_id: u64,
        name: &str,
        position: u32,
        kind: StageKind,
    ) -> impl Future<Output = laravel::Result<Stage>> + Send;

    fn save_stage(&self, scope: TenantScope, stage: &Stage) -> impl Future<Output = laravel::Result<()>> + Send;

    fn remove_stage(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    fn application(
        &self,
        scope: TenantScope,
        id: u64,
    ) -> impl Future<Output = laravel::Result<Option<Application>>> + Send;

    /// Oldest first.
    fn applications_of_requisition(
        &self,
        scope: TenantScope,
        requisition_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Application>>> + Send;

    fn applications_of_candidates(
        &self,
        scope: TenantScope,
        candidate_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<Application>>> + Send;

    fn applications_by_ids(
        &self,
        scope: TenantScope,
        ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<Application>>> + Send;

    fn add_application(
        &self,
        scope: TenantScope,
        new: NewApplication,
    ) -> impl Future<Output = laravel::Result<Application>> + Send;

    /// Puts it on a stage with a status, as of `at`, and raises its version.
    fn place(
        &self,
        scope: TenantScope,
        id: u64,
        stage_id: u64,
        status: ApplicationStatus,
        at: Timestamp,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Gives an application to another candidate record, raising its version.
    fn hand_over(
        &self,
        scope: TenantScope,
        id: u64,
        candidate_id: u64,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn remove_application(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    fn record(&self, scope: TenantScope, change: NewStageChange) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Oldest first.
    fn history(
        &self,
        scope: TenantScope,
        application_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<StageChange>>> + Send;

    fn move_history(&self, scope: TenantScope, from: u64, to: u64) -> impl Future<Output = laravel::Result<()>> + Send;
}

pub trait InterviewRepository: Send + Sync {
    /// The interview with its interviewers.
    fn add(&self, scope: TenantScope, new: NewInterview) -> impl Future<Output = laravel::Result<Interview>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Interview>>> + Send;

    /// What this account's form made before, by the key it was opened with.
    fn by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> impl Future<Output = laravel::Result<Option<Interview>>> + Send;

    /// The interviews of these applications, called off ones too, the earliest first.
    fn of_applications(
        &self,
        scope: TenantScope,
        application_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<Interview>>> + Send;

    /// The interviews this employee is on that were not called off, the earliest first.
    fn of_interviewer(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Interview>>> + Send;

    fn call_off(&self, scope: TenantScope, id: u64, at: Timestamp) -> impl Future<Output = laravel::Result<()>> + Send;

    fn scorecards(
        &self,
        scope: TenantScope,
        application_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<Scorecard>>> + Send;

    fn add_scorecard(&self, scope: TenantScope, new: NewScorecard) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Moves the interviews and scorecards of one application to another.
    fn move_to(&self, scope: TenantScope, from: u64, to: u64) -> impl Future<Output = laravel::Result<()>> + Send;
}

pub trait OfferRepository: Send + Sync {
    fn add(&self, scope: TenantScope, new: NewOffer) -> impl Future<Output = laravel::Result<Offer>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Offer>>> + Send;

    /// What this account's form made before, by the key it was opened with.
    fn by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> impl Future<Output = laravel::Result<Option<Offer>>> + Send;

    /// The offers of these applications, ended ones too, the oldest first.
    fn of_applications(
        &self,
        scope: TenantScope,
        application_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<Offer>>> + Send;

    /// Every offer that waits for the candidate's answer.
    fn sent(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Offer>>> + Send;

    /// Rewrites what a draft offers.
    fn save_terms(
        &self,
        scope: TenantScope,
        id: u64,
        terms: &OfferTerms,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Moves it from `from` to `to`. `false` when it was no longer at `from`.
    fn transition(
        &self,
        scope: TenantScope,
        id: u64,
        from: OfferStatus,
        to: OfferStatus,
        stamp: OfferStamp,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn set_reminded(&self, scope: TenantScope, id: u64, on: Date) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Gives an offer to another application, under another version there.
    fn reassign(
        &self,
        scope: TenantScope,
        id: u64,
        application_id: u64,
        version: u32,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}
