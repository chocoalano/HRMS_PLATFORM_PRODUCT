use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::ValidatesRequest;
use serde::Serialize;
use serde_json::json;

use crate::actions::access::permission;
use crate::actions::audit;
use crate::http::handlers::employees::allowed;
use crate::http::workspace::Workspace;
use crate::models::{Employee, EmployeeStatus};

/// What a person may change of their own record. Nothing else is declared, so nothing else of what
/// a request carries can reach the record.
#[laravel::input(fills = Employee)]
pub struct ProfileForm {
    #[validate(
        max_length(32).message(":Attribute paling banyak :max karakter."),
        label = "Telepon"
    )]
    phone: Option<String>,
    #[validate(
        max_length(500).message(":Attribute paling banyak :max karakter."),
        label = "Alamat"
    )]
    address: Option<String>,
}

impl ValidatesRequest for ProfileForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        allowed(request, permission::SELF_UPDATE).await
    }
}

/// A person's own record as their page shows it: no ids, no tenant, no deletion mark.
#[derive(Serialize)]
struct ProfileView {
    employee_number: String,
    full_name: String,
    email: Option<String>,
    phone: Option<String>,
    birth_date: Option<Date>,
    gender: Option<String>,
    department: Option<String>,
    position: Option<String>,
    hire_date: Option<Date>,
    status: EmployeeStatus,
    address: Option<String>,
}

impl From<Employee> for ProfileView {
    fn from(employee: Employee) -> Self {
        Self {
            employee_number: employee.employee_number,
            full_name: employee.full_name,
            email: employee.email,
            phone: employee.phone,
            birth_date: employee.birth_date,
            gender: employee.gender,
            department: employee.department,
            position: employee.position,
            hire_date: employee.hire_date,
            status: employee.status,
            address: employee.address,
        }
    }
}

pub async fn show(workspace: Workspace) -> laravel::Result<Page> {
    workspace.authorize(permission::SELF_VIEW).await?;

    Ok(inertia::render(
        "profiles/Show",
        props! {
            tenant => workspace.tenant.sso_tenant_id.clone(),
            employee => own(&workspace).await?.map(ProfileView::from),
            can_update => workspace.can(permission::SELF_UPDATE).await?,
        },
    ))
}

pub async fn update(workspace: Workspace, Valid(form): Valid<ProfileForm>) -> laravel::Result<Redirect> {
    let mut employee = own(&workspace).await?.or_abort(404)?;

    let fields: Vec<&str> = [
        ("phone", employee.phone != form.phone),
        ("address", employee.address != form.address),
    ]
    .into_iter()
    .filter_map(|(name, changed)| changed.then_some(name))
    .collect();
    if !fields.is_empty() {
        db::transaction(async |_| {
            update!(employee { ..&form }).await?;

            audit::record(
                &workspace.tenant,
                Some(&workspace.user),
                "profile.updated",
                &employee.employee_number,
                json!({ "fields": fields }),
            )
            .await
        })
        .await?;
    }
    inertia::flash("toast", "Profil diperbarui.")?;

    Ok(Redirect::to("/profile").status(303))
}

/// The record linked to the person in the active tenant. It is the only one a person ever reaches
/// here: the person comes from the session and the tenant from the workspace, never from a request.
async fn own(workspace: &Workspace) -> laravel::Result<Option<Employee>> {
    Employee::query()
        .filter(Employee::in_tenant(workspace.tenant.id) & Employee::user_id.eq(workspace.user.id))
        .first()
        .await
}
