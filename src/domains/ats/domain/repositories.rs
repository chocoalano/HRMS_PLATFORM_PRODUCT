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
use super::{ChannelPost, DataRequest, NewChannelPost, NewDataRequest, NewSourceCost, RetentionSettings, SourceCost};
use super::{Completion, Conversion, Moved, NewConversion, NewTask, Task, TaskNotice, Template};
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

    /// Writes the CV, and notes that the record holds files again.
    fn set_cv(&self, scope: TenantScope, id: u64, cv: Option<&Cv>) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The same of the CV without contacts.
    fn set_shared_cv(
        &self,
        scope: TenantScope,
        id: u64,
        cv: Option<&Cv>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Every record that still holds a person, the oldest first.
    fn holding(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Candidate>>> + Send;

    /// Leaves a hired candidate's record with a name, a source and dates: the employee record holds
    /// their contacts now. Their files stay until their time is over.
    fn strip(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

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

    /// Every application of the company, for its reports.
    fn applications(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Application>>> + Send;

    /// The history of these applications, each one's oldest first.
    fn histories(
        &self,
        scope: TenantScope,
        application_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<StageChange>>> + Send;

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

    /// Puts the interview where it is now, under the next revision, and forgets who was reminded to
    /// score it.
    fn reschedule(
        &self,
        scope: TenantScope,
        id: u64,
        moved: &Moved,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The interviews not called off that ended before `before`, each with the employees who were
    /// not yet reminded to score.
    fn unreminded(
        &self,
        scope: TenantScope,
        before: Timestamp,
    ) -> impl Future<Output = laravel::Result<Vec<(Interview, Vec<u64>)>>> + Send;

    fn reminded(
        &self,
        scope: TenantScope,
        interview_id: u64,
        employee_id: u64,
        on: Date,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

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

    /// The offer a signature provider knows by this reference.
    fn by_reference(
        &self,
        scope: TenantScope,
        reference: &str,
    ) -> impl Future<Output = laravel::Result<Option<Offer>>> + Send;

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

/// The conversions, the templates and the tasks of onboarding.
pub trait OnboardingRepository: Send + Sync {
    fn add_conversion(
        &self,
        scope: TenantScope,
        new: NewConversion,
    ) -> impl Future<Output = laravel::Result<Conversion>> + Send;

    fn conversion(
        &self,
        scope: TenantScope,
        id: u64,
    ) -> impl Future<Output = laravel::Result<Option<Conversion>>> + Send;

    /// What an application became.
    fn conversion_of(
        &self,
        scope: TenantScope,
        application_id: u64,
    ) -> impl Future<Output = laravel::Result<Option<Conversion>>> + Send;

    /// Every one, the latest first day first.
    fn conversions(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Conversion>>> + Send;

    /// The one that last made or linked this employee record.
    fn latest_conversion_of(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Option<Conversion>>> + Send;

    /// Marks its seat as given back. `false` when it already was.
    fn give_seat_back(
        &self,
        scope: TenantScope,
        conversion_id: u64,
        at: Timestamp,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// The applications of a requisition whose hire never started: they claim no seat any more.
    fn seats_given_back(
        &self,
        scope: TenantScope,
        requisition_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<u64>>> + Send;

    /// The saved templates with their lines, by name.
    fn templates(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Template>>> + Send;

    /// Adds it, or rewrites the one with its id, and returns that id. `None` when there is none with
    /// the id.
    fn save_template(
        &self,
        scope: TenantScope,
        template: &Template,
    ) -> impl Future<Output = laravel::Result<Option<u64>>> + Send;

    /// `false` when there is no such template.
    fn remove_template(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Writes the tasks of one conversion, their places turned into the ids they were given.
    fn add_tasks(
        &self,
        scope: TenantScope,
        new: Vec<NewTask>,
    ) -> impl Future<Output = laravel::Result<Vec<Task>>> + Send;

    fn task(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Task>>> + Send;

    /// The tasks of these conversions, each conversion's in its order.
    fn tasks_of(
        &self,
        scope: TenantScope,
        conversion_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<Task>>> + Send;

    /// The tasks an employee was given, and those that are theirs to do as the new one, the one due
    /// first first.
    fn tasks_for(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Task>>> + Send;

    /// Every task not yet done.
    fn open_tasks(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Task>>> + Send;

    /// Gives an open task to this owner, forgetting what the one before was told of it. `false`
    /// when it was done already.
    fn assign(
        &self,
        scope: TenantScope,
        id: u64,
        owner_employee_id: Option<u64>,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Marks an open task done. `false` when it was done already.
    fn complete(
        &self,
        scope: TenantScope,
        id: u64,
        completion: Completion,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Remembers what was said of a task, so that it is said once.
    fn noticed(
        &self,
        scope: TenantScope,
        id: u64,
        notice: TaskNotice,
        on: Date,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// How long records are kept, what candidates asked to have removed, and the removing.
pub trait RetentionRepository: Send + Sync {
    /// The company's own, when it has said.
    fn settings(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Option<RetentionSettings>>> + Send;

    fn save_settings(
        &self,
        scope: TenantScope,
        settings: RetentionSettings,
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn add_request(
        &self,
        scope: TenantScope,
        new: NewDataRequest,
    ) -> impl Future<Output = laravel::Result<DataRequest>> + Send;

    /// The requests of one candidate, the newest first.
    fn requests_of(
        &self,
        scope: TenantScope,
        candidate_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<DataRequest>>> + Send;

    /// Every request still waiting, the oldest first.
    fn waiting_requests(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<DataRequest>>> + Send;

    /// Takes a waiting request back. Its consents count again when `restore` says so.
    fn cancel_request(
        &self,
        scope: TenantScope,
        id: u64,
        restore: bool,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Marks every waiting request of the candidate carried out.
    fn fulfil_requests(
        &self,
        scope: TenantScope,
        candidate_id: u64,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Hands the requests of one record to another, as a merge does with their consents.
    fn move_requests(&self, scope: TenantScope, from: u64, to: u64)
    -> impl Future<Output = laravel::Result<()>> + Send;

    /// Takes back every consent of the candidate for this request.
    fn withdraw_consents(
        &self,
        scope: TenantScope,
        candidate_id: u64,
        request_id: u64,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Clears the free text written about these applications: reasons, interview places and notes,
    /// scorecard notes, offer letters and answers. The rows, their dates and their counts stay.
    fn forget_text(
        &self,
        scope: TenantScope,
        application_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Points the record at no file, its consents at no evidence, and notes the day.
    fn forget_files(
        &self,
        scope: TenantScope,
        candidate_id: u64,
        on: Date,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Leaves nothing of the person in the record.
    fn anonymize(&self, scope: TenantScope, candidate_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Removes the record, what was folded into it, its consents and everything about its
    /// applications.
    fn delete(&self, scope: TenantScope, candidate_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Where requisitions were published, and what sources cost.
pub trait SourcingRepository: Send + Sync {
    /// The newest first.
    fn posts(
        &self,
        scope: TenantScope,
        requisition_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<ChannelPost>>> + Send;

    /// The new row's id; none when the form was sent before, by its key.
    fn add_post(
        &self,
        scope: TenantScope,
        new: NewChannelPost,
    ) -> impl Future<Output = laravel::Result<Option<u64>>> + Send;

    /// `false` when the requisition has no such publication.
    fn remove_post(
        &self,
        scope: TenantScope,
        requisition_id: u64,
        id: u64,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// The newest first.
    fn costs(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<SourceCost>>> + Send;

    fn add_cost(
        &self,
        scope: TenantScope,
        new: NewSourceCost,
    ) -> impl Future<Output = laravel::Result<Option<u64>>> + Send;

    fn remove_cost(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;
}
