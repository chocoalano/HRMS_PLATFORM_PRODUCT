//! What the use cases read and write. Implementations are in the infrastructure layer.

use laravel::time::civil::Date;

use super::{OvertimeRequest, OvertimeRules, OvertimeStatus};
use crate::shared::tenancy::TenantScope;

pub trait OvertimeRepository: Send + Sync {
    /// Makes one person's requests take turns until the transaction ends.
    fn lock(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    fn rules(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<OvertimeRules>> + Send;

    fn save_rules(&self, scope: TenantScope, rules: OvertimeRules) -> impl Future<Output = laravel::Result<()>> + Send;

    fn add(
        &self,
        scope: TenantScope,
        request: OvertimeRequest,
    ) -> impl Future<Output = laravel::Result<OvertimeRequest>> + Send;

    fn find(
        &self,
        scope: TenantScope,
        id: u64,
    ) -> impl Future<Output = laravel::Result<Option<OvertimeRequest>>> + Send;

    /// Everyone's requests for the days from `from` to `to`, by day and starting time.
    fn between(
        &self,
        scope: TenantScope,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<Vec<OvertimeRequest>>> + Send;

    /// Everyone's requests still waiting, oldest first.
    fn pending(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<OvertimeRequest>>> + Send;

    /// Moves a request on; `false` when it was not in `from`.
    fn set_status(
        &self,
        scope: TenantScope,
        id: u64,
        from: OvertimeStatus,
        to: OvertimeStatus,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;
}
