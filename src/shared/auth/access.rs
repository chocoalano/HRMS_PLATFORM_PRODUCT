//! What each person may do in a tenant. Permissions are global names; roles belong to one tenant,
//! which is the spatie team. The platform decides who may open HRMS and who administers it; this
//! module holds the rest.

use laravel::container::Inject;
use laravel::db;
use laravel::model::Model;
use spatie_permission::{Registrar, Subject, TeamRole};

use crate::shared::auth::User;
use crate::shared::tenancy::branch_access;
use crate::shared::tenancy::{Tenant, TenantScope, TenantUser};

const GUARD: &str = "web";

pub mod permission {
    pub const EMPLOYEES_VIEW: &str = "employees.view";
    pub const EMPLOYEES_CREATE: &str = "employees.create";
    pub const EMPLOYEES_UPDATE: &str = "employees.update";
    pub const EMPLOYEES_DELETE: &str = "employees.delete";
    pub const EMPLOYEES_IMPORT: &str = "employees.import";
    pub const EMPLOYEES_EXPORT: &str = "employees.export";
    pub const EMPLOYEES_INVITE: &str = "employees.invite";
    /// See and change identity, tax, insurance and bank numbers in full.
    pub const EMPLOYEES_SENSITIVE: &str = "employees.sensitive";
    pub const PERMISSIONS_MANAGE: &str = "permissions.manage";
    pub const SELF_VIEW: &str = "self.view";
    pub const SELF_UPDATE: &str = "self.update";
    /// See everyone's attendance. A manager sees their own reports' without it.
    pub const ATTENDANCE_VIEW: &str = "attendance.view";
    /// Keep the sites, the shifts and everyone's roster.
    pub const ATTENDANCE_MANAGE: &str = "attendance.manage";
    /// Decide corrections and flagged punches of anyone.
    pub const ATTENDANCE_APPROVE: &str = "attendance.approve";
    /// Keep the leave types and balances, and decide anyone's leave.
    pub const LEAVE_MANAGE: &str = "leave.manage";
    /// Keep the overtime rules, and decide anyone's overtime.
    pub const OVERTIME_MANAGE: &str = "overtime.manage";
    /// Keep salaries and grades, and run the payroll simulation.
    pub const PAYROLL_MANAGE: &str = "payroll.manage";
    /// Write, publish and withdraw the company's announcements.
    pub const ANNOUNCEMENTS_MANAGE: &str = "announcements.manage";
    /// Choose what is emailed and send again what failed.
    pub const NOTIFICATIONS_MANAGE: &str = "notifications.manage";

    pub const ALL: [&str; 19] = [
        EMPLOYEES_VIEW,
        EMPLOYEES_CREATE,
        EMPLOYEES_UPDATE,
        EMPLOYEES_DELETE,
        EMPLOYEES_IMPORT,
        EMPLOYEES_EXPORT,
        EMPLOYEES_INVITE,
        EMPLOYEES_SENSITIVE,
        PERMISSIONS_MANAGE,
        SELF_VIEW,
        SELF_UPDATE,
        ATTENDANCE_VIEW,
        ATTENDANCE_MANAGE,
        ATTENDANCE_APPROVE,
        LEAVE_MANAGE,
        OVERTIME_MANAGE,
        PAYROLL_MANAGE,
        ANNOUNCEMENTS_MANAGE,
        NOTIFICATIONS_MANAGE,
    ];
}

pub mod role {
    pub const EMPLOYEE: &str = "employee";
    pub const HR_OFFICER: &str = "hr_officer";
    pub const HR_MANAGER: &str = "hr_manager";

    pub const ALL: [&str; 3] = [EMPLOYEE, HR_OFFICER, HR_MANAGER];
}

/// The roles every tenant starts with and what each holds. `permissions.manage`, `employees.invite`
/// and `employees.sensitive` are in none of them: the first two come from the platform's admin role
/// or from an explicit grant, the last only from an explicit grant.
const DEFAULT_ROLES: [(&str, &[&str]); 3] = [
    (role::EMPLOYEE, &[permission::SELF_VIEW, permission::SELF_UPDATE]),
    (
        role::HR_OFFICER,
        &[
            permission::EMPLOYEES_VIEW,
            permission::EMPLOYEES_CREATE,
            permission::EMPLOYEES_UPDATE,
            permission::EMPLOYEES_IMPORT,
            permission::EMPLOYEES_EXPORT,
            permission::ATTENDANCE_VIEW,
            permission::ATTENDANCE_MANAGE,
            permission::LEAVE_MANAGE,
            permission::OVERTIME_MANAGE,
            permission::ANNOUNCEMENTS_MANAGE,
            permission::NOTIFICATIONS_MANAGE,
        ],
    ),
    (
        role::HR_MANAGER,
        &[
            permission::EMPLOYEES_VIEW,
            permission::EMPLOYEES_CREATE,
            permission::EMPLOYEES_UPDATE,
            permission::EMPLOYEES_DELETE,
            permission::EMPLOYEES_IMPORT,
            permission::EMPLOYEES_EXPORT,
            permission::ATTENDANCE_VIEW,
            permission::ATTENDANCE_MANAGE,
            permission::ATTENDANCE_APPROVE,
            permission::LEAVE_MANAGE,
            permission::OVERTIME_MANAGE,
            permission::PAYROLL_MANAGE,
            permission::ANNOUNCEMENTS_MANAGE,
            permission::NOTIFICATIONS_MANAGE,
        ],
    ),
];

/// Makes sure the permissions and the three default roles of a tenant exist. Safe to repeat and to
/// run twice at once: whoever loses a race for a row takes the winner's.
///
/// Do not call it inside a transaction: on Postgres a lost race would abort that transaction.
pub async fn ensure_tenant(tenant: &Tenant) -> laravel::Result<()> {
    let registrar = registrar().await?;
    let team = tenant.id.to_string();

    for name in permission::ALL {
        settle(
            registrar.find_or_create_permission(name, GUARD).await,
            registrar.find_permission(name, GUARD).await,
        )?;
    }

    for (name, permissions) in DEFAULT_ROLES {
        let role = settle(
            registrar.find_or_create_role(name, GUARD, Some(&team)).await,
            registrar.find_role(name, GUARD, Some(&team)).await,
        )?;
        // Spatie reads what the role holds, then inserts what is missing with a plain INSERT, so a
        // request attaching the same set at the same moment can make this one hit the primary key
        // of `role_has_permissions`. That attempt rolls back whole; the second one finds the
        // winner's rows and has nothing left to add.
        once_more_on_race(|| async {
            registrar
                .role(&role)
                .await?
                .give_permissions_to(permissions.iter().copied())
                .await
        })
        .await?;
    }

    Ok(())
}

/// Gives a person the `employee` role of a tenant. Call it once, when they first reach the tenant:
/// calling it again would undo an administrator taking their roles away.
pub async fn grant_default_role(tenant: &Tenant, user: &User) -> laravel::Result<()> {
    registrar()
        .await?
        .user(subject(user, tenant))?
        .assign_role(role::EMPLOYEE)
        .await
}

/// Whether the person holds the permission in the tenant, through a role or a direct grant. A name
/// that does not exist is not held.
pub async fn can(user: &User, tenant: &Tenant, permission: &str) -> laravel::Result<bool> {
    registrar()
        .await?
        .user(subject(user, tenant))?
        .check_permission_to(permission)
        .await
}

/// Everyone who holds the permission in the tenant, among those the platform lets in: not left, not
/// deleted, not suspended and not limited to some branches, since what is addressed to holders
/// concerns the whole company. Asks for each person in turn. Call it inside `tenancy::run`.
pub async fn holders(tenant: &Tenant, permission: &str) -> laravel::Result<Vec<User>> {
    let members = User::query()
        .filter(User::deleted_at.is_null() & User::id.is_in(TenantUser::members(tenant.id)))
        .filter(User::suspended.eq(false))
        .order_by(User::id.asc())
        .get()
        .await?;
    let restricted = branch_access::restricted_users(TenantScope::of(tenant)).await?;
    let mut holders = Vec::new();
    for user in members {
        if !restricted.contains(&user.id) && can(&user, tenant, permission).await? {
            holders.push(user);
        }
    }

    Ok(holders)
}

/// The names of the roles a person has in the tenant, sorted.
pub async fn roles(user: &User, tenant: &Tenant) -> laravel::Result<Vec<String>> {
    let registrar = registrar().await?;
    let mut names = registrar.user(subject(user, tenant))?.get_role_names().await?;
    names.sort();

    Ok(names)
}

/// The permissions granted to a person directly in the tenant, apart from what their roles hold.
pub async fn direct_permissions(user: &User, tenant: &Tenant) -> laravel::Result<Vec<String>> {
    let registrar = registrar().await?;
    let mut names = registrar.user(subject(user, tenant))?.get_permission_names().await?;
    names.sort();

    Ok(names)
}

/// Replaces the roles and direct permissions a person has in this tenant, and only this tenant.
/// Names that are not a default role or a known permission are left out.
pub async fn sync_access(
    user: &User,
    tenant: &Tenant,
    roles: &[String],
    permissions: &[String],
) -> laravel::Result<()> {
    ensure_tenant(tenant).await?;

    replace_access(user, tenant, roles, permissions).await
}

/// What `sync_access` does once the tenant is set up. It may run inside a transaction, which
/// `ensure_tenant` may not: call that first.
pub async fn replace_access(
    user: &User,
    tenant: &Tenant,
    roles: &[String],
    permissions: &[String],
) -> laravel::Result<()> {
    let roles = known(roles, &role::ALL);
    let permissions = known(permissions, &permission::ALL);
    let registrar = registrar().await?;
    let person = registrar.user(subject(user, tenant))?;

    db::transaction(async |_| {
        person.sync_roles(roles).await?;
        person.sync_permissions(permissions).await
    })
    .await
}

fn known(names: &[String], allowed: &[&str]) -> Vec<String> {
    let mut kept: Vec<String> = names
        .iter()
        .filter(|name| allowed.contains(&name.as_str()))
        .cloned()
        .collect();
    kept.sort();
    kept.dedup();

    kept
}

/// Runs `attempt`; if it lost a race (a unique violation), runs it once more. The attempt must be
/// a whole transaction of its own, since on Postgres a violation aborts the transaction it is in.
#[doc(hidden)]
pub async fn once_more_on_race<T, F, Fut>(mut attempt: F) -> laravel::Result<T>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = laravel::Result<T>>,
{
    match attempt().await {
        Err(error) if db::is_unique_violation(&error) => attempt().await,
        other => other,
    }
}

/// The row created, or after losing a race to create it, the one the winner created.
fn settle<T>(created: laravel::Result<T>, found: laravel::Result<T>) -> laravel::Result<T> {
    match created {
        Err(error) if db::is_unique_violation(&error) => found,
        other => other,
    }
}

fn subject(user: &User, tenant: &Tenant) -> Subject {
    Subject::new(User::META.morph, user.id, GUARD).for_team(tenant.id)
}

async fn registrar() -> laravel::Result<Inject<Registrar<TeamRole>>> {
    laravel::resolve::<Registrar<TeamRole>>().await
}
