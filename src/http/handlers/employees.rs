use laravel::db;
use laravel::http::Method;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::{ValidatesRequest, invalid};
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::access::permission;
use crate::actions::{audit, linking};
use crate::http::workspace::Workspace;
use crate::models::{Employee, EmployeeFilters, EmployeeStatus};

const PER_PAGE: u64 = 25;
const NUMBER_TAKEN: &str = "Nomor karyawan sudah dipakai.";

/// What the form for a new employee and for a changed one submit. `tenant_id`, `user_id` and
/// `deleted_at` are not here, so no request can set them.
#[laravel::input(fills = Employee)]
pub struct EmployeeForm {
    #[validate(
        required.message(":Attribute wajib diisi."),
        max_length(32).message(":Attribute paling banyak :max karakter."),
        label = "Nomor karyawan"
    )]
    employee_number: String,
    #[validate(
        required.message(":Attribute wajib diisi."),
        max_length(160).message(":Attribute paling banyak :max karakter."),
        label = "Nama lengkap"
    )]
    full_name: String,
    #[transform(lowercase)]
    #[validate(
        email.message("Masukkan alamat email yang valid."),
        max_length(160).message(":Attribute paling banyak :max karakter."),
        label = "Email"
    )]
    email: Option<String>,
    #[validate(
        max_length(32).message(":Attribute paling banyak :max karakter."),
        label = "Telepon"
    )]
    phone: Option<String>,
    #[validate(invalid = "Tanggal lahir tidak valid.", label = "Tanggal lahir")]
    birth_date: Option<Date>,
    #[validate(
        one_of("male", "female").message("Jenis kelamin tidak valid."),
        label = "Jenis kelamin"
    )]
    gender: Option<String>,
    #[validate(
        max_length(120).message(":Attribute paling banyak :max karakter."),
        label = "Departemen"
    )]
    department: Option<String>,
    #[validate(
        max_length(120).message(":Attribute paling banyak :max karakter."),
        label = "Jabatan"
    )]
    position: Option<String>,
    #[validate(invalid = "Tanggal masuk tidak valid.", label = "Tanggal masuk")]
    hire_date: Option<Date>,
    #[validate(
        required.message(":Attribute wajib diisi."),
        invalid = "Status tidak valid.",
        label = "Status"
    )]
    status: EmployeeStatus,
    #[validate(
        max_length(500).message(":Attribute paling banyak :max karakter."),
        label = "Alamat"
    )]
    address: Option<String>,
}

impl ValidatesRequest for EmployeeForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        let needed = match *request.method() {
            Method::POST => permission::EMPLOYEES_CREATE,
            _ => permission::EMPLOYEES_UPDATE,
        };

        allowed(request, needed).await
    }
}

/// The request that deletes an employee. It carries nothing but the tenant the page was opened for,
/// which `allowed` reads.
#[laravel::input]
pub struct Removal {}

impl ValidatesRequest for Removal {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        allowed(request, permission::EMPLOYEES_DELETE).await
    }
}

/// The platform tenant a form was opened for, sent back in the field `tenant`.
#[laravel::input]
struct OpenedFor {
    tenant: Option<String>,
}

/// Judges a write before its fields are validated: someone who may not write is refused with `403`
/// whatever they send, and a form opened for another tenant with `409` even when its fields are
/// wrong, so that a correction sent from a stale tab can never reach the tenant chosen since.
pub(super) async fn allowed(request: &Request, needed: &str) -> laravel::Result<bool> {
    let workspace = request.extension::<Workspace>().or_abort(500)?;
    workspace.authorize(needed).await?;

    let opened_for = request.parse::<OpenedFor>().ok().and_then(|form| form.tenant);
    workspace.confirm(opened_for.as_deref().unwrap_or_default())?;

    Ok(true)
}

/// An employee as the pages show it. The tenant and the deletion mark stay on the server.
#[derive(Serialize)]
struct EmployeeView {
    id: u64,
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
    user_id: Option<u64>,
    created_at: Timestamp,
    updated_at: Timestamp,
}

impl From<Employee> for EmployeeView {
    fn from(employee: Employee) -> Self {
        Self {
            id: employee.id,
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
            user_id: employee.user_id,
            created_at: employee.created_at,
            updated_at: employee.updated_at,
        }
    }
}

pub async fn index(workspace: Workspace, Query(filters): Query<EmployeeFilters>) -> laravel::Result<Page> {
    workspace.authorize(permission::EMPLOYEES_VIEW).await?;

    let employees = Employee::filtered(workspace.tenant.id, &filters)
        .paginate(PER_PAGE)
        .page(filters.page.map(u64::from))
        .await?
        .map(EmployeeView::from)
        .with_query_string();

    Ok(inertia::render(
        "employees/Index",
        props! {
            tenant => workspace.tenant.sso_tenant_id.clone(),
            employees => employees,
            filters => filters,
            statuses => statuses(),
            can => abilities(&workspace).await?,
        },
    ))
}

pub async fn create(workspace: Workspace) -> laravel::Result<Page> {
    workspace.authorize(permission::EMPLOYEES_CREATE).await?;

    Ok(form_page(&workspace, None))
}

pub async fn store(workspace: Workspace, Valid(form): Valid<EmployeeForm>) -> laravel::Result<Redirect> {
    if number_taken(&workspace, &form.employee_number, None).await? {
        invalid!(employee_number => NUMBER_TAKEN);
    }

    let tenant_id = workspace.tenant.id;
    let created = db::transaction(async |_| {
        let mut employee = create!(Employee { tenant_id, ..&form }).await?;
        linking::link_new(&mut employee).await?;
        audit::record(
            &workspace.tenant,
            Some(&workspace.user),
            "employee.created",
            &employee.employee_number,
            json!({ "employee_number": employee.employee_number }),
        )
        .await?;

        Ok(employee)
    })
    .await;
    let employee = match created {
        Ok(employee) => employee,
        // Someone took the number between the check and the write.
        Err(error) if db::is_unique_violation(&error) => invalid!(employee_number => NUMBER_TAKEN),
        Err(error) => return Err(error),
    };
    inertia::flash("toast", "Karyawan ditambahkan.")?;

    Ok(Redirect::to(format!("/employees/{}", employee.id)).status(303))
}

pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
    workspace.authorize(permission::EMPLOYEES_VIEW).await?;
    let employee = find(&workspace, id).await?;
    let account = linking::account_of(&employee).await?;
    // Only someone who can link gets to see who could be linked.
    let candidates = if workspace.can(permission::EMPLOYEES_UPDATE).await? {
        let people = linking::candidates(workspace.tenant.id).await?;
        Some(
            people
                .into_iter()
                .map(|user| json!({ "id": user.id, "name": user.name, "email": user.email }))
                .collect::<Vec<_>>(),
        )
    } else {
        None
    };

    Ok(inertia::render(
        "employees/Show",
        props! {
            tenant => workspace.tenant.sso_tenant_id.clone(),
            account => account.map(|user| json!({ "id": user.id, "name": user.name, "email": user.email })),
            candidates => candidates,
            employee => EmployeeView::from(employee),
            can => abilities(&workspace).await?,
        },
    ))
}

pub async fn edit(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
    workspace.authorize(permission::EMPLOYEES_UPDATE).await?;
    let employee = find(&workspace, id).await?;

    Ok(form_page(&workspace, Some(employee)))
}

pub async fn update(
    workspace: Workspace,
    Params(id): Params<u64>,
    Valid(form): Valid<EmployeeForm>,
) -> laravel::Result<Redirect> {
    let mut employee = find(&workspace, id).await?;
    if number_taken(&workspace, &form.employee_number, Some(employee.id)).await? {
        invalid!(employee_number => NUMBER_TAKEN);
    }

    let fields = changed_fields(&employee, &form);
    if !fields.is_empty() {
        let saved = db::transaction(async |_| {
            update!(employee { ..&form }).await?;
            if fields.contains(&"email") {
                linking::link_new(&mut employee).await?;
            }

            audit::record(
                &workspace.tenant,
                Some(&workspace.user),
                "employee.updated",
                &employee.employee_number,
                json!({ "fields": fields }),
            )
            .await
        })
        .await;
        match saved {
            Ok(()) => {}
            Err(error) if db::is_unique_violation(&error) => invalid!(employee_number => NUMBER_TAKEN),
            Err(error) => return Err(error),
        }
    }
    inertia::flash("toast", "Perubahan disimpan.")?;

    Ok(Redirect::to(format!("/employees/{}", employee.id)).status(303))
}

pub async fn destroy(
    workspace: Workspace,
    Params(id): Params<u64>,
    Valid(_): Valid<Removal>,
) -> laravel::Result<Redirect> {
    let mut employee = find(&workspace, id).await?;

    // A deleted record lets go of its account, so the account can be linked to another record.
    let mut meta = json!({ "employee_number": employee.employee_number });
    if let Some(user_id) = employee.user_id {
        meta["user_id"] = json!(user_id);
    }
    db::transaction(async |_| {
        update!(employee {
            deleted_at: laravel::now().timestamp(),
            user_id: None::<u64>,
        })
        .await?;

        audit::record(
            &workspace.tenant,
            Some(&workspace.user),
            "employee.deleted",
            &employee.employee_number,
            meta,
        )
        .await
    })
    .await?;
    inertia::flash("toast", "Karyawan dihapus.")?;

    Ok(Redirect::to("/employees").status(303))
}

/// The employee of the active tenant, or `404`. One of another tenant, or one that was deleted, is
/// answered exactly like one that never existed.
pub(super) async fn find(workspace: &Workspace, id: u64) -> laravel::Result<Employee> {
    Employee::query()
        .filter(Employee::in_tenant(workspace.tenant.id) & Employee::id.eq(id))
        .first_or_fail()
        .await
}

/// Whether the number belongs to another employee of the tenant. A deleted employee keeps its
/// number, so deleted ones count.
async fn number_taken(workspace: &Workspace, number: &str, except: Option<u64>) -> laravel::Result<bool> {
    Employee::query()
        .filter(Employee::tenant_id.eq(workspace.tenant.id) & Employee::employee_number.eq(number))
        .filter(except.map(|id| Employee::id.ne(id)))
        .exists()
        .await
}

fn changed_fields(employee: &Employee, form: &EmployeeForm) -> Vec<&'static str> {
    [
        ("employee_number", employee.employee_number != form.employee_number),
        ("full_name", employee.full_name != form.full_name),
        ("email", employee.email != form.email),
        ("phone", employee.phone != form.phone),
        ("birth_date", employee.birth_date != form.birth_date),
        ("gender", employee.gender != form.gender),
        ("department", employee.department != form.department),
        ("position", employee.position != form.position),
        ("hire_date", employee.hire_date != form.hire_date),
        ("status", employee.status != form.status),
        ("address", employee.address != form.address),
    ]
    .into_iter()
    .filter_map(|(name, changed)| changed.then_some(name))
    .collect()
}

fn form_page(workspace: &Workspace, employee: Option<Employee>) -> Page {
    inertia::render(
        "employees/Form",
        props! {
            tenant => workspace.tenant.sso_tenant_id.clone(),
            employee => employee.map(EmployeeView::from),
            statuses => statuses(),
            genders => json!([
                { "value": "male", "label": "Laki-laki" },
                { "value": "female", "label": "Perempuan" },
            ]),
        },
    )
}

fn statuses() -> Value {
    json!([
        { "value": "active", "label": "Aktif" },
        { "value": "inactive", "label": "Tidak aktif" },
        { "value": "terminated", "label": "Berhenti" },
    ])
}

/// What the person may do with employees, for pages to show only the buttons that work. The server
/// checks again on every request.
async fn abilities(workspace: &Workspace) -> laravel::Result<Value> {
    Ok(json!({
        "create": workspace.can(permission::EMPLOYEES_CREATE).await?,
        "update": workspace.can(permission::EMPLOYEES_UPDATE).await?,
        "delete": workspace.can(permission::EMPLOYEES_DELETE).await?,
    }))
}
