//! Carries out one named operation of the platform's support staff, through the use cases the
//! screens use. It is given the tenant and the actor by the route that admitted the order, and works
//! inside the tenant's database.

use super::{add_role, grant_permission, remove_role, revoke_access, revoke_permission};
use crate::domains::employees::application::commands::SupportCommand;
use crate::domains::employees::application::ports::Ports;
use crate::domains::employees::application::services::manage_permissions;
use crate::domains::employees::domain::repositories::EmployeeRepository;
use crate::domains::employees::domain::{Employee, Member, SupportOutcome, SupportRefusal};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

pub async fn run(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    command: SupportCommand,
) -> laravel::Result<Result<SupportOutcome, SupportRefusal>> {
    match command {
        SupportCommand::AddRole { employee_number, role } => {
            add_role::run(ports, tenant, actor, &employee_number, &role).await
        }
        SupportCommand::RemoveRole { employee_number, role } => {
            remove_role::run(ports, tenant, actor, &employee_number, &role).await
        }
        SupportCommand::GrantPermission {
            employee_number,
            permission,
        } => grant_permission::run(ports, tenant, actor, &employee_number, &permission).await,
        SupportCommand::RevokePermission {
            employee_number,
            permission,
        } => revoke_permission::run(ports, tenant, actor, &employee_number, &permission).await,
        SupportCommand::RevokeAccess { employee_number } => {
            revoke_access::run(ports, tenant, actor, &employee_number).await
        }
    }
}

/// The live employee of this tenant with the number. Someone of another tenant, or removed, is not one.
pub(super) async fn employee(
    ports: &impl Ports,
    tenant: &Tenant,
    number: &str,
) -> laravel::Result<Result<Employee, SupportRefusal>> {
    let found = ports
        .employees()
        .by_numbers(TenantScope::of(tenant), vec![number.to_owned()])
        .await?;

    Ok(found
        .into_iter()
        .find(|employee| employee.deleted_at.is_none() && employee.employee_number == number)
        .ok_or(SupportRefusal::UnknownEmployee))
}

/// The person the employee's account is, when they are a member of the tenant.
pub(super) async fn member(
    ports: &impl Ports,
    tenant: &Tenant,
    number: &str,
) -> laravel::Result<Result<Member, SupportRefusal>> {
    let employee = match employee(ports, tenant, number).await? {
        Ok(employee) => employee,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let Some(user_id) = employee.user_id else {
        return Ok(Err(SupportRefusal::NoAccount));
    };

    Ok(manage_permissions::find(ports, tenant, user_id)
        .await?
        .ok_or(SupportRefusal::NoAccount))
}

/// What a step to someone's roles or permissions came to.
pub(super) fn outcome(changed: bool, done: &'static str, already: &'static str) -> SupportOutcome {
    SupportOutcome {
        changed,
        summary: if changed { done } else { already },
    }
}
