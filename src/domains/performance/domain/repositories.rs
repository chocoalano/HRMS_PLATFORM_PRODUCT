//! What the use cases read and write. Implementations are in the infrastructure layer.

use laravel::time::civil::Date;

use super::{
    ActionItem, ActionStatus, Answers, Assignment, Calibration, Checkin, CommitteeMember, Competency,
    CompetencyDetails, Cycle, CycleCompetency, CycleDetails, CycleStatus, Decimal, Feedback, Goal, GoalDetails, Level,
    Meeting, MeetingContent, MeetingStatus, NewActionItem, NewAssignment, NewCalibration, NewCheckin, NewFeedback,
    NewGoal, NewMeeting, NewParticipant, NewPlanReview, NewResult, Participant, PeerProposal, PlanReview, PlanState,
    ProposalStatus, Response, ResultRecord,
};
use crate::shared::tenancy::TenantScope;

pub trait CycleRepository: Send + Sync {
    /// Makes changes to one cycle and who takes part take turns until the transaction ends.
    fn lock(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    fn add(
        &self,
        scope: TenantScope,
        details: &CycleDetails,
        created_by_sub: &str,
        client_key: Option<&str>,
    ) -> impl Future<Output = laravel::Result<Cycle>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Cycle>>> + Send;

    /// The newest first.
    fn list(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Cycle>>> + Send;

    fn by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> impl Future<Output = laravel::Result<Option<Cycle>>> + Send;

    fn update(
        &self,
        scope: TenantScope,
        id: u64,
        details: &CycleDetails,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Moves it from `from` to `to`, noting the day. `false` when it was no longer at `from`.
    fn transition(
        &self,
        scope: TenantScope,
        id: u64,
        from: CycleStatus,
        to: CycleStatus,
        on: Date,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// The cycle with everything under it. Only a draft is ever removed.
    fn remove(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// By id.
    fn participants(
        &self,
        scope: TenantScope,
        cycle_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Participant>>> + Send;

    fn participant(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Option<Participant>>> + Send;

    /// Every cycle's participation of one employee.
    fn participations(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Participant>>> + Send;

    /// The cycles in which someone has this employee as their manager.
    fn cycles_managed_by(
        &self,
        scope: TenantScope,
        manager_employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<u64>>> + Send;

    fn add_participant(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        new: NewParticipant,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn remove_participant(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    fn set_manager(
        &self,
        scope: TenantScope,
        participant_id: u64,
        manager_employee_id: Option<u64>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Keeps that someone was asked to review this person when reviews opened.
    fn mark_asked_at_opening(
        &self,
        scope: TenantScope,
        participant_id: u64,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn set_plan(
        &self,
        scope: TenantScope,
        participant_id: u64,
        plan: &PlanState,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn set_potential(
        &self,
        scope: TenantScope,
        participant_id: u64,
        potential: Option<Level>,
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn competencies(
        &self,
        scope: TenantScope,
        cycle_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<CycleCompetency>>> + Send;

    fn replace_competencies(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        chosen: &[CycleCompetency],
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

pub trait CompetencyRepository: Send + Sync {
    /// Those not archived, and the archived ones after them, by name.
    fn all(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Competency>>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Competency>>> + Send;

    fn add(
        &self,
        scope: TenantScope,
        details: &CompetencyDetails,
        created_by_sub: &str,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn update(
        &self,
        scope: TenantScope,
        id: u64,
        details: &CompetencyDetails,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn archive(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;
}

pub trait GoalRepository: Send + Sync {
    /// Every goal of the cycle with its measures, in the order they were written.
    fn of_cycle(&self, scope: TenantScope, cycle_id: u64) -> impl Future<Output = laravel::Result<Vec<Goal>>> + Send;

    /// The company and department goals of the cycle.
    fn shared(&self, scope: TenantScope, cycle_id: u64) -> impl Future<Output = laravel::Result<Vec<Goal>>> + Send;

    fn of_employee(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Goal>>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Goal>>> + Send;

    fn by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> impl Future<Output = laravel::Result<Option<u64>>> + Send;

    fn add(&self, scope: TenantScope, new: NewGoal) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Rewrites the goal. A measure named by its id keeps what was recorded for it.
    fn update(
        &self,
        scope: TenantScope,
        id: u64,
        details: &GoalDetails,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The goal and its measures; goals under it lose their parent.
    fn remove(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Sets what a measure stands at.
    fn record(
        &self,
        scope: TenantScope,
        measure_id: u64,
        actual: super::Decimal,
        on: Date,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn add_review(&self, scope: TenantScope, review: NewPlanReview)
    -> impl Future<Output = laravel::Result<()>> + Send;

    /// The newest first.
    fn reviews(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<PlanReview>>> + Send;
}

pub trait CheckinRepository: Send + Sync {
    fn add(&self, scope: TenantScope, new: NewCheckin) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Checkin>>> + Send;

    fn by_client_key(
        &self,
        scope: TenantScope,
        author_sub: &str,
        client_key: &str,
    ) -> impl Future<Output = laravel::Result<Option<u64>>> + Send;

    /// The check-ins of these goals, the newest first.
    fn of_goals(
        &self,
        scope: TenantScope,
        goal_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<Checkin>>> + Send;
}

pub trait ReviewRepository: Send + Sync {
    /// The cycle's peer proposals, in the order they were made.
    fn proposals(
        &self,
        scope: TenantScope,
        cycle_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<PeerProposal>>> + Send;

    fn proposal(
        &self,
        scope: TenantScope,
        id: u64,
    ) -> impl Future<Output = laravel::Result<Option<PeerProposal>>> + Send;

    fn add_proposal(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        subject_employee_id: u64,
        peer_employee_id: u64,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn set_proposal(
        &self,
        scope: TenantScope,
        id: u64,
        status: ProposalStatus,
        decided_by_sub: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn remove_proposal(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The cycle's assignments, by id.
    fn assignments(
        &self,
        scope: TenantScope,
        cycle_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Assignment>>> + Send;

    fn assignment(
        &self,
        scope: TenantScope,
        id: u64,
    ) -> impl Future<Output = laravel::Result<Option<Assignment>>> + Send;

    /// What one person is asked to review in the cycle, by id.
    fn of_reviewer(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        reviewer_employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Assignment>>> + Send;

    /// The cycle's manager reviews, by id.
    fn manager_reviews(
        &self,
        scope: TenantScope,
        cycle_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Assignment>>> + Send;

    /// The cycles in which this person is asked to review anyone, by id.
    fn cycles_asking(
        &self,
        scope: TenantScope,
        reviewer_employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<u64>>> + Send;

    fn add_assignment(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        new: NewAssignment,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn remove_assignment(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    fn save_draft(
        &self,
        scope: TenantScope,
        assignment_id: u64,
        answers: &Answers,
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Marks it sent, keeping `kept` with it: `None` when the answers were moved away.
    fn close_assignment(
        &self,
        scope: TenantScope,
        assignment_id: u64,
        kept: Option<&Answers>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Empties the drafts that were never sent.
    fn discard_drafts(&self, scope: TenantScope, cycle_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Keeps what a peer or subordinate sent about someone, so that neither the order of the rows
    /// nor anything on them says which was the newest.
    fn add_anonymous(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        subject_employee_id: u64,
        response: Response,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// What peers and subordinates sent about someone, in no order that means anything.
    fn anonymous(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        subject_employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Response>>> + Send;
}

pub trait MeetingRepository: Send + Sync {
    /// Makes writes of one account, or about one meeting, take turns until the transaction ends.
    fn lock(&self, scope: TenantScope, subject: &str) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Those the employee is one of the two in, the newest day first.
    fn of_person(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Meeting>>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Meeting>>> + Send;

    fn by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> impl Future<Output = laravel::Result<Option<u64>>> + Send;

    fn add(&self, scope: TenantScope, new: NewMeeting) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Writes the content if it is still at `revision`. `false` when someone wrote in between.
    fn update(
        &self,
        scope: TenantScope,
        id: u64,
        revision: u32,
        content: &MeetingContent,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn set_status(
        &self,
        scope: TenantScope,
        id: u64,
        status: MeetingStatus,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// What this account wrote for itself about the meeting.
    fn private_note(
        &self,
        scope: TenantScope,
        meeting_id: u64,
        author_sub: &str,
    ) -> impl Future<Output = laravel::Result<Option<String>>> + Send;

    /// Keeps the account's note, or removes it when empty.
    fn save_private_note(
        &self,
        scope: TenantScope,
        meeting_id: u64,
        author_sub: &str,
        body: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The action items of these meetings, the earliest due first.
    fn action_items(
        &self,
        scope: TenantScope,
        meeting_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<ActionItem>>> + Send;

    fn action_item(
        &self,
        scope: TenantScope,
        id: u64,
    ) -> impl Future<Output = laravel::Result<Option<ActionItem>>> + Send;

    /// Every action item of the tenant, or only the open ones.
    fn all_action_items(
        &self,
        scope: TenantScope,
        open_only: bool,
    ) -> impl Future<Output = laravel::Result<Vec<ActionItem>>> + Send;

    fn action_by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> impl Future<Output = laravel::Result<Option<u64>>> + Send;

    fn add_action_item(
        &self,
        scope: TenantScope,
        new: NewActionItem,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn update_action_item(
        &self,
        scope: TenantScope,
        id: u64,
        owner_employee_id: u64,
        title: &str,
        due_on: Date,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn set_action_status(
        &self,
        scope: TenantScope,
        id: u64,
        status: ActionStatus,
        done_on: Option<Date>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

pub trait FeedbackRepository: Send + Sync {
    /// Makes what one account writes take turns until the transaction ends.
    fn lock(&self, scope: TenantScope, author_sub: &str) -> impl Future<Output = laravel::Result<()>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Feedback>>> + Send;

    fn by_client_key(
        &self,
        scope: TenantScope,
        author_sub: &str,
        client_key: &str,
    ) -> impl Future<Output = laravel::Result<Option<u64>>> + Send;

    fn add(&self, scope: TenantScope, new: NewFeedback) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn remove(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// What was written for this account about this employee, the newest first, older than `before`.
    fn received(
        &self,
        scope: TenantScope,
        employee_id: u64,
        sub: &str,
        before: Option<u64>,
        limit: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Feedback>>> + Send;

    fn sent(
        &self,
        scope: TenantScope,
        author_sub: &str,
        before: Option<u64>,
        limit: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Feedback>>> + Send;

    /// Those of the class "recipient and manager" about any of these employees.
    fn shared_with_managers(
        &self,
        scope: TenantScope,
        recipient_ids: &[u64],
        before: Option<u64>,
        limit: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Feedback>>> + Send;

    /// The kudos wall.
    fn public(
        &self,
        scope: TenantScope,
        before: Option<u64>,
        limit: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Feedback>>> + Send;
}

pub trait ResultRepository: Send + Sync {
    /// The committee of a cycle, in the order appointed.
    fn committee(
        &self,
        scope: TenantScope,
        cycle_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<CommitteeMember>>> + Send;

    /// Every committee the employee is on.
    fn committees_of(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<CommitteeMember>>> + Send;

    /// Appoints, or rewrites what an appointed member covers.
    fn save_member(
        &self,
        scope: TenantScope,
        member: &CommitteeMember,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn remove_member(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// By id.
    fn results(
        &self,
        scope: TenantScope,
        cycle_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<ResultRecord>>> + Send;

    fn result(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Option<ResultRecord>>> + Send;

    fn add_result(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        new: NewResult,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The committee's figures. Nothing else of a result changes.
    fn calibrate(
        &self,
        scope: TenantScope,
        id: u64,
        score: Option<Decimal>,
        potential: Option<Level>,
        revision: u32,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn publish(
        &self,
        scope: TenantScope,
        id: u64,
        box_number: Option<u8>,
        on: Date,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn acknowledge(
        &self,
        scope: TenantScope,
        id: u64,
        on: Date,
        response: Option<&str>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn add_calibration(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        new: NewCalibration,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The changes made to one person's result, the newest first.
    fn calibrations(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Calibration>>> + Send;
}
