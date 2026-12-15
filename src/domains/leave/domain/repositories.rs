//! What the use cases read and write. Implementations are in the infrastructure layer.

use laravel::time::civil::Date;

use super::{CollectiveDay, LeaveRequest, LeaveStatus, LeaveType, LedgerEntry, TypeDetails};
use crate::shared::tenancy::TenantScope;

pub trait LeaveRepository: Send + Sync {
    /// Makes one person's balance take turns until the transaction ends.
    fn lock(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Every type, archived ones included, in the order they were made.
    fn types(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<LeaveType>>> + Send;

    fn add_type(
        &self,
        scope: TenantScope,
        details: &TypeDetails,
    ) -> impl Future<Output = laravel::Result<LeaveType>> + Send;

    fn update_type(
        &self,
        scope: TenantScope,
        id: u64,
        details: &TypeDetails,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn archive_type(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// One person's movements, or everyone's, oldest first.
    fn ledger(
        &self,
        scope: TenantScope,
        employee_id: Option<u64>,
    ) -> impl Future<Output = laravel::Result<Vec<LedgerEntry>>> + Send;

    fn record(&self, scope: TenantScope, entry: &LedgerEntry) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The collective days from `from` to `to`, the earliest first.
    fn collective_days(
        &self,
        scope: TenantScope,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<Vec<CollectiveDay>>> + Send;

    fn add_collective_day(
        &self,
        scope: TenantScope,
        day: CollectiveDay,
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<CollectiveDay>> + Send;

    /// `false` when there was none.
    fn remove_collective_day(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn add_request(
        &self,
        scope: TenantScope,
        request: LeaveRequest,
    ) -> impl Future<Output = laravel::Result<LeaveRequest>> + Send;

    fn request(
        &self,
        scope: TenantScope,
        id: u64,
    ) -> impl Future<Output = laravel::Result<Option<LeaveRequest>>> + Send;

    /// One person's requests, the latest first.
    fn requests_of(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<LeaveRequest>>> + Send;

    /// Everyone's requests touching the days from `from` to `to`, by first day.
    fn requests_between(
        &self,
        scope: TenantScope,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<Vec<LeaveRequest>>> + Send;

    /// Everyone's requests still waiting, oldest first.
    fn pending(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<LeaveRequest>>> + Send;

    /// Moves a request on; `false` when it was not in `from`.
    fn set_status(
        &self,
        scope: TenantScope,
        id: u64,
        from: LeaveStatus,
        to: LeaveStatus,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;
}
