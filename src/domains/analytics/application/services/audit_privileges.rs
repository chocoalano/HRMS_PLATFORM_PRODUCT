//! Who holds the permissions that matter, and since when the trail says so. Reading only.

use crate::domains::analytics::application::ports::{Holders, Ports};
use crate::domains::analytics::domain::anomaly::{AnomalyRefusal, PrivilegeReport, privilege_report};
use crate::domains::analytics::domain::repositories::AnomalyRepository;
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::{Tenant, TenantScope};

/// The permissions whose holders the audit of privileges lists. `payroll.*` and `audit.*` are every
/// permission of the registry that starts so (a test holds the list to the registry).
pub const SENSITIVE_PERMISSIONS: [&str; 10] = [
    permission::PERMISSIONS_MANAGE,
    permission::EMPLOYEES_SENSITIVE,
    permission::EMPLOYEES_EXPORT,
    permission::PAYROLL_MANAGE,
    permission::PAYROLL_LOCK,
    permission::PAYROLL_REOPEN,
    permission::ANALYTICS_EXPORT,
    permission::AUDIT_VIEW,
    permission::AUDIT_MANAGE,
    permission::INTEGRATIONS_MANAGE,
];

/// The holders of each sensitive permission, by role and by grant by name. Those who watch the trail may
/// ask; nobody else is told who holds what.
pub async fn report(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
) -> laravel::Result<Result<PrivilegeReport, AnomalyRefusal>> {
    let watchers = ports.holders().holding(tenant, permission::AUDIT_VIEW).await?;
    if !watchers.contains(&actor.sub) {
        return Ok(Err(AnomalyRefusal::NotAllowed));
    }
    let held = ports.holders().privileges(tenant, &SENSITIVE_PERMISSIONS).await?;
    let mut people: Vec<u64> = held.iter().map(|one| one.user_id).collect();
    people.sort_unstable();
    people.dedup();
    let grants = ports.anomalies().grants_of(TenantScope::of(tenant), &people).await?;

    Ok(Ok(privilege_report(
        held,
        &grants,
        laravel::now().timestamp(),
        &SENSITIVE_PERMISSIONS,
    )))
}
