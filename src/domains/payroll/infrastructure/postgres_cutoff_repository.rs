//! Payroll periods, snapshots, exports and exceptions in PostgreSQL.

use laravel::db::{self, Json};
use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::{
    PayrollCutoff as CutoffRow, PayrollException as ExceptionRow, PayrollExport as ExportRow,
    PayrollSlipView as SlipViewRow, PayrollSnapshot as SnapshotRow, PayrollSnapshotLine as LineRow,
};
use crate::domains::payroll::domain::repositories::CutoffRepository;
use crate::domains::payroll::domain::{
    Cutoff, CutoffState, Exception, ExceptionKind, ExceptionStatus, Export, Line, Snapshot, SnapshotState,
};
use crate::shared::tenancy::TenantScope;

pub struct PostgresCutoffRepository;

/// The advisory lock between fixing a period and whatever changes what it is composed from.
pub fn inputs_key(scope: TenantScope) -> String {
    format!("payroll_inputs:{}", scope.id())
}

fn version_of(version: u32) -> i32 {
    i32::try_from(version).unwrap_or(i32::MAX)
}

impl CutoffRepository for PostgresCutoffRepository {
    async fn lock_period(&self, scope: TenantScope, period: &str) -> laravel::Result<()> {
        let key = format!("payroll_cutoff:{}:{period}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn hold_inputs(&self, scope: TenantScope) -> laravel::Result<()> {
        let key = inputs_key(scope);
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn cutoffs(&self, scope: TenantScope) -> laravel::Result<Vec<Cutoff>> {
        let rows = CutoffRow::query()
            .filter(CutoffRow::tenant_id.eq(scope.id()))
            .order_by(CutoffRow::period.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Cutoff::from).collect())
    }

    async fn cutoff(&self, scope: TenantScope, period: &str) -> laravel::Result<Option<Cutoff>> {
        let row = CutoffRow::query()
            .filter(CutoffRow::tenant_id.eq(scope.id()) & CutoffRow::period.eq(period.to_owned()))
            .first()
            .await?;

        Ok(row.map(Cutoff::from))
    }

    async fn cutoff_by_id(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Cutoff>> {
        let row = CutoffRow::query()
            .filter(CutoffRow::tenant_id.eq(scope.id()) & CutoffRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Cutoff::from))
    }

    async fn add_cutoff(
        &self,
        scope: TenantScope,
        period: &str,
        from: Date,
        to: Date,
        prepared_by_sub: &str,
    ) -> laravel::Result<Cutoff> {
        let row = create!(CutoffRow {
            tenant_id: scope.id(),
            period: period.to_owned(),
            version: 1,
            state: CutoffState::Preview,
            from_date: from,
            to_date: to,
            prepared_by_sub: Some(prepared_by_sub.to_owned()),
            prepared_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(row.into())
    }

    async fn save_cutoff(&self, scope: TenantScope, cutoff: &Cutoff) -> laravel::Result<()> {
        let held = CutoffRow::tenant_id.eq(scope.id()) & CutoffRow::id.eq(cutoff.id);
        update!(CutoffRow::query().filter(held) {
            version: version_of(cutoff.version),
            state: cutoff.state,
            from_date: cutoff.from,
            to_date: cutoff.to,
            prepared_by_sub: cutoff.prepared_by_sub.clone(),
            prepared_at: cutoff.prepared_at,
            locked_by_sub: cutoff.locked_by_sub.clone(),
            locked_at: cutoff.locked_at,
            reopen_reason: cutoff.reopen_reason.clone(),
            reopened_by_sub: cutoff.reopened_by_sub.clone(),
        })
        .await?;

        Ok(())
    }

    async fn snapshot(
        &self,
        scope: TenantScope,
        cutoff_id: u64,
        state: SnapshotState,
    ) -> laravel::Result<Option<Snapshot>> {
        let row = SnapshotRow::query()
            .filter(
                SnapshotRow::tenant_id.eq(scope.id())
                    & SnapshotRow::cutoff_id.eq(cutoff_id)
                    & SnapshotRow::state.eq(state),
            )
            .order_by(SnapshotRow::version.desc())
            .first()
            .await?;

        Ok(row.map(Snapshot::from))
    }

    async fn snapshots(&self, scope: TenantScope, cutoff_id: u64) -> laravel::Result<Vec<Snapshot>> {
        let rows = SnapshotRow::query()
            .filter(SnapshotRow::tenant_id.eq(scope.id()) & SnapshotRow::cutoff_id.eq(cutoff_id))
            .order_by(SnapshotRow::version.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Snapshot::from).collect())
    }

    async fn replace_draft(
        &self,
        scope: TenantScope,
        cutoff_id: u64,
        version: u32,
        rule_version: &str,
        lines: &[Line],
    ) -> laravel::Result<Snapshot> {
        let total = lines.iter().fold(0_i64, |sum, line| sum.saturating_add(line.amount));
        let existing = SnapshotRow::query()
            .filter(
                SnapshotRow::tenant_id.eq(scope.id())
                    & SnapshotRow::cutoff_id.eq(cutoff_id)
                    & SnapshotRow::version.eq(version_of(version))
                    & SnapshotRow::state.eq(SnapshotState::Draft),
            )
            .first()
            .await?;
        let snapshot = match existing {
            Some(row) => {
                LineRow::query()
                    .filter(LineRow::tenant_id.eq(scope.id()) & LineRow::snapshot_id.eq(row.id))
                    .delete()
                    .await?;
                update!(SnapshotRow::query().filter(SnapshotRow::tenant_id.eq(scope.id()) & SnapshotRow::id.eq(row.id)) {
                    rule_version: rule_version.to_owned(),
                    total: total,
                })
                .await?;

                Snapshot {
                    rule_version: rule_version.to_owned(),
                    total,
                    ..Snapshot::from(row)
                }
            }
            None => create!(SnapshotRow {
                tenant_id: scope.id(),
                cutoff_id: cutoff_id,
                version: version_of(version),
                state: SnapshotState::Draft,
                rule_version: rule_version.to_owned(),
                total: total,
            })
            .await?
            .into(),
        };
        for line in lines {
            create!(LineRow {
                tenant_id: scope.id(),
                snapshot_id: snapshot.id,
                employee_id: line.employee_id,
                employee_number: line.employee_number.clone(),
                employee_name: line.employee_name.clone(),
                component: line.component,
                amount: line.amount,
                source_type: line.source_type.clone(),
                source_id: line.source_id,
                taxable: line.taxable,
                detail: line.detail.clone(),
                memo: line.memo,
                basis: line.basis.clone().map(Json),
            })
            .await?;
        }

        Ok(snapshot)
    }

    async fn set_snapshot_state(
        &self,
        scope: TenantScope,
        cutoff_id: u64,
        from: SnapshotState,
        to: SnapshotState,
    ) -> laravel::Result<u64> {
        let held =
            SnapshotRow::tenant_id.eq(scope.id()) & SnapshotRow::cutoff_id.eq(cutoff_id) & SnapshotRow::state.eq(from);

        update!(SnapshotRow::query().filter(held) {
            state: to,
        })
        .await
    }

    async fn lines(&self, scope: TenantScope, snapshot_id: u64) -> laravel::Result<Vec<Line>> {
        let rows = LineRow::query()
            .filter(LineRow::tenant_id.eq(scope.id()) & LineRow::snapshot_id.eq(snapshot_id))
            .order_by(LineRow::employee_name.asc())
            .order_by(LineRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Line::from).collect())
    }

    async fn export(&self, scope: TenantScope, cutoff_id: u64, version: u32) -> laravel::Result<Option<Export>> {
        let row = ExportRow::query()
            .filter(
                ExportRow::tenant_id.eq(scope.id())
                    & ExportRow::cutoff_id.eq(cutoff_id)
                    & ExportRow::version.eq(version_of(version)),
            )
            .first()
            .await?;

        Ok(row.map(Export::from))
    }

    async fn export_by_key(&self, scope: TenantScope, key: &str) -> laravel::Result<Option<Export>> {
        let row = ExportRow::query()
            .filter(ExportRow::tenant_id.eq(scope.id()) & ExportRow::idempotency_key.eq(key.to_owned()))
            .first()
            .await?;

        Ok(row.map(Export::from))
    }

    async fn add_export(&self, scope: TenantScope, export: &Export) -> laravel::Result<Export> {
        let row = create!(ExportRow {
            tenant_id: scope.id(),
            cutoff_id: export.cutoff_id,
            version: version_of(export.version),
            idempotency_key: export.idempotency_key.clone(),
            contract: export.contract.clone(),
            checksum: export.checksum.clone(),
            payload: Json(export.payload.clone()),
            created_by_sub: export.created_by_sub.clone(),
        })
        .await?;

        Ok(row.into())
    }

    async fn acknowledge_export(
        &self,
        scope: TenantScope,
        id: u64,
        reference: &str,
        total: i64,
        by_sub: &str,
    ) -> laravel::Result<bool> {
        let held = ExportRow::tenant_id.eq(scope.id()) & ExportRow::id.eq(id) & ExportRow::acknowledged_at.is_null();
        let written = update!(ExportRow::query().filter(held) {
            acknowledged_ref: Some(reference.to_owned()),
            acknowledged_total: Some(total),
            acknowledged_by_sub: Some(by_sub.to_owned()),
            acknowledged_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(written > 0)
    }

    async fn exceptions(&self, scope: TenantScope, cutoff_id: u64) -> laravel::Result<Vec<Exception>> {
        let rows = ExceptionRow::query()
            .filter(ExceptionRow::tenant_id.eq(scope.id()) & ExceptionRow::cutoff_id.eq(cutoff_id))
            .order_by(ExceptionRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Exception::from).collect())
    }

    async fn exception(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Exception>> {
        let row = ExceptionRow::query()
            .filter(ExceptionRow::tenant_id.eq(scope.id()) & ExceptionRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Exception::from))
    }

    async fn add_exception(&self, scope: TenantScope, exception: &Exception) -> laravel::Result<Exception> {
        let row = create!(ExceptionRow {
            tenant_id: scope.id(),
            cutoff_id: exception.cutoff_id,
            kind: exception.kind,
            subject_id: exception.subject_id,
            employee_id: exception.employee_id,
            amount: exception.amount,
            status: ExceptionStatus::Open,
            note: exception.note.clone(),
        })
        .await?;

        Ok(row.into())
    }

    async fn clear_open(&self, scope: TenantScope, cutoff_id: u64, kind: ExceptionKind) -> laravel::Result<u64> {
        let held = ExceptionRow::tenant_id.eq(scope.id())
            & ExceptionRow::cutoff_id.eq(cutoff_id)
            & ExceptionRow::kind.eq(kind)
            & ExceptionRow::status.eq(ExceptionStatus::Open);

        ExceptionRow::query().filter(held).delete().await
    }

    async fn resolve_exception(
        &self,
        scope: TenantScope,
        id: u64,
        note: Option<&str>,
        by_sub: &str,
    ) -> laravel::Result<bool> {
        let held = ExceptionRow::tenant_id.eq(scope.id())
            & ExceptionRow::id.eq(id)
            & ExceptionRow::status.eq(ExceptionStatus::Open);
        let written = update!(ExceptionRow::query().filter(held) {
            status: ExceptionStatus::Resolved,
            note: note.map(str::to_owned),
            resolved_by_sub: Some(by_sub.to_owned()),
            resolved_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(written > 0)
    }

    async fn resolve_open(
        &self,
        scope: TenantScope,
        cutoff_id: u64,
        kind: ExceptionKind,
        note: &str,
        by_sub: &str,
    ) -> laravel::Result<u64> {
        let held = ExceptionRow::tenant_id.eq(scope.id())
            & ExceptionRow::cutoff_id.eq(cutoff_id)
            & ExceptionRow::kind.eq(kind)
            & ExceptionRow::status.eq(ExceptionStatus::Open);

        update!(ExceptionRow::query().filter(held) {
            status: ExceptionStatus::Resolved,
            note: Some(note.to_owned()),
            resolved_by_sub: Some(by_sub.to_owned()),
            resolved_at: Some(laravel::now().timestamp()),
        })
        .await
    }

    async fn resolve_paid_off(
        &self,
        scope: TenantScope,
        installment_id: u64,
        note: &str,
        by_sub: &str,
    ) -> laravel::Result<u64> {
        let held = ExceptionRow::tenant_id.eq(scope.id())
            & ExceptionRow::subject_id.eq(installment_id)
            & ExceptionRow::kind.eq(ExceptionKind::DeductionFailed)
            & ExceptionRow::status.eq(ExceptionStatus::Open);

        update!(ExceptionRow::query().filter(held) {
            status: ExceptionStatus::Resolved,
            note: Some(note.to_owned()),
            resolved_by_sub: Some(by_sub.to_owned()),
            resolved_at: Some(laravel::now().timestamp()),
        })
        .await
    }

    async fn add_slip_view(&self, scope: TenantScope, snapshot_id: u64, employee_id: u64) -> laravel::Result<()> {
        create!(SlipViewRow {
            tenant_id: scope.id(),
            snapshot_id: snapshot_id,
            employee_id: employee_id,
            viewed_at: laravel::now().timestamp(),
        })
        .await?;

        Ok(())
    }
}
