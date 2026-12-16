//! What a use case needs from outside, and the set of ports it is handed.

use serde_json::Value;

use crate::domains::earned_wage::domain::repositories::EarnedWageRepository;
use crate::domains::earned_wage::domain::{AuditEntry, Checked, Disbursed, Disbursement, ProviderTarget, Standing};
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

/// Where someone's pay stands today, served by whoever figures pay. The application registers it in
/// the container, since payroll already depends on this domain.
pub trait Accrual: Send + Sync {
    /// `None` when no salary is recorded for them, or the pay period cannot be worked out.
    fn standing(
        &self,
        scope: TenantScope,
        employee_id: u64,
        today: laravel::time::civil::Date,
    ) -> Answering<'_, Option<Standing>>;
}

/// The company's provider, which pays the employee. It is told once for each reference, and asked
/// after when it did not answer; this domain never sends a reference blindly a second time.
pub trait Provider: Send + Sync {
    /// Asks the provider to pay. Never says what the provider answered, only how it came out.
    fn create(&self, target: &ProviderTarget, request: &Disbursement) -> impl Future<Output = Disbursed> + Send;

    /// Asks how a payment stands.
    fn status(&self, target: &ProviderTarget, reference: &str) -> impl Future<Output = Checked> + Send;
}

/// What is said in people's bells about a withdrawal. A thing said under the same key is said once.
pub trait Bell: Send + Sync {
    /// Tells everyone who keeps the books of earned wage, but the accounts in `except`.
    fn tell_finance(
        &self,
        tenant: &Tenant,
        except: &[&str],
        key: &str,
        title: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Tells the person who drew, with where to read of it.
    fn tell_employee(
        &self,
        tenant: &Tenant,
        sub: &str,
        key: &str,
        title: &str,
        withdrawal_id: u64,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// What was said under the key needs nobody now.
    fn settled(&self, tenant: &Tenant, key: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Every tenant there is, for work that runs without anyone asking.
pub trait Directory: Send + Sync {
    fn tenants(&self) -> impl Future<Output = laravel::Result<Vec<Tenant>>> + Send;
}

/// Everything the use cases work through. The domain's root wires the real ones.
pub trait Ports: Send + Sync {
    type EarnedWage: EarnedWageRepository;
    type Journal: Journal;
    type Accrual: Accrual;
    type Provider: Provider;
    type Directory: Directory;
    type Bell: Bell;

    fn earned_wage(&self) -> &Self::EarnedWage;
    fn journal(&self) -> &Self::Journal;
    fn accrual(&self) -> &Self::Accrual;
    fn provider(&self) -> &Self::Provider;
    fn directory(&self) -> &Self::Directory;
    fn bell(&self) -> &Self::Bell;
    fn organization(&self) -> &OrganizationPorts;
    /// Whether the platform runs in production, where an address inside its own network is refused.
    fn strict(&self) -> bool;
}
