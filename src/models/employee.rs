use laravel::db::{self, Builder, Condition};
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::models::{Tenant, User};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum EmployeeStatus {
    Active,
    Inactive,
    Terminated,
}

/// An employee record owned by HR. Deleting one only sets `deleted_at`, and its number stays taken.
#[model]
pub struct Employee {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_number: String,
    pub full_name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub birth_date: Option<Date>,
    pub gender: Option<String>,
    pub department: Option<String>,
    pub position: Option<String>,
    pub hire_date: Option<Date>,
    #[default]
    pub status: EmployeeStatus,
    pub address: Option<String>,
    /// The account this employee signs in with, once linked.
    pub user_id: Option<u64>,
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub tenant: BelongsTo<Tenant>,
    #[belongs_to]
    pub user: BelongsTo<Option<User>>,
}

impl Employee {
    /// Employees of the tenant that have not been deleted. Every read of employees starts here, and
    /// the tenant comes from the active workspace, never from a request.
    pub fn in_tenant(tenant_id: u64) -> Condition {
        Employee::tenant_id.eq(tenant_id) & Employee::deleted_at.is_null()
    }

    /// The tenant's employees that match what the list page filters by, ordered by number.
    pub fn filtered(tenant_id: u64, filters: &EmployeeFilters) -> Builder<Employee> {
        let matching = filters.q.as_deref().filter(|term| !term.trim().is_empty()).map(|term| {
            Employee::employee_number.contains(term)
                | Employee::full_name.contains(term)
                | Employee::email.contains(term)
        });

        Employee::query()
            .filter(Employee::in_tenant(tenant_id))
            .filter(matching)
            .filter(filters.status.map(|status| Employee::status.eq(status)))
            .filter(
                filters
                    .department
                    .as_deref()
                    .map(|name| db::raw!("lower(department) = lower({name})")),
            )
            .order_by(Employee::employee_number.asc())
            .order_by(Employee::id.asc())
    }
}

/// What the form for a new employee and for a changed one submit, and what each row of an imported
/// file becomes, so both are held to the same rules. `tenant_id`, `user_id` and `deleted_at` are not
/// here, so neither a request nor a file can set them.
#[laravel::input(fills = Employee)]
pub struct EmployeeForm {
    #[validate(
        required.message(":Attribute wajib diisi."),
        max_length(32).message(":Attribute paling banyak :max karakter."),
        label = "Nomor karyawan"
    )]
    pub employee_number: String,
    #[validate(
        required.message(":Attribute wajib diisi."),
        max_length(160).message(":Attribute paling banyak :max karakter."),
        label = "Nama lengkap"
    )]
    pub full_name: String,
    #[transform(lowercase)]
    #[validate(
        email.message("Masukkan alamat email yang valid."),
        max_length(160).message(":Attribute paling banyak :max karakter."),
        label = "Email"
    )]
    pub email: Option<String>,
    #[validate(
        max_length(32).message(":Attribute paling banyak :max karakter."),
        label = "Telepon"
    )]
    pub phone: Option<String>,
    #[validate(invalid = "Tanggal lahir tidak valid.", label = "Tanggal lahir")]
    pub birth_date: Option<Date>,
    #[validate(
        one_of("male", "female").message("Jenis kelamin tidak valid."),
        label = "Jenis kelamin"
    )]
    pub gender: Option<String>,
    #[validate(
        max_length(120).message(":Attribute paling banyak :max karakter."),
        label = "Departemen"
    )]
    pub department: Option<String>,
    #[validate(
        max_length(120).message(":Attribute paling banyak :max karakter."),
        label = "Jabatan"
    )]
    pub position: Option<String>,
    #[validate(invalid = "Tanggal masuk tidak valid.", label = "Tanggal masuk")]
    pub hire_date: Option<Date>,
    #[validate(
        required.message(":Attribute wajib diisi."),
        invalid = "Status tidak valid.",
        label = "Status"
    )]
    pub status: EmployeeStatus,
    #[validate(
        max_length(500).message(":Attribute paling banyak :max karakter."),
        label = "Alamat"
    )]
    pub address: Option<String>,
}

impl EmployeeForm {
    /// The names of the fields whose value differs from the employee's.
    pub fn changes(&self, employee: &Employee) -> Vec<&'static str> {
        [
            ("employee_number", employee.employee_number != self.employee_number),
            ("full_name", employee.full_name != self.full_name),
            ("email", employee.email != self.email),
            ("phone", employee.phone != self.phone),
            ("birth_date", employee.birth_date != self.birth_date),
            ("gender", employee.gender != self.gender),
            ("department", employee.department != self.department),
            ("position", employee.position != self.position),
            ("hire_date", employee.hire_date != self.hire_date),
            ("status", employee.status != self.status),
            ("address", employee.address != self.address),
        ]
        .into_iter()
        .filter_map(|(name, changed)| changed.then_some(name))
        .collect()
    }
}

/// What the employee list is narrowed by. `q` looks in the number, name and email, and `department`
/// is the whole name, in any case. A bookmark that makes no sense falls back to showing everything.
#[laravel::query]
#[derive(Serialize)]
pub struct EmployeeFilters {
    #[validate(max_length(100))]
    pub q: Option<String>,
    pub status: Option<EmployeeStatus>,
    #[validate(max_length(120))]
    pub department: Option<String>,
    #[validate(min_value(1))]
    pub page: Option<u32>,
}
