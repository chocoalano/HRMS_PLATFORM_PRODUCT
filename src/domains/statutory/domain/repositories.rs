//! What the use cases read and write. Implementations are in the infrastructure layer.

use laravel::time::civil::Date;

use super::policies::ContributionKind;
use super::rates::{Rate, RateKind};
use super::{Exclusion, Profile, Settings, ThrEvent};
use crate::shared::tenancy::TenantScope;

pub trait StatutoryRepository: Send + Sync {
    /// The tenant's settings; off, and risk class 1, until they were saved.
    fn settings(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Settings>> + Send;

    fn save_settings(&self, scope: TenantScope, settings: Settings)
    -> impl Future<Output = laravel::Result<()>> + Send;

    /// Every row of the table of rates, in the order they start.
    fn rates(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Rate>>> + Send;

    /// Whether any row of a kind and code starts on that day.
    fn rate_exists(
        &self,
        scope: TenantScope,
        kind: RateKind,
        code: &str,
        from: Date,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Adds rows. A row is never written over.
    fn add_rates(
        &self,
        scope: TenantScope,
        rows: &[Rate],
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn exclusions(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Exclusion>>> + Send;

    fn profiles(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Profile>>> + Send;

    /// Replaces what is kept of one employee.
    fn save_employee(
        &self,
        scope: TenantScope,
        profile: Profile,
        exclusions: &[(ContributionKind, String)],
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn events(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<ThrEvent>>> + Send;

    fn events_in(
        &self,
        scope: TenantScope,
        period: &str,
    ) -> impl Future<Output = laravel::Result<Vec<ThrEvent>>> + Send;

    fn add_event(&self, scope: TenantScope, event: &ThrEvent)
    -> impl Future<Output = laravel::Result<ThrEvent>> + Send;

    /// `false` when there was none.
    fn remove_event(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;
}
