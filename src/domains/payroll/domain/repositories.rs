//! What the use cases read and write. Implementations are in the infrastructure layer.

use laravel::time::civil::Date;

use super::{Cutoff, Exception, ExceptionKind, Export, Line, Salary, Snapshot, SnapshotState};
use crate::shared::tenancy::TenantScope;

pub trait PayrollRepository: Send + Sync {
    /// Every salary ever recorded.
    fn salaries(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Salary>>> + Send;

    fn add_salary(
        &self,
        scope: TenantScope,
        salary: &Salary,
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<Salary>> + Send;

    fn cutoff_day(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Option<u8>>> + Send;

    fn save_cutoff_day(&self, scope: TenantScope, day: Option<u8>) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Payroll periods, their snapshots, what finance was given, and what could not be reconciled.
pub trait CutoffRepository: Send + Sync {
    /// Makes whoever works on one period take turns until the transaction ends.
    fn lock_period(&self, scope: TenantScope, period: &str) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Holds back, until the transaction ends, whoever would change overtime or leave without pay
    /// that a period is composed from.
    fn hold_inputs(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Every period that has a row, the newest first.
    fn cutoffs(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Cutoff>>> + Send;

    fn cutoff(&self, scope: TenantScope, period: &str) -> impl Future<Output = laravel::Result<Option<Cutoff>>> + Send;

    fn cutoff_by_id(&self, scope: TenantScope, id: u64)
    -> impl Future<Output = laravel::Result<Option<Cutoff>>> + Send;

    /// Starts a period as a preview of its first version.
    fn add_cutoff(
        &self,
        scope: TenantScope,
        period: &str,
        from: Date,
        to: Date,
        prepared_by_sub: &str,
    ) -> impl Future<Output = laravel::Result<Cutoff>> + Send;

    /// Writes what changes of a period: its state, version, days, and who did what.
    fn save_cutoff(&self, scope: TenantScope, cutoff: &Cutoff) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The newest snapshot of a period in a state.
    fn snapshot(
        &self,
        scope: TenantScope,
        cutoff_id: u64,
        state: SnapshotState,
    ) -> impl Future<Output = laravel::Result<Option<Snapshot>>> + Send;

    /// Every snapshot of a period, the newest first.
    fn snapshots(
        &self,
        scope: TenantScope,
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Snapshot>>> + Send;

    /// Writes the draft of a period's version anew, over what it held before.
    fn replace_draft(
        &self,
        scope: TenantScope,
        cutoff_id: u64,
        version: u32,
        rule_version: &str,
        lines: &[Line],
    ) -> impl Future<Output = laravel::Result<Snapshot>> + Send;

    /// Moves a period's snapshots from one state to another. Returns how many.
    fn set_snapshot_state(
        &self,
        scope: TenantScope,
        cutoff_id: u64,
        from: SnapshotState,
        to: SnapshotState,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn lines(&self, scope: TenantScope, snapshot_id: u64) -> impl Future<Output = laravel::Result<Vec<Line>>> + Send;

    fn export(
        &self,
        scope: TenantScope,
        cutoff_id: u64,
        version: u32,
    ) -> impl Future<Output = laravel::Result<Option<Export>>> + Send;

    /// What was given under a key, whichever period and version it was.
    fn export_by_key(
        &self,
        scope: TenantScope,
        key: &str,
    ) -> impl Future<Output = laravel::Result<Option<Export>>> + Send;

    fn add_export(&self, scope: TenantScope, export: &Export) -> impl Future<Output = laravel::Result<Export>> + Send;

    /// Records what finance received. `false` when it was acknowledged already.
    fn acknowledge_export(
        &self,
        scope: TenantScope,
        id: u64,
        reference: &str,
        total: i64,
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn exceptions(
        &self,
        scope: TenantScope,
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Exception>>> + Send;

    fn exception(&self, scope: TenantScope, id: u64)
    -> impl Future<Output = laravel::Result<Option<Exception>>> + Send;

    fn add_exception(
        &self,
        scope: TenantScope,
        exception: &Exception,
    ) -> impl Future<Output = laravel::Result<Exception>> + Send;

    /// Forgets the open exceptions of a kind, which are figured again when asked.
    fn clear_open(
        &self,
        scope: TenantScope,
        cutoff_id: u64,
        kind: ExceptionKind,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Closes an open exception. `false` when it was not open.
    fn resolve_exception(
        &self,
        scope: TenantScope,
        id: u64,
        note: Option<&str>,
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Closes the open exceptions of a kind. Returns how many.
    fn resolve_open(
        &self,
        scope: TenantScope,
        cutoff_id: u64,
        kind: ExceptionKind,
        note: &str,
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Closes the open exception over an installment the pay could not carry and that was paid off
    /// since, whichever period it is of.
    fn resolve_paid_off(
        &self,
        scope: TenantScope,
        installment_id: u64,
        note: &str,
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Notes that someone opened their breakdown.
    fn add_slip_view(
        &self,
        scope: TenantScope,
        snapshot_id: u64,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}
