use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::json;

use super::{EmployeeStatus, Snapshot};

/// An employee record owned by HR. Deleting one only sets `deleted_at`, and its number stays taken.
#[derive(Clone, Debug)]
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
    pub status: EmployeeStatus,
    pub address: Option<String>,
    /// The account this employee signs in with, once linked.
    pub user_id: Option<u64>,
    /// The platform's branch they work at, and its name when they were put there. Only an
    /// employment change sets it.
    pub branch_id: Option<u64>,
    pub branch: Option<String>,
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What HR writes about an employee, from the form or a file. The tenant, the linked account and
/// the deletion mark are not here, so neither can set them.
#[derive(Clone, Debug)]
pub struct EmployeeDetails {
    pub employee_number: String,
    pub full_name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub birth_date: Option<Date>,
    pub gender: Option<String>,
    pub department: Option<String>,
    pub position: Option<String>,
    pub hire_date: Option<Date>,
    pub status: EmployeeStatus,
    pub address: Option<String>,
}

impl Employee {
    /// The record itself, for the audit trail to fingerprint: what HR keeps and who may see it.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot::new(json!({
            "employee_number": self.employee_number,
            "full_name": self.full_name,
            "email": self.email,
            "phone": self.phone,
            "birth_date": self.birth_date.map(|date| date.to_string()),
            "gender": self.gender,
            "department": self.department,
            "position": self.position,
            "hire_date": self.hire_date.map(|date| date.to_string()),
            "status": self.status,
            "address": self.address,
            "branch": self.branch,
            "user_id": self.user_id,
        }))
    }
}

/// The record's details as they stand, to change some of them.
impl From<&Employee> for EmployeeDetails {
    fn from(employee: &Employee) -> Self {
        let employee = employee.clone();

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

impl EmployeeDetails {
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
/// is the whole name, in any case.
#[derive(Clone, Debug, Default)]
pub struct EmployeeCriteria {
    pub q: Option<String>,
    pub status: Option<EmployeeStatus>,
    pub department: Option<String>,
}
