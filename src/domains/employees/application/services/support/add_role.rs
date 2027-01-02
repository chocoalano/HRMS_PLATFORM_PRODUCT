//! Adds one default role to an employee's account, as the permission screen would.

use super::catalog::{member, outcome};
use crate::domains::employees::application::ports::Ports;
use crate::domains::employees::application::services::manage_permissions::{self, Adjustment};
use crate::domains::employees::domain::{SupportOutcome, SupportRefusal};
use crate::shared::auth::User;
use crate::shared::auth::access::role;
use crate::shared::tenancy::Tenant;

pub async fn run(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee_number: &str,
    name: &str,
) -> laravel::Result<Result<SupportOutcome, SupportRefusal>> {
    if !role::ALL.contains(&name) {
        return Ok(Err(SupportRefusal::UnknownRole));
    }
    let person = match member(ports, tenant, employee_number).await? {
        Ok(person) => person,
        Err(refusal) => return Ok(Err(refusal)),
    };

    Ok(
        match manage_permissions::adjust(ports, tenant, actor, person.account.id, Adjustment::AddRole(name)).await? {
            Ok(changed) => Ok(outcome(
                changed,
                "Peran ditambahkan.",
                "Karyawan sudah memegang peran itu.",
            )),
            Err(refusal) => Err(SupportRefusal::Permission(refusal)),
        },
    )
}
