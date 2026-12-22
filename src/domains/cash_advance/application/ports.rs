//! What a use case needs from outside, and the set of ports it is handed.

use serde_json::Value;

use crate::domains::approvals::ApprovalPorts;
use crate::domains::cash_advance::domain::AuditEntry;
use crate::domains::cash_advance::domain::repositories::CashAdvanceRepository;
use crate::domains::organization::{Answering, OrganizationPorts};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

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

/// What someone is paid, served by whoever keeps salaries. The application registers it in the
/// container, since payroll already depends on this domain.
pub trait Wages: Send + Sync {
    /// The basic wage and fixed allowances of a month, in force today. `None` when no salary is
    /// recorded.
    fn monthly(&self, scope: TenantScope, employee_id: u64) -> Answering<'_, Option<i64>>;

    /// Installments were paid off outside the payroll: nothing is left to decide about a deduction
    /// of theirs that the pay could not carry.
    fn paid_off(&self, scope: TenantScope, installment_ids: Vec<u64>, by_sub: String) -> Answering<'_, ()>;
}

/// Everything the use cases work through. The domain's root wires the real ones.
pub trait Ports: Send + Sync {
    type CashAdvance: CashAdvanceRepository;
    type Journal: Journal;
    type Wages: Wages;

    fn cash_advance(&self) -> &Self::CashAdvance;
    fn journal(&self) -> &Self::Journal;
    fn wages(&self) -> &Self::Wages;
    fn approvals(&self) -> &ApprovalPorts;
    fn organization(&self) -> &OrganizationPorts;
}
