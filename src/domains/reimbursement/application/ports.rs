//! What a use case needs from outside, and the set of ports it is handed.

use serde_json::Value;

use crate::domains::approvals::ApprovalPorts;
use crate::domains::organization::OrganizationPorts;
use crate::domains::reimbursement::application::commands::Receipt;
use crate::domains::reimbursement::domain::repositories::ReimbursementRepository;
use crate::domains::reimbursement::domain::{AuditEntry, ReceiptReading, Unreadable};
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;

/// What is kept about a change, in the tenant's database. Call it in the transaction that makes the
/// change, so that neither is saved without the other. No actor when the system acts.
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

/// Receipts kept sealed, outside the database.
pub trait PrivateFiles: Send + Sync {
    /// Keeps the contents in the tenant's folder, and returns where.
    fn keep(&self, tenant: &Tenant, contents: &[u8]) -> impl Future<Output = laravel::Result<String>> + Send;

    fn read(&self, path: &str) -> impl Future<Output = laravel::Result<Vec<u8>>> + Send;

    fn remove(&self, path: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Where receipts are read, when the tenant has switched it on. It never fails a claim: a receipt it
/// cannot read is one without a reading.
pub trait Reader: Send + Sync {
    fn read(
        &self,
        tenant: &Tenant,
        actor: &User,
        receipt: &Receipt,
    ) -> impl Future<Output = laravel::Result<Result<ReceiptReading, Unreadable>>> + Send;
}

/// Everything the use cases work through. The domain's root wires the real ones.
pub trait Ports: Send + Sync {
    type Reimbursement: ReimbursementRepository;
    type Journal: Journal;
    type Files: PrivateFiles;
    type Reader: Reader;

    fn reimbursement(&self) -> &Self::Reimbursement;
    fn journal(&self) -> &Self::Journal;
    fn files(&self) -> &Self::Files;
    fn reader(&self) -> &Self::Reader;
    fn approvals(&self) -> &ApprovalPorts;
    fn organization(&self) -> &OrganizationPorts;
}
