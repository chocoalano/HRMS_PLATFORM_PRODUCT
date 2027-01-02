//! Takes an employee's login access away, as the screen's button does: the same checks, the same
//! queued revocation, the same entry in the trail.

use super::catalog::employee;
use crate::domains::employees::application::ports::Ports;
use crate::domains::employees::application::services::{link_account as linking, manage_access};
use crate::domains::employees::domain::{SupportOutcome, SupportRefusal};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

pub async fn run(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee_number: &str,
) -> laravel::Result<Result<SupportOutcome, SupportRefusal>> {
    let employee = match employee(ports, tenant, employee_number).await? {
        Ok(employee) => employee,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let sub = linking::account_of(ports, &employee).await?.map(|account| account.sub);
    if sub.is_none() && employee.email.is_none() {
        return Ok(Err(SupportRefusal::AccessNotRevocable));
    }
    let free = manage_access::not_held_by_others(
        ports,
        TenantScope::of(tenant),
        employee.id,
        sub.as_deref(),
        employee.email.as_deref(),
    )
    .await?;
    if free == (None, None) {
        return Ok(Err(SupportRefusal::AccessNotRevocable));
    }
    manage_access::revoke(ports, tenant, actor, &employee, sub).await?;

    Ok(Ok(SupportOutcome {
        changed: true,
        summary: "Pencabutan akses diproses.",
    }))
}
