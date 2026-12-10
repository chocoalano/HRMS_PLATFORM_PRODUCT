use std::collections::HashMap;

use laravel::db::{self, Builder};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{ValidatesRequest, invalid};
use serde::Serialize;
use serde_json::json;

use crate::actions::access::{self, permission, role};
use crate::actions::audit;
use crate::http::handlers::employees::allowed;
use crate::http::workspace::Workspace;
use crate::models::{Employee, TenantUser, User};

const PER_PAGE: u64 = 50;
const UNKNOWN_ROLE: &str = "Peran yang dipilih tidak dikenal.";
const UNKNOWN_PERMISSION: &str = "Izin yang dipilih tidak dikenal.";
const MANAGE_ONLY_BY_ADMINS: &str = "Hanya admin platform yang boleh mengubah izin kelola izin.";

#[laravel::query]
pub struct Paging {
    #[validate(min_value(1))]
    page: Option<u32>,
}

/// The roles and direct permissions chosen for a person, and (read by `allowed`) the tenant the
/// page was opened for. A list left out is an empty one: a form with nothing ticked sends nothing.
#[laravel::input]
pub struct AccessForm {
    roles: Option<Vec<String>>,
    permissions: Option<Vec<String>>,
}

impl ValidatesRequest for AccessForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        allowed(request, permission::PERMISSIONS_MANAGE).await
    }
}

/// A person on the list, with the employee record linked to their account. `permissions` are the
/// ones granted directly, apart from the roles. `is_self` marks the one looking at the list.
#[derive(Serialize)]
struct PersonView {
    id: u64,
    name: String,
    email: String,
    roles: Vec<String>,
    permissions: Vec<String>,
    employee: Option<EmployeeSummary>,
    is_self: bool,
}

#[derive(Serialize)]
struct EmployeeSummary {
    employee_number: String,
    full_name: String,
}

pub async fn index(workspace: Workspace, Query(paging): Query<Paging>) -> laravel::Result<Page> {
    workspace.authorize(permission::PERMISSIONS_MANAGE).await?;

    let people = members(workspace.tenant.id)
        .order_by(User::name.asc())
        .order_by(User::id.asc())
        .paginate(PER_PAGE)
        .page(paging.page.map(u64::from))
        .await?;

    let ids: Vec<u64> = people.items().iter().map(|user| user.id).collect();
    let mut employees: HashMap<u64, Employee> = Employee::query()
        .filter(Employee::in_tenant(workspace.tenant.id) & Employee::user_id.is_in(ids))
        .get()
        .await?
        .into_iter()
        .filter_map(|employee| Some((employee.user_id?, employee)))
        .collect();
    let mut held = HashMap::new();
    for user in people.items() {
        let roles = access::roles(user, &workspace.tenant).await?;
        let permissions = access::direct_permissions(user, &workspace.tenant).await?;
        held.insert(user.id, (roles, permissions));
    }

    let people = people
        .map(|user| {
            let (roles, permissions) = held.remove(&user.id).unwrap_or_default();
            PersonView {
                roles,
                permissions,
                employee: employees.remove(&user.id).map(|employee| EmployeeSummary {
                    employee_number: employee.employee_number,
                    full_name: employee.full_name,
                }),
                is_self: user.id == workspace.user.id,
                id: user.id,
                name: user.name,
                email: user.email,
            }
        })
        .with_query_string();

    Ok(inertia::render(
        "people/Index",
        props! {
            tenant => workspace.tenant.sso_tenant_id.clone(),
            people => people,
            roles => role::ALL,
            permissions => permission::ALL,
        },
    ))
}

pub async fn edit(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
    workspace.authorize(permission::PERMISSIONS_MANAGE).await?;
    let person = find(&workspace, id).await?;
    refuse_own_unless_admin(&workspace, &person)?;

    Ok(inertia::render(
        "people/Edit",
        props! {
            tenant => workspace.tenant.sso_tenant_id.clone(),
            person => json!({ "id": person.id, "name": person.name, "email": person.email }),
            roles => access::roles(&person, &workspace.tenant).await?,
            permissions => access::direct_permissions(&person, &workspace.tenant).await?,
            available_roles => role::ALL,
            available_permissions => permission::ALL,
        },
    ))
}

pub async fn update(
    workspace: Workspace,
    Params(id): Params<u64>,
    Valid(form): Valid<AccessForm>,
) -> laravel::Result<Redirect> {
    let person = find(&workspace, id).await?;
    refuse_own_unless_admin(&workspace, &person)?;

    let roles_after = sorted(form.roles.unwrap_or_default());
    let permissions_after = sorted(form.permissions.unwrap_or_default());
    if roles_after.iter().any(|name| !role::ALL.contains(&name.as_str())) {
        invalid!(roles => UNKNOWN_ROLE);
    }
    if permissions_after
        .iter()
        .any(|name| !permission::ALL.contains(&name.as_str()))
    {
        invalid!(permissions => UNKNOWN_PERMISSION);
    }

    // Setting up the tenant may not happen inside the transaction below.
    access::ensure_tenant(&workspace.tenant).await?;
    let changed = db::transaction(async |_| {
        // Two saves for the same person take turns here, so the second judges what the first wrote...
        TenantUser::query()
            .filter(TenantUser::tenant_id.eq(workspace.tenant.id) & TenantUser::user_id.eq(person.id))
            .lock_for_update()
            .first()
            .await?;

        let roles_before = access::roles(&person, &workspace.tenant).await?;
        let permissions_before = access::direct_permissions(&person, &workspace.tenant).await?;
        let manage = permission::PERMISSIONS_MANAGE.to_owned();
        if !workspace.is_admin && permissions_before.contains(&manage) != permissions_after.contains(&manage) {
            invalid!(permissions => MANAGE_ONLY_BY_ADMINS);
        }
        if roles_before == roles_after && permissions_before == permissions_after {
            return Ok(false);
        }

        access::replace_access(&person, &workspace.tenant, &roles_after, &permissions_after).await?;
        audit::record(
            &workspace.tenant,
            Some(&workspace.user),
            "access.updated",
            &person.id.to_string(),
            json!({
                "roles_before": roles_before,
                "roles_after": roles_after,
                "permissions_before": permissions_before,
                "permissions_after": permissions_after,
            }),
        )
        .await?;

        Ok(true)
    })
    .await?;
    let toast = if changed {
        "Akses diperbarui."
    } else {
        "Tidak ada perubahan akses."
    };
    inertia::flash("toast", toast)?;

    Ok(Redirect::to("/people").status(303))
}

/// The people the platform lets into the tenant: not left, not deleted.
fn members(tenant_id: u64) -> Builder<User> {
    User::query().filter(User::deleted_at.is_null() & User::id.is_in(TenantUser::members(tenant_id)))
}

/// The person of the active tenant, or `404`. Someone of another tenant, who left it or was
/// deleted is answered like someone who never existed.
async fn find(workspace: &Workspace, id: u64) -> laravel::Result<User> {
    members(workspace.tenant.id)
        .filter(User::id.eq(id))
        .first_or_fail()
        .await
}

/// Stops with `403` when someone who manages permissions without being a platform administrator
/// opens their own access: they could widen it. An administrator may, or a tenant whose only
/// administrator holds no role yet could never be set up.
fn refuse_own_unless_admin(workspace: &Workspace, person: &User) -> laravel::Result<()> {
    laravel::abort_unless(workspace.is_admin || person.id != workspace.user.id, 403)
}

fn sorted(mut names: Vec<String>) -> Vec<String> {
    names.sort();
    names.dedup();

    names
}
