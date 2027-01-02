//! Takes one direct permission from an employee's account, as the permission screen would.

use super::catalog::{member, outcome};
use crate::domains::employees::application::ports::Ports;
use crate::domains::employees::application::services::manage_permissions::{self, Adjustment};
use crate::domains::employees::domain::{NOT_FOR_SUPPORT, SupportOutcome, SupportRefusal};
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::Tenant;

pub async fn run(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee_number: &str,
    name: &str,
) -> laravel::Result<Result<SupportOutcome, SupportRefusal>> {
    if NOT_FOR_SUPPORT.contains(&name) {
        return Ok(Err(SupportRefusal::NotForSupport));
    }
    if !permission::ALL.contains(&name) {
        return Ok(Err(SupportRefusal::UnknownPermission));
    }
    let person = match member(ports, tenant, employee_number).await? {
        Ok(person) => person,
        Err(refusal) => return Ok(Err(refusal)),
    };

    Ok(
        match manage_permissions::adjust(ports, tenant, actor, person.account.id, Adjustment::Revoke(name)).await? {
            Ok(changed) => Ok(outcome(changed, "Izin dicabut.", "Karyawan tidak memegang izin itu.")),
            Err(refusal) => Err(SupportRefusal::Permission(refusal)),
        },
    )
}
