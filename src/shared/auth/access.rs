//! What each person may do in a tenant. Permissions are global names; roles belong to one tenant,
//! which is the spatie team. The platform decides who may open HRMS and who administers it; this
//! module holds the rest.

use std::collections::HashSet;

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
    /// Keep the reimbursement categories, and decide anyone's claim or mark it paid.
    pub const REIMBURSEMENT_MANAGE: &str = "reimbursement.manage";
    /// Keep the cash advance policy, and decide, pay out and settle anyone's advance.
    pub const CASH_ADVANCE_MANAGE: &str = "cash_advance.manage";
    /// Lock a payroll period, which someone else prepared.
    pub const PAYROLL_LOCK: &str = "payroll.lock";
    /// Open a locked payroll period again, with a reason.
    pub const PAYROLL_REOPEN: &str = "payroll.reopen";
    /// Write, publish and withdraw the company's announcements.
    pub const ANNOUNCEMENTS_MANAGE: &str = "announcements.manage";
    /// Choose what is emailed and send again what failed.
    pub const NOTIFICATIONS_MANAGE: &str = "notifications.manage";
    /// Set where payroll is sent for the accounting system and the secret that signs it, and send
    /// again what failed. It is in no role: what it sets up sends salaries out of the application.
    pub const INTEGRATIONS_MANAGE: &str = "integrations.manage";
    /// Keep the rates of BPJS and PPh 21 and who is left out of which contribution, the holidays THR
    /// is paid for, and every employee's tax status.
    pub const STATUTORY_MANAGE: &str = "statutory.manage";
    /// Switch on earned wage access, set its terms and the provider it pays through, work the queue
    /// of withdrawals that failed or are not known, and read the company's exposure. It is in no
    /// role: switching it on says the company holds the licence and the provider agreement, and it
    /// sets where money is paid out.
    pub const EARNED_WAGE_MANAGE: &str = "earned_wage.manage";
    /// Ask for people to be hired, and see and change what one asked for.
    pub const ATS_REQUEST: &str = "ats.request";
    /// Recruit: see every requisition, open, hold and close them, and keep candidates.
    pub const ATS_RECRUIT: &str = "ats.recruit";
    /// Score the candidates one is assigned to.
    pub const ATS_EVALUATE: &str = "ats.evaluate";
    /// Keep recruitment for HR: decide anyone's requisition and change how many it is for.
    pub const ATS_MANAGE: &str = "ats.manage";
    /// Work the onboarding tasks one is given.
    pub const ONBOARDING_WORK: &str = "onboarding.work";
    /// Keep performance for the company: cycles, who takes part, competencies, shared goals, and
    /// answer anyone's goals. A manager needs nothing for their own team's.
    pub const PERFORMANCE_MANAGE: &str = "performance.manage";
    /// Keep learning for the company: courses, their lessons, who is assigned and how they get on.
    pub const LMS_MANAGE: &str = "lms.manage";
    /// See the figures of the catalog and run reports, within what one's role reaches.
    pub const ANALYTICS_VIEW: &str = "analytics.view";
    /// Certify metrics, name who owns them, keep the shared reports and the analytics settings.
    pub const ANALYTICS_MANAGE: &str = "analytics.manage";
    /// Ask for a report to be exported.
    pub const ANALYTICS_EXPORT: &str = "analytics.export";
    /// Read the audit trail, the export log and access findings. It is in no role.
    pub const AUDIT_VIEW: &str = "audit.view";
    /// Keep the audit retention rules and legal holds, write correction notes and handle findings.
    /// It is in no role.
    pub const AUDIT_MANAGE: &str = "audit.manage";

    pub const ALL: [&str; 38] = [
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
        REIMBURSEMENT_MANAGE,
        CASH_ADVANCE_MANAGE,
        PAYROLL_LOCK,
        PAYROLL_REOPEN,
        ANNOUNCEMENTS_MANAGE,
        NOTIFICATIONS_MANAGE,
        INTEGRATIONS_MANAGE,
        STATUTORY_MANAGE,
        EARNED_WAGE_MANAGE,
        ATS_REQUEST,
        ATS_RECRUIT,
        ATS_EVALUATE,
        ATS_MANAGE,
        ONBOARDING_WORK,
        PERFORMANCE_MANAGE,
        LMS_MANAGE,
        ANALYTICS_VIEW,
        ANALYTICS_MANAGE,
        ANALYTICS_EXPORT,
        AUDIT_VIEW,
        AUDIT_MANAGE,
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
/// or from an explicit grant, the last only from an explicit grant. So are `audit.view` and
/// `audit.manage`: whoever handles HR data does not audit themselves by being given a role.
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
            permission::REIMBURSEMENT_MANAGE,
            permission::ANNOUNCEMENTS_MANAGE,
            permission::NOTIFICATIONS_MANAGE,
            permission::ATS_REQUEST,
            permission::ATS_RECRUIT,
            permission::ANALYTICS_VIEW,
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
            permission::REIMBURSEMENT_MANAGE,
            permission::CASH_ADVANCE_MANAGE,
            permission::STATUTORY_MANAGE,
            permission::ANNOUNCEMENTS_MANAGE,
            permission::NOTIFICATIONS_MANAGE,
            permission::ATS_REQUEST,
            permission::ATS_RECRUIT,
            permission::ATS_MANAGE,
            permission::PERFORMANCE_MANAGE,
            permission::LMS_MANAGE,
            permission::ANALYTICS_VIEW,
            permission::ANALYTICS_MANAGE,
            permission::ANALYTICS_EXPORT,
        ],
    ),
];

/// What a default role holds. A name that is not one holds nothing.
pub fn role_permissions(name: &str) -> &'static [&'static str] {
    DEFAULT_ROLES
        .iter()
        .find(|(role, _)| *role == name)
        .map_or(&[], |(_, permissions)| permissions)
}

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

/// What reaches every record of the company, so that someone limited to branches never holds it.
pub fn company_wide(permission: &str) -> bool {
    use permission::{
        ANALYTICS_EXPORT, ANALYTICS_MANAGE, ATS_MANAGE, ATS_RECRUIT, AUDIT_MANAGE, AUDIT_VIEW, EARNED_WAGE_MANAGE,
        EMPLOYEES_EXPORT, EMPLOYEES_IMPORT, EMPLOYEES_INVITE, INTEGRATIONS_MANAGE, LMS_MANAGE, PAYROLL_LOCK,
        PAYROLL_MANAGE, PAYROLL_REOPEN, PERFORMANCE_MANAGE, PERMISSIONS_MANAGE, STATUTORY_MANAGE,
    };

    matches!(
        permission,
        PERMISSIONS_MANAGE
            | PAYROLL_MANAGE
            | PAYROLL_LOCK
            | PAYROLL_REOPEN
            | INTEGRATIONS_MANAGE
            | EARNED_WAGE_MANAGE
            | STATUTORY_MANAGE
            | ATS_MANAGE
            | ATS_RECRUIT
            | PERFORMANCE_MANAGE
            | LMS_MANAGE
            | EMPLOYEES_IMPORT
            | EMPLOYEES_EXPORT
            | EMPLOYEES_INVITE
            | ANALYTICS_MANAGE
            | ANALYTICS_EXPORT
            | AUDIT_VIEW
            | AUDIT_MANAGE
    )
}

/// Someone who holds a permission, with the employees they see when that is not everyone.
pub struct Holder {
    pub user: User,
    pub sees: branch_access::Seen,
}

/// Everyone who holds the permission in the tenant, among those the platform lets in: not left, not
/// deleted and not suspended, with those limited to some branches. Asks for each person in turn.
/// Call it inside `tenancy::run`.
pub async fn holders_anywhere(tenant: &Tenant, permission: &str) -> laravel::Result<Vec<Holder>> {
    let scope = TenantScope::of(tenant);
    let members = User::query()
        .filter(User::deleted_at.is_null() & User::id.is_in(TenantUser::members(tenant.id)))
        .filter(User::suspended.eq(false))
        .order_by(User::id.asc())
        .get()
        .await?;
    let admins: HashSet<u64> = TenantUser::query()
        .filter(TenantUser::tenant_id.eq(tenant.id) & TenantUser::is_admin.eq(true))
        .get()
        .await?
        .into_iter()
        .map(|member| member.user_id)
        .collect();
    let restricted = branch_access::restricted_users(scope).await?;
    let mut holders = Vec::new();
    for user in members {
        // As `Workspace::can` has it: administering HRMS gives the permissions, and is never
        // limited to branches.
        let admin = admins.contains(&user.id);
        if !(admin && permission == permission::PERMISSIONS_MANAGE) && !can(&user, tenant, permission).await? {
            continue;
        }
        let sees = if admin || !restricted.contains(&user.id) {
            None
        } else if company_wide(permission) {
            continue;
        } else {
            branch_access::seen_by(scope, user.id).await?
        };
        holders.push(Holder { user, sees });
    }

    Ok(holders)
}

/// Those who hold the permission over the whole company, for what concerns all of it.
pub async fn holders(tenant: &Tenant, permission: &str) -> laravel::Result<Vec<User>> {
    let anywhere = holders_anywhere(tenant, permission).await?;

    Ok(anywhere
        .into_iter()
        .filter(|one| one.sees.is_none())
        .map(|one| one.user)
        .collect())
}

/// Those who hold the permission over this employee: also whoever is limited to branches that
/// include them.
pub async fn holders_over(tenant: &Tenant, permission: &str, employee_id: u64) -> laravel::Result<Vec<User>> {
    let anywhere = holders_anywhere(tenant, permission).await?;

    Ok(anywhere
        .into_iter()
        .filter(|one| one.sees.as_ref().is_none_or(|sees| sees.contains(&employee_id)))
        .map(|one| one.user)
        .collect())
}

/// Those of these accounts who may not be told anything of the tenant now: suspended, deleted, or
/// no longer let into it.
pub async fn shut_out(scope: TenantScope, user_ids: Vec<u64>) -> laravel::Result<HashSet<u64>> {
    if user_ids.is_empty() {
        return Ok(HashSet::new());
    }
    let stopped = User::query()
        .filter(User::id.is_in(user_ids.clone()) & (User::suspended.eq(true) | !User::deleted_at.is_null()))
        .get()
        .await?;
    let revoked = TenantUser::query()
        .filter(TenantUser::tenant_id.eq(scope.id()) & TenantUser::user_id.is_in(user_ids))
        .filter(!TenantUser::revoked_at.is_null())
        .get()
        .await?;

    Ok(stopped
        .into_iter()
        .map(|user| user.id)
        .chain(revoked.into_iter().map(|member| member.user_id))
        .collect())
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

/// The accounts of a tenant that the platform has put aside, as far as HRMS knows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AccountCounts {
    /// Members whose account is suspended and not deleted.
    pub suspended: u64,
    /// Members whose account is deleted.
    pub deleted: u64,
}

/// How many of the people who have signed in to the tenant are suspended or deleted on the platform.
/// Those the platform no longer lists for the tenant are not counted.
pub async fn account_counts(scope: TenantScope) -> laravel::Result<AccountCounts> {
    let members = TenantUser::members(scope.id());
    let suspended = User::query()
        .filter(User::id.is_in(members.clone()) & User::suspended.eq(true) & User::deleted_at.is_null())
        .count()
        .await?;
    let deleted = User::query()
        .filter(User::id.is_in(members) & User::deleted_at.is_not_null())
        .count()
        .await?;

    Ok(AccountCounts { suspended, deleted })
}
