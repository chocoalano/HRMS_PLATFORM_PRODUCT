use laravel::db;
use serde_json::json;

use crate::domains::employees::application::ports::{Journal, Ports};
use crate::domains::employees::domain::repositories::{AccountDirectory, EmployeeRepository};
use crate::domains::employees::domain::{Account, AuditAction, AuditEntry, Employee, LinkRefusal};
use crate::shared::auth::User;
use crate::shared::tenancy::{self, Tenant, TenantScope};

/// The most people the screen that links an account offers.
pub const CANDIDATE_LIMIT: u64 = 200;

/// Links the account to the employee of each tenant whose email it shares, and returns how many
/// were linked. `tenant_ids` are the tenants the platform lets the account into; others are never
/// looked at. Only a verified, live account links, only an employee nobody holds yet, and only in a
/// tenant where the account has no employee yet. A terminated record is never linked: a company
/// address handed on to a new hire must not give them a leaver's record. Of several employees with
/// the same email the one with the lowest id among records that are not terminated is taken.
pub async fn link_by_email(ports: &impl Ports, user: &User, tenant_ids: &[u64]) -> laravel::Result<u64> {
    if !user.email_verified || user.deleted_at.is_some() || user.email.trim().is_empty() {
        return Ok(0);
    }
    let email = user.email.trim().to_lowercase();

    let mut tenant_ids = tenant_ids.to_vec();
    tenant_ids.sort_unstable();
    tenant_ids.dedup();

    let mut linked = 0;
    for tenant_id in tenant_ids {
        let tenant = ports.accounts().tenant(tenant_id).await?;
        // One tenant whose database isn't ready must not stop the person from signing in.
        match tenancy::run(&tenant, async || link_in(ports, &tenant, user.id, &email).await).await {
            Ok(true) => linked += 1,
            Ok(false) => {}
            Err(error) => laravel::report(error),
        }
    }

    Ok(linked)
}

/// What `link_by_email` does within one tenant's database.
async fn link_in(ports: &impl Ports, tenant: &Tenant, user_id: u64, email: &str) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);
    if ports.employees().holds_account(scope, user_id).await? {
        return Ok(false);
    }

    match ports.employees().unlinked_with_email(scope, email, user_id).await? {
        Some(mut employee) => link_and_record(ports, tenant, &mut employee, user_id).await,
        None => Ok(false),
    }
}

/// Links a freshly saved employee to the account that has its email: verified, not deleted, a person
/// of the employee's own tenant, and without an employee there yet. When no account or several
/// qualify, or the employee is terminated, the employee is left alone.
pub async fn link_new(ports: &impl Ports, tenant: &Tenant, employee: &mut Employee) -> laravel::Result<()> {
    let Some(email) = employee.email.as_deref().map(|email| email.trim().to_lowercase()) else {
        return Ok(());
    };
    if employee.user_id.is_some() || email.is_empty() || employee.deleted_at.is_some() || employee.status.has_left() {
        return Ok(());
    }

    let scope = TenantScope::of(tenant);
    let mut fitting = Vec::new();
    for account in ports.accounts().verified_with_email(&email).await? {
        if ports.accounts().is_member(scope, account.id).await?
            && !ports.employees().holds_account(scope, account.id).await?
            && !ports.employees().was_unlinked(scope, employee.id, account.id).await?
        {
            fitting.push(account);
        }
    }

    if let [account] = fitting.as_slice() {
        link_and_record(ports, tenant, employee, account.id).await?;
    }

    Ok(())
}

/// Gives the employee this account if the record still has none and is not deleted, and says
/// whether it did: an account is never moved. Callers record the change and check that the
/// account belongs to the tenant.
pub async fn link(
    ports: &impl Ports,
    scope: TenantScope,
    employee: &mut Employee,
    user_id: u64,
) -> laravel::Result<bool> {
    if !ports.employees().attach_account(scope, employee.id, user_id).await? {
        return Ok(false);
    }
    employee.user_id = Some(user_id);

    Ok(true)
}

/// Takes the account off the employee if the record still holds the one it held when it was read,
/// and says whether it did: a link someone made since stays.
pub async fn unlink(ports: &impl Ports, scope: TenantScope, employee: &mut Employee) -> laravel::Result<bool> {
    let Some(user_id) = employee.user_id else {
        return Ok(false);
    };
    if !ports.employees().detach_account(scope, employee.id, user_id).await? {
        return Ok(false);
    }
    employee.user_id = None;

    Ok(true)
}

/// The people of the tenant an account could be linked to by hand: still let in by the platform,
/// not deleted, not linked to an employee of the tenant yet.
pub async fn candidates(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Account>> {
    // Accounts are central and employees are the tenant's, so the ids already taken are read first.
    let taken = ports.employees().linked_accounts(scope).await?;

    ports.accounts().members_except(scope, taken, CANDIDATE_LIMIT).await
}

/// The person if they may be linked to an employee of the tenant, `None` for anyone else: someone of
/// another tenant, a deleted account, one that does not exist, or one that already has an employee.
pub async fn available(ports: &impl Ports, scope: TenantScope, user_id: u64) -> laravel::Result<Option<Account>> {
    let taken = ports.employees().linked_accounts(scope).await?;

    ports.accounts().member_except(scope, taken, user_id).await
}

/// The account of an employee, when it is linked and still exists.
pub async fn account_of(ports: &impl Ports, employee: &Employee) -> laravel::Result<Option<Account>> {
    match employee.user_id {
        Some(user_id) => ports.accounts().find(user_id).await,
        None => Ok(None),
    }
}

/// Links the account HR picked to the employee, with its audit event.
pub async fn link_chosen(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &mut Employee,
    user_id: u64,
) -> laravel::Result<Result<(), LinkRefusal>> {
    if employee.user_id.is_some() {
        return Ok(Err(LinkRefusal::AlreadyLinked));
    }
    let scope = TenantScope::of(tenant);
    // Everyone this refuses gets the same answer, so it never says who exists in another tenant.
    let Some(account) = available(ports, scope, user_id).await? else {
        return Ok(Err(LinkRefusal::Unavailable));
    };

    let linked = db::transaction(async |_| {
        // Someone linked the employee in the meantime.
        if !link(ports, scope, employee, account.id).await? {
            return Ok(Err(LinkRefusal::AlreadyLinked));
        }
        record_link(
            ports,
            tenant,
            Some(actor),
            AuditAction::AccountLinked,
            employee,
            account.id,
            json!({ "user_id": account.id }),
        )
        .await?;

        Ok(Ok(()))
    })
    .await;

    match linked {
        // Someone linked the account to another employee in the meantime.
        Err(error) if db::is_unique_violation(&error) => Ok(Err(LinkRefusal::Unavailable)),
        other => other,
    }
}

/// Takes the account off the employee by hand, and says whether anything happened.
pub async fn unlink_chosen(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &mut Employee,
) -> laravel::Result<bool> {
    let Some(user_id) = employee.user_id else {
        return Ok(false);
    };

    db::transaction(async |_| {
        // Someone changed the link in the meantime; theirs stays and nothing happened here.
        let scope = TenantScope::of(tenant);
        if !unlink(ports, scope, employee).await? {
            return Ok(false);
        }
        ports.employees().remember_unlinked(scope, employee.id, user_id).await?;
        record_link(
            ports,
            tenant,
            Some(actor),
            AuditAction::AccountUnlinked,
            employee,
            user_id,
            json!({ "user_id": user_id }),
        )
        .await?;

        Ok(true)
    })
    .await
}

/// Takes a deleted account off the tenant's employees. Call it inside the tenant's scope.
pub async fn release(ports: &impl Ports, tenant: &Tenant, user_id: u64) -> laravel::Result<()> {
    db::transaction(async |_| {
        let released = ports
            .employees()
            .release_account(TenantScope::of(tenant), user_id)
            .await?;
        for employee in released {
            let meta = json!({ "user_id": user_id, "reason": "account_deleted" });
            record_link(
                ports,
                tenant,
                None,
                AuditAction::AccountUnlinked,
                &employee,
                user_id,
                meta,
            )
            .await?;
        }

        Ok(())
    })
    .await
}

/// An automatic link with its audit event, together. Losing a race for the account to someone else
/// is not an error: the employee simply stays unlinked.
async fn link_and_record(
    ports: &impl Ports,
    tenant: &Tenant,
    employee: &mut Employee,
    user_id: u64,
) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);
    let linked = db::transaction(async |_| {
        if !ports.employees().attach_account(scope, employee.id, user_id).await? {
            return Ok(false);
        }
        record_link(
            ports,
            tenant,
            None,
            AuditAction::AccountLinked,
            employee,
            user_id,
            json!({ "user_id": user_id }),
        )
        .await?;

        Ok(true)
    })
    .await;

    match linked {
        Ok(true) => {
            employee.user_id = Some(user_id);
            Ok(true)
        }
        Ok(false) => Ok(false),
        Err(error) if db::is_unique_violation(&error) => Ok(false),
        Err(error) => Err(error),
    }
}

/// An account link is who may see the record, not a change to it: it is audited and not published.
async fn record_link(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    action: AuditAction,
    employee: &Employee,
    user_id: u64,
    meta: serde_json::Value,
) -> laravel::Result<()> {
    let linked_to = |account| {
        Employee {
            user_id: account,
            ..employee.clone()
        }
        .snapshot()
    };
    let (before, after) = match action {
        AuditAction::AccountUnlinked => (linked_to(Some(user_id)), linked_to(None)),
        _ => (linked_to(None), linked_to(Some(user_id))),
    };
    let entry = AuditEntry {
        action,
        subject: employee.employee_number.clone(),
        meta,
        before: Some(before),
        after: Some(after),
    };

    ports.journal().audit(tenant, actor, entry).await
}
