use crate::actions::spreadsheet::{COLUMNS, safe_cell};
use crate::models::{Employee, EmployeeStatus};

/// The header and one row per employee, as text in the order of `COLUMNS`. Dates are `YYYY-MM-DD`,
/// the status and gender are what is stored, and what is missing is empty. Every value is made safe
/// for a spreadsheet, so the CSV and the xlsx hold the same text.
pub fn rows(employees: &[Employee]) -> Vec<Vec<String>> {
    let header = COLUMNS.iter().map(|name| (*name).to_owned()).collect();
    let body = employees.iter().map(|employee| {
        [
            employee.employee_number.as_str(),
            employee.full_name.as_str(),
            text(employee.email.as_deref()),
            text(employee.phone.as_deref()),
            &employee.birth_date.map(|date| date.to_string()).unwrap_or_default(),
            text(employee.gender.as_deref()),
            text(employee.department.as_deref()),
            text(employee.position.as_deref()),
            &employee.hire_date.map(|date| date.to_string()).unwrap_or_default(),
            status(employee.status),
            text(employee.address.as_deref()),
        ]
        .into_iter()
        .map(safe_cell)
        .collect()
    });

    std::iter::once(header).chain(body).collect()
}

fn text(value: Option<&str>) -> &str {
    value.unwrap_or_default()
}

fn status(status: EmployeeStatus) -> &'static str {
    match status {
        EmployeeStatus::Active => "active",
        EmployeeStatus::Inactive => "inactive",
        EmployeeStatus::Terminated => "terminated",
    }
}
