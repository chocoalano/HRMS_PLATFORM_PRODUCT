//! What the use cases read and write. Implementations are in the infrastructure layer.

use super::{Advance, AdvanceStatus, Installment, InstallmentStatus, Payout, Planned, Policy};
use crate::shared::tenancy::TenantScope;
use laravel::time::civil::Date;

pub trait CashAdvanceRepository: Send + Sync {
    /// Makes one person's advances take turns until the transaction ends.
    fn lock(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    fn policy(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Policy>> + Send;

    fn save_policy(&self, scope: TenantScope, policy: Policy) -> impl Future<Output = laravel::Result<()>> + Send;

    fn add(&self, scope: TenantScope, advance: Advance) -> impl Future<Output = laravel::Result<Advance>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Advance>>> + Send;

    fn of(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<Vec<Advance>>> + Send;

    fn all(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Advance>>> + Send;

    fn set_status(
        &self,
        scope: TenantScope,
        id: u64,
        from: AdvanceStatus,
        to: AdvanceStatus,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Marks an approved advance paid out, with the interest it is paid out at. `false` when it was
    /// not approved.
    fn disburse(
        &self,
        scope: TenantScope,
        id: u64,
        payout: &Payout,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn settle(&self, scope: TenantScope, id: u64, on: Date) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn add_installments(
        &self,
        scope: TenantScope,
        advance_id: u64,
        rows: &[Planned],
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn installments_of(
        &self,
        scope: TenantScope,
        advance_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<Installment>>> + Send;

    fn installment(
        &self,
        scope: TenantScope,
        id: u64,
    ) -> impl Future<Output = laravel::Result<Option<Installment>>> + Send;

    /// Installments waiting to be taken, up to a payroll month, that no period carries yet, of
    /// advances that are being taken back.
    fn due(&self, scope: TenantScope, through: &str) -> impl Future<Output = laravel::Result<Vec<Installment>>> + Send;

    fn set_installment(
        &self,
        scope: TenantScope,
        id: u64,
        from: InstallmentStatus,
        to: InstallmentStatus,
        note: Option<&str>,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Ties these scheduled installments to a period. Returns how many were free to be.
    fn attach(
        &self,
        scope: TenantScope,
        ids: &[u64],
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Marks installments a period could not take. Returns how many.
    fn fail(
        &self,
        scope: TenantScope,
        ids: &[u64],
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Lets go of what a period carried or failed. Returns how many.
    fn detach(&self, scope: TenantScope, cutoff_id: u64) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// What a period carried becomes deducted. Returns the advances whose installments are done.
    fn deduct(&self, scope: TenantScope, cutoff_id: u64) -> impl Future<Output = laravel::Result<Vec<u64>>> + Send;

    /// What an acknowledged period took becomes scheduled again, as when it is opened again.
    /// Returns the advances whose installments went back.
    fn reverse(&self, scope: TenantScope, cutoff_id: u64) -> impl Future<Output = laravel::Result<Vec<u64>>> + Send;

    /// Advances that were settled by taking their last installment are being taken back again.
    /// Returns how many.
    fn reactivate(&self, scope: TenantScope, ids: &[u64]) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// The next number an advance's schedule would take.
    fn next_number(&self, scope: TenantScope, advance_id: u64) -> impl Future<Output = laravel::Result<u32>> + Send;

    /// Whether every installment of the advance is taken, waived, or settled.
    fn all_done(&self, scope: TenantScope, advance_id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;
}
