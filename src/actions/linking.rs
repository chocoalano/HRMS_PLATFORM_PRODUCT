use laravel::db::{self, Builder};
use laravel::model::update;
use serde_json::json;

use crate::actions::audit;
use crate::models::{Employee, EmployeeStatus, Tenant, TenantUser, User};

/// The most people the screen that links an account offers.
pub const CANDIDATE_LIMIT: u64 = 200;

/// Links the account to the employee of each tenant whose email it shares, and returns how many
/// were linked. `tenant_ids` are the tenants the platform lets the account into; others are never
/// looked at. Only a verified, live account links, only an employee nobody holds yet, and only in a
/// tenant where the account has no employee yet. A terminated record is never linked: a company
/// address handed on to a new hire must not give them a leaver's record. Of several employees with
/// the same email the one with the lowest id among records that are not terminated is taken.
pub async fn link_by_email(user: &User, tenant_ids: &[u64]) -> laravel::Result<u64> {
    if !user.email_verified || user.deleted_at.is_some() || user.email.trim().is_empty() {
        return Ok(0);
    }
    let email = user.email.trim().to_lowercase();

    let mut tenant_ids = tenant_ids.to_vec();
    tenant_ids.sort_unstable();
    tenant_ids.dedup();

    let mut linked = 0;
    for tenant_id in tenant_ids {
        if holds_employee(tenant_id, user.id).await? {
            continue;
        }
        let candidate = Employee::query()
            .filter(
                Employee::in_tenant(tenant_id)
                    & Employee::user_id.is_null()
                    & Employee::email.eq(email.as_str())
                    & Employee::status.ne(EmployeeStatus::Terminated),
            )
            .order_by(Employee::id.asc())
            .first()
            .await?;
        if let Some(mut employee) = candidate
            && link_and_record(&mut employee, user).await?
        {
            linked += 1;
        }
    }

    Ok(linked)
}

/// Links a freshly saved employee to the account that has its email: verified, not deleted, a person
/// of the employee's own tenant, and without an employee there yet. When no account or several
/// qualify, or the employee is terminated, the employee is left alone.
pub async fn link_new(employee: &mut Employee) -> laravel::Result<()> {
    let Some(email) = employee.email.as_deref().map(|email| email.trim().to_lowercase()) else {
        return Ok(());
    };
    if employee.user_id.is_some()
        || email.is_empty()
        || employee.deleted_at.is_some()
        || employee.status == EmployeeStatus::Terminated
    {
        return Ok(());
    }

    let accounts = User::query()
        .filter(User::deleted_at.is_null() & User::email_verified.eq(true) & db::raw!("lower(email) = {email}"))
        .get()
        .await?;
    let mut fitting = Vec::new();
    for account in accounts {
        let belongs = TenantUser::query()
            .filter(
                TenantUser::tenant_id.eq(employee.tenant_id)
                    & TenantUser::user_id.eq(account.id)
                    & TenantUser::revoked_at.is_null(),
            )
            .exists()
            .await?;
        if belongs && !holds_employee(employee.tenant_id, account.id).await? {
            fitting.push(account);
        }
    }

    if let [account] = fitting.as_slice() {
        link_and_record(employee, account).await?;
    }

    Ok(())
}

/// Gives the employee this account if the record still has none and is not deleted, and says
/// whether it did: an account is never moved. Callers record the change and check that the
/// account belongs to the tenant.
pub async fn link(employee: &mut Employee, user: &User) -> laravel::Result<bool> {
    if !attach(employee, user).await? {
        return Ok(false);
    }
    employee.user_id = Some(user.id);

    Ok(true)
}

/// Takes the account off the employee if the record still holds the one it held when it was read,
/// and says whether it did: a link someone made since stays.
pub async fn unlink(employee: &mut Employee) -> laravel::Result<bool> {
    let Some(user_id) = employee.user_id else {
        return Ok(false);
    };
    let changed = update!(Employee::query().filter(Employee::id.eq(employee.id) & Employee::user_id.eq(user_id)) {
        user_id: None::<u64>
    })
    .await?;
    if changed == 0 {
        return Ok(false);
    }
    employee.user_id = None;

    Ok(true)
}

/// The people of the tenant an account could be linked to by hand: still let in by the platform,
/// not deleted, not linked to an employee of the tenant yet.
pub async fn candidates(tenant_id: u64) -> laravel::Result<Vec<User>> {
    available_people(tenant_id)
        .order_by(User::name.asc())
        .order_by(User::id.asc())
        .limit(CANDIDATE_LIMIT)
        .get()
        .await
}

/// The person if they may be linked to an employee of the tenant, `None` for anyone else: someone of
/// another tenant, a deleted account, one that does not exist, or one that already has an employee.
pub async fn available(tenant_id: u64, user_id: u64) -> laravel::Result<Option<User>> {
    available_people(tenant_id).filter(User::id.eq(user_id)).first().await
}

/// The account of an employee, when it is linked and still exists.
pub async fn account_of(employee: &Employee) -> laravel::Result<Option<User>> {
    let Some(user_id) = employee.user_id else {
        return Ok(None);
    };

    User::query()
        .filter(User::id.eq(user_id) & User::deleted_at.is_null())
        .first()
        .await
}

fn available_people(tenant_id: u64) -> Builder<User> {
    let members = TenantUser::members(tenant_id);
    let linked = Employee::query()
        .filter(Employee::tenant_id.eq(tenant_id) & !Employee::user_id.is_null())
        .select_column(Employee::user_id);

    User::query().filter(User::deleted_at.is_null() & User::id.is_in(members) & User::id.is_not_in(linked))
}

/// Whether the account has an employee in the tenant, deleted ones included: the database allows
/// one per tenant.
async fn holds_employee(tenant_id: u64, user_id: u64) -> laravel::Result<bool> {
    Employee::query()
        .filter(Employee::tenant_id.eq(tenant_id) & Employee::user_id.eq(user_id))
        .exists()
        .await
}

/// Writes the link only if the employee is still free and not deleted.
async fn attach(employee: &Employee, user: &User) -> laravel::Result<bool> {
    let changed = update!(Employee::query().filter(
        Employee::id.eq(employee.id) & Employee::user_id.is_null() & Employee::deleted_at.is_null()
    ) {
        user_id: Some(user.id)
    })
    .await?;

    Ok(changed == 1)
}

/// An automatic link with its audit event, together. Losing a race for the account to someone else
/// is not an error: the employee simply stays unlinked.
async fn link_and_record(employee: &mut Employee, user: &User) -> laravel::Result<bool> {
    let linked = db::transaction(async |_| {
        if !attach(employee, user).await? {
            return Ok(false);
        }
        let tenant = Tenant::find_or_fail(employee.tenant_id).await?;
        audit::record(
            &tenant,
            None,
            "employee.account_linked",
            &employee.employee_number,
            json!({ "user_id": user.id }),
        )
        .await?;

        Ok(true)
    })
    .await;

    match linked {
        Ok(true) => {
            employee.user_id = Some(user.id);
            Ok(true)
        }
        Ok(false) => Ok(false),
        Err(error) if db::is_unique_violation(&error) => Ok(false),
        Err(error) => Err(error),
    }
}
