//! What a use case needs from outside, and the set of ports it is handed.

use std::collections::{HashMap, HashSet};

use crate::domains::approvals::domain::repositories::ApprovalRepository;
use crate::domains::approvals::domain::{AuditEntry, Subject};
use crate::domains::organization::OrganizationPorts;
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// The audit trail, in the tenant's database. Call it in the transaction that makes the change.
/// `actor` is `None` for what a deadline did on its own.
pub trait Journal: Send + Sync {
    fn audit(
        &self,
        tenant: &Tenant,
        actor: Option<&User>,
        entry: AuditEntry,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// How people are told that something waits for them, or was answered.
pub trait Bell: Send + Sync {
    /// Tells the person who signs in with this account.
    fn tell(
        &self,
        tenant: &Tenant,
        user_id: u64,
        key: &str,
        title: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Tells the one who asked, by the platform's id of their account.
    fn tell_asker(
        &self,
        tenant: &Tenant,
        sub: &str,
        key: &str,
        title: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Those of these accounts who may not be told anything of the company now.
    fn shut_out(
        &self,
        scope: TenantScope,
        user_ids: Vec<u64>,
    ) -> impl Future<Output = laravel::Result<HashSet<u64>>> + Send;

    /// The id and name of the account behind each of these platform ids.
    fn accounts(
        &self,
        subs: Vec<String>,
    ) -> impl Future<Output = laravel::Result<HashMap<String, (u64, String)>>> + Send;

    /// Every tenant, for the daily reminder.
    fn tenants(&self) -> impl Future<Output = laravel::Result<Vec<Tenant>>> + Send;

    /// Tells everyone who keeps this kind of request for HR, but for the accounts in `except`. When
    /// that leaves nobody, those who give permissions are told to name someone.
    fn tell_hr(
        &self,
        tenant: &Tenant,
        subject: Subject,
        employee_id: u64,
        except: &[u64],
        key: &str,
        title: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Tells everyone who answers Finance's turns, but for the accounts in `except`. When that
    /// leaves nobody, HR of this kind is told, who may answer any turn.
    fn tell_finance(
        &self,
        tenant: &Tenant,
        subject: Subject,
        employee_id: u64,
        except: &[u64],
        key: &str,
        title: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Removes what was told under keys that start so.
    fn forget(&self, tenant: &Tenant, prefix: &str) -> impl Future<Output = laravel::Result<()>> + Send;

    /// What waited under this key has been dealt with.
    fn settled(&self, tenant: &Tenant, key: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Everything the use cases work through. The domain's root wires the real ones.
pub trait Ports: Send + Sync {
    type Requests: ApprovalRepository;
    type Journal: Journal;
    type Bell: Bell;

    fn requests(&self) -> &Self::Requests;
    fn journal(&self) -> &Self::Journal;
    fn bell(&self) -> &Self::Bell;
    /// Who the people are and who they report to.
    fn organization(&self) -> &OrganizationPorts;
}
