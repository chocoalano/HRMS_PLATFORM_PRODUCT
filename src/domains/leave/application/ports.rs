//! What a use case needs from outside, and the set of ports it is handed.

use laravel::time::civil::Date;
use serde_json::Value;

use crate::domains::approvals::ApprovalPorts;
use crate::domains::attendance::DayKind;
use crate::domains::leave::domain::AuditEntry;
use crate::domains::leave::domain::repositories::LeaveRepository;
use crate::domains::organization::OrganizationPorts;
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// Which days a person was due to work.
pub trait Calendar: Send + Sync {
    fn day_kinds(
        &self,
        scope: TenantScope,
        employee_id: u64,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<Vec<(Date, DayKind)>>> + Send;

    /// How many days the ordinary week has, and the holidays from `from` to `to`.
    fn week(
        &self,
        scope: TenantScope,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<(u8, Vec<(Date, String)>)>> + Send;

    /// The date where this person works.
    fn today(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<Date>> + Send;
}

/// The audit trail and the outbox, in the tenant's database. Call it in the transaction that makes
/// the change, so that neither is saved without the other. No actor when the system acts.
pub trait Journal: Send + Sync {
    fn audit(
        &self,
        tenant: &Tenant,
        actor: Option<&User>,
        entry: AuditEntry,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Leaves an event for the rest of the platform.
    fn publish(
        &self,
        tenant: &Tenant,
        actor: Option<&User>,
        name: &'static str,
        subject: &str,
        payload: Value,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// The tenants unattended work goes through.
pub trait Directory: Send + Sync {
    fn tenants(&self) -> impl Future<Output = laravel::Result<Vec<Tenant>>> + Send;
}

/// Papers kept sealed, outside the database.
pub trait PrivateFiles: Send + Sync {
    /// Keeps the contents in the tenant's folder, and returns where.
    fn keep(&self, tenant: &Tenant, contents: &[u8]) -> impl Future<Output = laravel::Result<String>> + Send;

    fn read(&self, path: &str) -> impl Future<Output = laravel::Result<Vec<u8>>> + Send;

    fn remove(&self, path: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Everything the use cases work through. The domain's root wires the real ones.
pub trait Ports: Send + Sync {
    type Leave: LeaveRepository;
    type Calendar: Calendar;
    type Journal: Journal;
    type Files: PrivateFiles;
    type Directory: Directory;

    fn leave(&self) -> &Self::Leave;
    fn calendar(&self) -> &Self::Calendar;
    fn journal(&self) -> &Self::Journal;
    fn files(&self) -> &Self::Files;
    fn directory(&self) -> &Self::Directory;
    fn approvals(&self) -> &ApprovalPorts;
    fn organization(&self) -> &OrganizationPorts;
}
