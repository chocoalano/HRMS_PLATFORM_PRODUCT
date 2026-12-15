//! Who approves in a manager's place while they are away.

use laravel::db;
use serde_json::json;

use crate::domains::organization::application::ports::{Journal, People, Ports};
use crate::domains::organization::domain::repositories::{ReportingRepository, StructureRepository};
use crate::domains::organization::domain::{
    AuditAction, AuditEntry, Delegation, DelegationRefusal, NewDelegation, Person,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

pub type Outcome = laravel::Result<Result<(), DelegationRefusal>>;

pub async fn all(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Delegation>> {
    ports.reporting().delegations(scope).await
}

/// The person the account signs in as here, if a record is linked to it.
pub async fn person_of(ports: &impl Ports, scope: TenantScope, user_id: u64) -> laravel::Result<Option<Person>> {
    let people = ports.people().all(scope).await?;

    Ok(people
        .into_iter()
        .find(|person| person.user_id == Some(user_id) && !person.has_left))
}

pub async fn add(ports: &impl Ports, tenant: &Tenant, actor: &User, delegation: NewDelegation) -> Outcome {
    let scope = TenantScope::of(tenant);
    if delegation.manager_id == delegation.delegate_id {
        return Ok(Err(DelegationRefusal::Itself));
    }
    if delegation.ends_on < delegation.starts_on {
        return Ok(Err(DelegationRefusal::BadPeriod));
    }

    db::transaction(async |_| {
        ports.structure().lock(scope).await?;
        let people = ports.people().all(scope).await?;
        let here = |id: u64| people.iter().any(|person| person.id == id && !person.has_left);
        if !here(delegation.manager_id) || !here(delegation.delegate_id) {
            return Ok(Err(DelegationRefusal::Gone));
        }
        let taken = ports.reporting().delegations(scope).await?.iter().any(|kept| {
            !kept.revoked
                && kept.manager_id == delegation.manager_id
                && kept.starts_on <= delegation.ends_on
                && delegation.starts_on <= kept.ends_on
        });
        if taken {
            return Ok(Err(DelegationRefusal::Overlap));
        }

        let kept = ports.reporting().add_delegation(scope, &delegation, &actor.sub).await?;
        record(ports, tenant, actor, AuditAction::Delegated, &kept).await?;

        Ok(Ok(()))
    })
    .await
}

pub async fn revoke(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> Outcome {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.structure().lock(scope).await?;
        let delegations = ports.reporting().delegations(scope).await?;
        let Some(delegation) = delegations.iter().find(|one| one.id == id && !one.revoked) else {
            return Ok(Err(DelegationRefusal::NotFound));
        };
        ports.reporting().revoke_delegation(scope, id).await?;
        record(ports, tenant, actor, AuditAction::DelegationRevoked, delegation).await?;

        Ok(Ok(()))
    })
    .await
}

async fn record(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    action: AuditAction,
    delegation: &Delegation,
) -> laravel::Result<()> {
    let entry = AuditEntry {
        action,
        subject: format!("employee:{}", delegation.manager_id),
        meta: json!({
            "delegation": delegation.id,
            "delegate": delegation.delegate_id,
            "starts_on": delegation.starts_on.to_string(),
            "ends_on": delegation.ends_on.to_string(),
        }),
    };

    ports.journal().audit(tenant, Some(actor), entry).await
}
