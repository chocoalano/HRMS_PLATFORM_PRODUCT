//! Stages, applications and their history in PostgreSQL. The reason given for a move is encrypted:
//! it is free text about a person.

use laravel::model::{create, update};
use laravel::time::Timestamp;

use super::records::{AtsApplication as Row, AtsStage as StageRow, AtsStageChange as ChangeRow};
use crate::domains::ats::domain::repositories::PipelineRepository;
use crate::domains::ats::domain::{
    Application, ApplicationStatus, NewApplication, NewStageChange, Stage, StageChange, StageKind,
};
use crate::shared::tenancy::TenantScope;

pub struct PostgresPipelineRepository;

fn whole(number: u32) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

async fn write(scope: TenantScope, id: u64) -> laravel::Result<Row> {
    Row::query()
        .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
        .first_or_fail()
        .await
}

impl PipelineRepository for PostgresPipelineRepository {
    async fn stages(&self, scope: TenantScope, requisition_ids: &[u64]) -> laravel::Result<Vec<Stage>> {
        if requisition_ids.is_empty() {
            return Ok(Vec::new());
        }
        let theirs = StageRow::tenant_id.eq(scope.id()) & StageRow::requisition_id.is_in(requisition_ids.to_vec());
        let rows = StageRow::query()
            .filter(theirs)
            .order_by(StageRow::requisition_id.asc())
            .order_by(StageRow::position.asc())
            .order_by(StageRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Stage::from).collect())
    }

    async fn add_stage(
        &self,
        scope: TenantScope,
        requisition_id: u64,
        name: &str,
        position: u32,
        kind: StageKind,
    ) -> laravel::Result<Stage> {
        let row = create!(StageRow {
            tenant_id: scope.id(),
            requisition_id: requisition_id,
            name: name.to_owned(),
            position: whole(position),
            kind: kind,
        })
        .await?;

        Ok(row.into())
    }

    async fn save_stage(&self, scope: TenantScope, stage: &Stage) -> laravel::Result<()> {
        let held = StageRow::tenant_id.eq(scope.id()) & StageRow::id.eq(stage.id);
        update!(StageRow::query().filter(held) {
            name: stage.name.clone(),
            position: whole(stage.position),
        })
        .await?;

        Ok(())
    }

    async fn remove_stage(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        StageRow::query()
            .filter(StageRow::tenant_id.eq(scope.id()) & StageRow::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }

    async fn application(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Application>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Application::from))
    }

    async fn applications_of_requisition(
        &self,
        scope: TenantScope,
        requisition_id: u64,
    ) -> laravel::Result<Vec<Application>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::requisition_id.eq(requisition_id))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Application::from).collect())
    }

    async fn applications_of_candidates(
        &self,
        scope: TenantScope,
        candidate_ids: &[u64],
    ) -> laravel::Result<Vec<Application>> {
        if candidate_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::candidate_id.is_in(candidate_ids.to_vec()))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Application::from).collect())
    }

    async fn applications_by_ids(&self, scope: TenantScope, ids: &[u64]) -> laravel::Result<Vec<Application>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.is_in(ids.to_vec()))
            .get()
            .await?;

        Ok(rows.into_iter().map(Application::from).collect())
    }

    async fn applications(&self, scope: TenantScope) -> laravel::Result<Vec<Application>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Application::from).collect())
    }

    async fn histories(&self, scope: TenantScope, application_ids: &[u64]) -> laravel::Result<Vec<StageChange>> {
        if application_ids.is_empty() {
            return Ok(Vec::new());
        }
        let theirs = ChangeRow::tenant_id.eq(scope.id()) & ChangeRow::application_id.is_in(application_ids.to_vec());
        let rows = ChangeRow::query()
            .filter(theirs)
            .order_by(ChangeRow::at.asc())
            .order_by(ChangeRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(StageChange::from).collect())
    }

    async fn add_application(&self, scope: TenantScope, new: NewApplication) -> laravel::Result<Application> {
        let row = create!(Row {
            tenant_id: scope.id(),
            candidate_id: new.candidate_id,
            requisition_id: new.requisition_id,
            stage_id: new.stage_id,
            status: ApplicationStatus::Active,
            version: 1,
            changed_at: new.at,
        })
        .await?;

        Ok(row.into())
    }

    async fn place(
        &self,
        scope: TenantScope,
        id: u64,
        stage_id: u64,
        status: ApplicationStatus,
        at: Timestamp,
    ) -> laravel::Result<()> {
        let mut row = write(scope, id).await?;
        let version = row.version + 1;
        update!(row {
            stage_id: stage_id,
            status: status,
            version: version,
            changed_at: at,
        })
        .await?;

        Ok(())
    }

    async fn hand_over(&self, scope: TenantScope, id: u64, candidate_id: u64) -> laravel::Result<()> {
        let mut row = write(scope, id).await?;
        let version = row.version + 1;
        update!(row {
            candidate_id: candidate_id,
            version: version,
        })
        .await?;

        Ok(())
    }

    async fn remove_application(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }

    async fn record(&self, scope: TenantScope, change: NewStageChange) -> laravel::Result<()> {
        create!(ChangeRow {
            tenant_id: scope.id(),
            application_id: change.application_id,
            event: change.event,
            from_stage_name: change.from_stage_name,
            to_stage_id: change.to_stage_id,
            to_stage_name: change.to_stage_name,
            by_sub: change.by_sub,
            reason: change.reason,
            at: change.at,
        })
        .await?;

        Ok(())
    }

    async fn history(&self, scope: TenantScope, application_id: u64) -> laravel::Result<Vec<StageChange>> {
        let theirs = ChangeRow::tenant_id.eq(scope.id()) & ChangeRow::application_id.eq(application_id);
        let rows = ChangeRow::query()
            .filter(theirs)
            .order_by(ChangeRow::at.asc())
            .order_by(ChangeRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(StageChange::from).collect())
    }

    async fn move_history(&self, scope: TenantScope, from: u64, to: u64) -> laravel::Result<()> {
        let theirs = ChangeRow::tenant_id.eq(scope.id()) & ChangeRow::application_id.eq(from);
        update!(ChangeRow::query().filter(theirs) { application_id: to }).await?;

        Ok(())
    }
}
