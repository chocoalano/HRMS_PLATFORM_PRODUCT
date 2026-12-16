//! What a use case needs from outside, and the set of ports it is handed.

use std::collections::HashMap;

use laravel::time::civil::Date;

use crate::domains::organization::OrganizationPorts;
use crate::domains::statutory::domain::repositories::StatutoryRepository;
use crate::domains::statutory::domain::{AuditEntry, Taxpayer};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// The numbers a person is taxed by, in full. No `Debug`: they stay out of logs.
#[derive(Clone, Default)]
pub struct TaxIds {
    pub nik: Option<String>,
    pub npwp: Option<String>,
}

/// What employees tell of the people it keeps.
pub trait Taxpayers: Send + Sync {
    /// Their status and whether they have a tax number, by employee.
    fn all(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<HashMap<u64, Taxpayer>>> + Send;

    /// Their NIK and NPWP in full, by employee.
    fn ids(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<HashMap<u64, TaxIds>>> + Send;

    /// `false` when there is no such employee.
    fn set_status(
        &self,
        tenant: &Tenant,
        actor: &User,
        employee_id: u64,
        status: Option<&str>,
        today: Date,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;
}

/// The audit trail, in the tenant's database. Call it in the transaction that makes the change.
pub trait Journal: Send + Sync {
    fn audit(
        &self,
        tenant: &Tenant,
        actor: &User,
        entry: AuditEntry,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Everything the use cases work through. The domain's root wires the real ones.
pub trait Ports: Send + Sync {
    type Repository: StatutoryRepository;
    type Taxpayers: Taxpayers;
    type Journal: Journal;

    fn statutes(&self) -> &Self::Repository;
    fn taxpayers(&self) -> &Self::Taxpayers;
    fn journal(&self) -> &Self::Journal;
    fn organization(&self) -> &OrganizationPorts;
}
