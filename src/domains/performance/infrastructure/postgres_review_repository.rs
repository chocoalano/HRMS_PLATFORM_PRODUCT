//! Peer proposals, review assignments and anonymous answers in PostgreSQL. Answers are encrypted.

use laravel::crypt::Encrypted;
use laravel::model::{create, update};

use super::records::{
    PerformanceAnonymousResponse as AnonymousRow, PerformancePeerProposal as ProposalRow,
    PerformanceReviewAssignment as AssignmentRow,
};
use crate::domains::performance::domain::repositories::ReviewRepository;
use crate::domains::performance::domain::{
    Answers, Assignment, NewAssignment, PeerProposal, ProposalStatus, Relation, Response,
};
use crate::shared::tenancy::TenantScope;

pub struct PostgresReviewRepository;

/// What goes into an encrypted column: the framework encrypts it as it is written.
fn written(answers: &Answers) -> laravel::Result<String> {
    Ok(serde_json::to_string(answers)?)
}

impl ReviewRepository for PostgresReviewRepository {
    async fn proposals(&self, scope: TenantScope, cycle_id: u64) -> laravel::Result<Vec<PeerProposal>> {
        let rows = ProposalRow::query()
            .filter(ProposalRow::tenant_id.eq(scope.id()) & ProposalRow::cycle_id.eq(cycle_id))
            .order_by(ProposalRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(PeerProposal::from).collect())
    }

    async fn proposal(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<PeerProposal>> {
        let row = ProposalRow::query()
            .filter(ProposalRow::tenant_id.eq(scope.id()) & ProposalRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(PeerProposal::from))
    }

    async fn add_proposal(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        subject_employee_id: u64,
        peer_employee_id: u64,
    ) -> laravel::Result<()> {
        create!(ProposalRow {
            tenant_id: scope.id(),
            cycle_id: cycle_id,
            subject_employee_id: subject_employee_id,
            peer_employee_id: peer_employee_id,
            status: ProposalStatus::Proposed,
        })
        .await?;

        Ok(())
    }

    async fn set_proposal(
        &self,
        scope: TenantScope,
        id: u64,
        status: ProposalStatus,
        decided_by_sub: &str,
    ) -> laravel::Result<()> {
        let held = ProposalRow::tenant_id.eq(scope.id()) & ProposalRow::id.eq(id);
        update!(ProposalRow::query().filter(held) {
            status: status,
            decided_by_sub: Some(decided_by_sub.to_owned()),
        })
        .await?;

        Ok(())
    }

    async fn remove_proposal(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        ProposalRow::query()
            .filter(ProposalRow::tenant_id.eq(scope.id()) & ProposalRow::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }

    async fn assignments(&self, scope: TenantScope, cycle_id: u64) -> laravel::Result<Vec<Assignment>> {
        let rows = AssignmentRow::query()
            .filter(AssignmentRow::tenant_id.eq(scope.id()) & AssignmentRow::cycle_id.eq(cycle_id))
            .order_by(AssignmentRow::id.asc())
            .get()
            .await?;

        rows.into_iter().map(Assignment::try_from).collect()
    }

    async fn assignment(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Assignment>> {
        let row = AssignmentRow::query()
            .filter(AssignmentRow::tenant_id.eq(scope.id()) & AssignmentRow::id.eq(id))
            .first()
            .await?;

        row.map(Assignment::try_from).transpose()
    }

    async fn of_reviewer(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        reviewer_employee_id: u64,
    ) -> laravel::Result<Vec<Assignment>> {
        let rows = AssignmentRow::query()
            .filter(
                AssignmentRow::tenant_id.eq(scope.id())
                    & AssignmentRow::cycle_id.eq(cycle_id)
                    & AssignmentRow::reviewer_employee_id.eq(reviewer_employee_id),
            )
            .order_by(AssignmentRow::id.asc())
            .get()
            .await?;

        rows.into_iter().map(Assignment::try_from).collect()
    }

    async fn manager_reviews(&self, scope: TenantScope, cycle_id: u64) -> laravel::Result<Vec<Assignment>> {
        let rows = AssignmentRow::query()
            .filter(
                AssignmentRow::tenant_id.eq(scope.id())
                    & AssignmentRow::cycle_id.eq(cycle_id)
                    & AssignmentRow::relation.eq(Relation::Manager),
            )
            .order_by(AssignmentRow::id.asc())
            .get()
            .await?;

        rows.into_iter().map(Assignment::try_from).collect()
    }

    async fn cycles_asking(&self, scope: TenantScope, reviewer_employee_id: u64) -> laravel::Result<Vec<u64>> {
        let mut ids: Vec<u64> = AssignmentRow::query()
            .filter(
                AssignmentRow::tenant_id.eq(scope.id()) & AssignmentRow::reviewer_employee_id.eq(reviewer_employee_id),
            )
            .pluck(AssignmentRow::cycle_id)
            .await?;
        ids.sort_unstable();
        ids.dedup();

        Ok(ids)
    }

    async fn add_assignment(&self, scope: TenantScope, cycle_id: u64, new: NewAssignment) -> laravel::Result<()> {
        create!(AssignmentRow {
            tenant_id: scope.id(),
            cycle_id: cycle_id,
            subject_employee_id: new.subject_employee_id,
            reviewer_employee_id: new.reviewer_employee_id,
            relation: new.relation,
            submitted: false,
        })
        .await?;

        Ok(())
    }

    async fn remove_assignment(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        AssignmentRow::query()
            .filter(AssignmentRow::tenant_id.eq(scope.id()) & AssignmentRow::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }

    async fn save_draft(
        &self,
        scope: TenantScope,
        assignment_id: u64,
        answers: &Answers,
        by_sub: &str,
    ) -> laravel::Result<()> {
        let held = AssignmentRow::tenant_id.eq(scope.id()) & AssignmentRow::id.eq(assignment_id);
        update!(AssignmentRow::query().filter(held) {
            answers: Some(written(answers)?),
            drafted_by_sub: Some(by_sub.to_owned()),
        })
        .await?;

        Ok(())
    }

    async fn close_assignment(
        &self,
        scope: TenantScope,
        assignment_id: u64,
        kept: Option<&Answers>,
    ) -> laravel::Result<()> {
        let held = AssignmentRow::tenant_id.eq(scope.id()) & AssignmentRow::id.eq(assignment_id);
        let kept = kept.map(written).transpose()?;
        update!(AssignmentRow::query().filter(held) {
            submitted: true,
            answers: kept,
            drafted_by_sub: None::<String>,
        })
        .await?;

        Ok(())
    }

    async fn discard_drafts(&self, scope: TenantScope, cycle_id: u64) -> laravel::Result<()> {
        let held = AssignmentRow::tenant_id.eq(scope.id())
            & AssignmentRow::cycle_id.eq(cycle_id)
            & AssignmentRow::submitted.eq(false);
        update!(AssignmentRow::query().filter(held) {
            answers: None::<Encrypted<String>>,
            drafted_by_sub: None::<String>,
        })
        .await?;

        Ok(())
    }

    async fn add_anonymous(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        subject_employee_id: u64,
        response: Response,
    ) -> laravel::Result<()> {
        let held = AnonymousRow::tenant_id.eq(scope.id())
            & AnonymousRow::cycle_id.eq(cycle_id)
            & AnonymousRow::subject_employee_id.eq(subject_employee_id);
        let mut all = self.anonymous(scope, cycle_id, subject_employee_id).await?;
        all.push(response);
        AnonymousRow::query().filter(held).delete().await?;
        // Every row is written again under a new random key, in the order of those keys: afterwards
        // no row is older than another, and none is first or last for any reason.
        let mut keyed: Vec<(String, Response)> = all
            .into_iter()
            .map(|one| (laravel::str::uuid().to_string(), one))
            .collect();
        keyed.sort_by(|left, right| left.0.cmp(&right.0));
        for (id, one) in keyed {
            create!(AnonymousRow {
                id: id,
                tenant_id: scope.id(),
                cycle_id: cycle_id,
                subject_employee_id: subject_employee_id,
                relation: one.relation,
                answers: written(&one.answers)?,
            })
            .await?;
        }

        Ok(())
    }

    async fn anonymous(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        subject_employee_id: u64,
    ) -> laravel::Result<Vec<Response>> {
        let rows = AnonymousRow::query()
            .filter(
                AnonymousRow::tenant_id.eq(scope.id())
                    & AnonymousRow::cycle_id.eq(cycle_id)
                    & AnonymousRow::subject_employee_id.eq(subject_employee_id),
            )
            .order_by(AnonymousRow::id.asc())
            .get()
            .await?;

        rows.into_iter().map(Response::try_from).collect()
    }
}
