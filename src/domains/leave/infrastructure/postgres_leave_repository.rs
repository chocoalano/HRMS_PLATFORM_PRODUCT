//! Leave types, balances and requests in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::{CollectiveLeaveDay, LeaveLedger, LeaveRequest as RequestRow, LeaveType as TypeRow};
use crate::domains::leave::domain::repositories::LeaveRepository;
use crate::domains::leave::domain::{CollectiveDay, LeaveRequest, LeaveStatus, LeaveType, LedgerEntry, TypeDetails};
use crate::shared::tenancy::TenantScope;

pub struct PostgresLeaveRepository;

impl LeaveRepository for PostgresLeaveRepository {
    async fn lock(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<()> {
        let key = format!("leave:{}:{employee_id}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn types(&self, scope: TenantScope) -> laravel::Result<Vec<LeaveType>> {
        let rows = TypeRow::query()
            .filter(TypeRow::tenant_id.eq(scope.id()))
            .order_by(TypeRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(LeaveType::from).collect())
    }

    async fn add_type(&self, scope: TenantScope, details: &TypeDetails) -> laravel::Result<LeaveType> {
        let details = details.clone();
        let row = create!(TypeRow {
            tenant_id: scope.id(),
            name: details.name,
            paid: details.paid,
            has_balance: details.has_balance,
            half_day: details.half_day,
            max_days: details.max_days.map(i32::from),
            default_days: i32::from(details.default_days),
            accrual: details.accrual,
            accrues_from: details.accrues_from,
            carry_max: details.carry_max.map(i32::from),
            carry_expiry_month: details.carry_expiry_month.map(i32::from),
            carry_since: details.carry_since,
            min_service_months: i32::from(details.min_service_months),
            needs_attachment: details.needs_attachment,
            employment_types: details.employment_types.join(","),
        })
        .await?;

        Ok(row.into())
    }

    async fn update_type(&self, scope: TenantScope, id: u64, details: &TypeDetails) -> laravel::Result<()> {
        let details = details.clone();
        update!(TypeRow::query().filter(TypeRow::tenant_id.eq(scope.id()) & TypeRow::id.eq(id)) {
            name: details.name,
            paid: details.paid,
            has_balance: details.has_balance,
            half_day: details.half_day,
            max_days: details.max_days.map(i32::from),
            default_days: i32::from(details.default_days),
            accrual: details.accrual,
            accrues_from: details.accrues_from,
            carry_max: details.carry_max.map(i32::from),
            carry_expiry_month: details.carry_expiry_month.map(i32::from),
            carry_since: details.carry_since,
            min_service_months: i32::from(details.min_service_months),
            needs_attachment: details.needs_attachment,
            employment_types: details.employment_types.join(","),
        })
        .await?;

        Ok(())
    }

    async fn archive_type(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let live = TypeRow::tenant_id.eq(scope.id()) & TypeRow::id.eq(id) & TypeRow::archived_at.is_null();
        update!(TypeRow::query().filter(live) {
            archived_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }

    async fn ledger(&self, scope: TenantScope, employee_id: Option<u64>) -> laravel::Result<Vec<LedgerEntry>> {
        let mut rows = LeaveLedger::query().filter(LeaveLedger::tenant_id.eq(scope.id()));
        if let Some(employee_id) = employee_id {
            rows = rows.filter(LeaveLedger::employee_id.eq(employee_id));
        }
        let rows = rows.order_by(LeaveLedger::id.asc()).get().await?;

        Ok(rows.into_iter().map(LedgerEntry::from).collect())
    }

    async fn record(&self, scope: TenantScope, entry: &LedgerEntry) -> laravel::Result<()> {
        let entry = entry.clone();
        create!(LeaveLedger {
            tenant_id: scope.id(),
            employee_id: entry.employee_id,
            leave_type_id: entry.leave_type_id,
            kind: entry.kind,
            half_days: i32::try_from(entry.days.in_halves()).unwrap_or_default(),
            effective_on: entry.effective_on,
            period: entry.period,
            request_id: entry.request_id,
            note: entry.note,
            recorded_by_sub: entry.recorded_by_sub,
        })
        .await?;

        Ok(())
    }

    async fn collective_days(&self, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<CollectiveDay>> {
        let rows = CollectiveLeaveDay::query()
            .filter(
                CollectiveLeaveDay::tenant_id.eq(scope.id())
                    & CollectiveLeaveDay::day.ge(from)
                    & CollectiveLeaveDay::day.le(to),
            )
            .order_by(CollectiveLeaveDay::day.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(CollectiveDay::from).collect())
    }

    async fn add_collective_day(
        &self,
        scope: TenantScope,
        day: CollectiveDay,
        by_sub: &str,
    ) -> laravel::Result<CollectiveDay> {
        let working: Vec<String> = day.working_ids.iter().map(u64::to_string).collect();
        let row = create!(CollectiveLeaveDay {
            tenant_id: scope.id(),
            day: day.day,
            name: day.name,
            leave_type_id: day.leave_type_id,
            working_ids: working.join(","),
            created_by_sub: by_sub.to_owned(),
        })
        .await?;

        Ok(row.into())
    }

    async fn remove_collective_day(&self, scope: TenantScope, id: u64) -> laravel::Result<bool> {
        let removed = CollectiveLeaveDay::query()
            .filter(CollectiveLeaveDay::tenant_id.eq(scope.id()) & CollectiveLeaveDay::id.eq(id))
            .delete()
            .await?;

        Ok(removed > 0)
    }

    async fn add_request(&self, scope: TenantScope, request: LeaveRequest) -> laravel::Result<LeaveRequest> {
        let row = create!(RequestRow {
            tenant_id: scope.id(),
            employee_id: request.employee_id,
            leave_type_id: request.leave_type_id,
            starts_on: request.starts_on,
            ends_on: request.ends_on,
            half_days: i32::try_from(request.days.in_halves()).unwrap_or_default(),
            portion: request.portion,
            paid: request.paid,
            has_balance: request.has_balance,
            reason: request.reason,
            attachment_name: request.attachment_name,
            attachment_path: request.attachment_path,
            status: request.status,
            requested_by_sub: request.requested_by_sub,
        })
        .await?;

        Ok(row.into())
    }

    async fn request(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<LeaveRequest>> {
        let row = RequestRow::query()
            .filter(RequestRow::tenant_id.eq(scope.id()) & RequestRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(LeaveRequest::from))
    }

    async fn requests_of(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<LeaveRequest>> {
        let rows = RequestRow::query()
            .filter(RequestRow::tenant_id.eq(scope.id()) & RequestRow::employee_id.eq(employee_id))
            .order_by(RequestRow::starts_on.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(LeaveRequest::from).collect())
    }

    async fn requests_between(&self, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<LeaveRequest>> {
        let rows = RequestRow::query()
            .filter(RequestRow::tenant_id.eq(scope.id()) & RequestRow::starts_on.le(to) & RequestRow::ends_on.ge(from))
            .order_by(RequestRow::starts_on.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(LeaveRequest::from).collect())
    }

    async fn pending(&self, scope: TenantScope) -> laravel::Result<Vec<LeaveRequest>> {
        let rows = RequestRow::query()
            .filter(RequestRow::tenant_id.eq(scope.id()) & RequestRow::status.eq(LeaveStatus::Pending))
            .order_by(RequestRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(LeaveRequest::from).collect())
    }

    async fn set_status(
        &self,
        scope: TenantScope,
        id: u64,
        from: LeaveStatus,
        to: LeaveStatus,
    ) -> laravel::Result<bool> {
        let held = RequestRow::tenant_id.eq(scope.id()) & RequestRow::id.eq(id) & RequestRow::status.eq(from);
        let written = update!(RequestRow::query().filter(held) {
            status: to,
        })
        .await?;

        Ok(written > 0)
    }
}
