//! Requisitions in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};

use super::records::AtsRequisition as Row;
use crate::domains::ats::domain::repositories::RequisitionRepository;
use crate::domains::ats::domain::{Details, NewRequisition, Reach, Requisition, RequisitionStatus, Stamp, numbered};
use crate::shared::tenancy::TenantScope;

pub struct PostgresRequisitionRepository;

fn whole(number: u32) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

impl RequisitionRepository for PostgresRequisitionRepository {
    async fn lock_numbering(&self, scope: TenantScope, year: i32) -> laravel::Result<()> {
        let key = format!("ats_requisition_number:{}:{year}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn lock(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let key = format!("ats_requisition:{}:{id}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn next_sequence(&self, scope: TenantScope, year: i32) -> laravel::Result<u32> {
        // Rows are never deleted, so the year's count is its highest sequence. The sequence part is
        // cut off the number to be asked for all of them.
        let prefix = numbered(year, 0).trim_end_matches('0').to_owned();
        let made = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::number.like(format!("{prefix}%")))
            .count()
            .await?;

        Ok(u32::try_from(made).unwrap_or(u32::MAX).saturating_add(1))
    }

    async fn add(&self, scope: TenantScope, new: NewRequisition) -> laravel::Result<Requisition> {
        let details = new.details;
        let row = create!(Row {
            tenant_id: scope.id(),
            number: new.number,
            title: details.title,
            department_id: details.department_id,
            position_title: details.position_title,
            headcount: whole(details.headcount),
            hired_count: 0,
            reason: details.reason,
            reason_note: details.reason_note,
            salary_min: details.salary_min,
            salary_max: details.salary_max,
            target_date: details.target_date,
            status: RequisitionStatus::Draft,
            client_key: new.client_key,
            requested_by_sub: new.requested_by_sub,
            requested_by_employee_id: new.requested_by_employee_id,
        })
        .await?;

        Ok(row.into())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Requisition>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Requisition::from))
    }

    async fn by_client_key(
        &self,
        scope: TenantScope,
        requested_by_sub: &str,
        client_key: &str,
    ) -> laravel::Result<Option<Requisition>> {
        let row = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::requested_by_sub.eq(requested_by_sub.to_owned())
                    & Row::client_key.eq(Some(client_key.to_owned())),
            )
            .first()
            .await?;

        Ok(row.map(Requisition::from))
    }

    async fn list(
        &self,
        scope: TenantScope,
        reach: &Reach,
        status: Option<RequisitionStatus>,
    ) -> laravel::Result<Vec<Requisition>> {
        let mut query = Row::query().filter(Row::tenant_id.eq(scope.id()));
        if let Reach::Own(sub) = reach {
            query = query.filter(Row::requested_by_sub.eq(sub.clone()));
        }
        if let Some(status) = status {
            query = query.filter(Row::status.eq(status));
        }
        let rows = query.order_by(Row::id.desc()).get().await?;

        Ok(rows.into_iter().map(Requisition::from).collect())
    }

    async fn update_draft(&self, scope: TenantScope, id: u64, details: &Details) -> laravel::Result<bool> {
        let held = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::status.eq(RequisitionStatus::Draft);
        let written = update!(Row::query().filter(held) {
            title: details.title.clone(),
            department_id: details.department_id,
            position_title: details.position_title.clone(),
            headcount: whole(details.headcount),
            reason: details.reason,
            reason_note: details.reason_note.clone(),
            salary_min: details.salary_min,
            salary_max: details.salary_max,
            target_date: details.target_date,
        })
        .await?;

        Ok(written > 0)
    }

    async fn transition(
        &self,
        scope: TenantScope,
        id: u64,
        from: RequisitionStatus,
        to: RequisitionStatus,
        stamp: Stamp,
    ) -> laravel::Result<bool> {
        let held = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::status.eq(from);
        let query = Row::query().filter(held);
        let written = match stamp {
            Stamp::None => update!(query { status: to }).await?,
            Stamp::Submitted { approval_request_id } => {
                update!(query {
                    status: to,
                    approval_request_id: Some(approval_request_id),
                })
                .await?
            }
            Stamp::Decided { by_sub, at, note } => {
                update!(query {
                    status: to,
                    decided_by_sub: Some(by_sub),
                    decided_at: Some(at),
                    decision_note: note,
                })
                .await?
            }
            Stamp::Opened(at) => {
                update!(query {
                    status: to,
                    opened_at: Some(at),
                })
                .await?
            }
            Stamp::Closed { at, reason } => {
                update!(query {
                    status: to,
                    closed_at: Some(at),
                    close_reason: Some(reason),
                })
                .await?
            }
        };

        Ok(written > 0)
    }

    async fn set_counts(
        &self,
        scope: TenantScope,
        id: u64,
        from: RequisitionStatus,
        headcount: u32,
        hired: u32,
        to: RequisitionStatus,
    ) -> laravel::Result<bool> {
        let held = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::status.eq(from);
        let written = update!(Row::query().filter(held) {
            headcount: whole(headcount),
            hired_count: whole(hired),
            status: to,
            filled_while_held: to == RequisitionStatus::Filled && from == RequisitionStatus::OnHold,
        })
        .await?;

        Ok(written > 0)
    }
}
