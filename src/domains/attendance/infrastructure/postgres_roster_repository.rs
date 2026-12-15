//! Shifts and rosters in PostgreSQL.

use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::{RosterEntry as EntryRow, Shift as ShiftRow};
use crate::domains::attendance::domain::repositories::RosterRepository;
use crate::domains::attendance::domain::{Hours, RosterEntry, Shift, ShiftDetails};
use crate::shared::tenancy::TenantScope;

pub struct PostgresRosterRepository;

impl RosterRepository for PostgresRosterRepository {
    async fn shifts(&self, scope: TenantScope) -> laravel::Result<Vec<Shift>> {
        let rows = ShiftRow::query()
            .filter(ShiftRow::tenant_id.eq(scope.id()))
            .order_by(ShiftRow::start_minute.asc())
            .order_by(ShiftRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Shift::from).collect())
    }

    async fn add_shift(&self, scope: TenantScope, details: &ShiftDetails) -> laravel::Result<Shift> {
        let details = details.clone();
        let row = create!(ShiftRow {
            tenant_id: scope.id(),
            code: details.code,
            name: details.name,
            start_minute: i32::from(details.hours.start_minute),
            end_minute: i32::from(details.hours.end_minute),
            break_minutes: i32::from(details.hours.break_minutes),
            tolerance_minutes: i32::from(details.hours.tolerance_minutes),
        })
        .await?;

        Ok(row.into())
    }

    async fn update_shift(&self, scope: TenantScope, id: u64, details: &ShiftDetails) -> laravel::Result<()> {
        let row = ShiftRow::tenant_id.eq(scope.id()) & ShiftRow::id.eq(id);
        update!(ShiftRow::query().filter(row) {
            code: details.code.clone(),
            name: details.name.clone(),
            start_minute: i32::from(details.hours.start_minute),
            end_minute: i32::from(details.hours.end_minute),
            break_minutes: i32::from(details.hours.break_minutes),
            tolerance_minutes: i32::from(details.hours.tolerance_minutes),
        })
        .await?;

        Ok(())
    }

    async fn archive_shift(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let row = ShiftRow::tenant_id.eq(scope.id()) & ShiftRow::id.eq(id);
        update!(ShiftRow::query().filter(row) {
            archived_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }

    async fn entries(&self, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<RosterEntry>> {
        let rows = EntryRow::query()
            .filter(EntryRow::tenant_id.eq(scope.id()))
            .filter(EntryRow::work_date.ge(from) & EntryRow::work_date.le(to))
            .order_by(EntryRow::work_date.asc())
            .order_by(EntryRow::start_minute.asc())
            .order_by(EntryRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(RosterEntry::from).collect())
    }

    async fn entries_of(
        &self,
        scope: TenantScope,
        employee_id: u64,
        from: Date,
        to: Date,
    ) -> laravel::Result<Vec<RosterEntry>> {
        let rows = EntryRow::query()
            .filter(EntryRow::tenant_id.eq(scope.id()) & EntryRow::employee_id.eq(employee_id))
            .filter(EntryRow::work_date.ge(from) & EntryRow::work_date.le(to))
            .order_by(EntryRow::work_date.asc())
            .order_by(EntryRow::start_minute.asc())
            .order_by(EntryRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(RosterEntry::from).collect())
    }

    async fn entry(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<RosterEntry>> {
        let row = EntryRow::query()
            .filter(EntryRow::tenant_id.eq(scope.id()) & EntryRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(RosterEntry::from))
    }

    async fn add_entry(
        &self,
        scope: TenantScope,
        employee_id: u64,
        work_date: Date,
        shift: Option<(u64, Hours)>,
    ) -> laravel::Result<RosterEntry> {
        let hours = shift.map(|(_, hours)| hours);
        let row = create!(EntryRow {
            tenant_id: scope.id(),
            employee_id: employee_id,
            work_date: work_date,
            shift_id: shift.map(|(id, _)| id),
            start_minute: hours.map(|one| i32::from(one.start_minute)),
            end_minute: hours.map(|one| i32::from(one.end_minute)),
            break_minutes: hours.map_or(0, |one| i32::from(one.break_minutes)),
            tolerance_minutes: hours.map_or(0, |one| i32::from(one.tolerance_minutes)),
        })
        .await?;

        Ok(row.into())
    }

    async fn remove_entry(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        EntryRow::query()
            .filter(EntryRow::tenant_id.eq(scope.id()) & EntryRow::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }

    async fn reassign(&self, scope: TenantScope, id: u64, employee_id: u64) -> laravel::Result<()> {
        let row = EntryRow::tenant_id.eq(scope.id()) & EntryRow::id.eq(id);
        update!(EntryRow::query().filter(row) {
            employee_id: employee_id,
        })
        .await?;

        Ok(())
    }

    async fn mark_alerted(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let row = EntryRow::tenant_id.eq(scope.id()) & EntryRow::id.eq(id);
        update!(EntryRow::query().filter(row) {
            alerted_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }
}
