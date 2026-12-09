use std::collections::{HashMap, HashSet};

use calamine::{ExcelDateTime, ExcelDateTimeType};
use laravel::db;
use laravel::model::{create, update};
use laravel::time::civil::Date;
use laravel::validation::{Validate, ValidationError};
use serde::Serialize;
use serde_json::json;

use crate::actions::spreadsheet::{COLUMNS, SheetRow};
use crate::actions::{audit, linking};
use crate::models::{Employee, EmployeeForm, EmployeeStatus, Tenant, TenantUser, User};

/// The most data rows one file may hold.
pub const MAX_ROWS: usize = 5_000;

/// How many employee numbers one lookup asks for, well below SQLite's limit on bound values.
const LOOKUP_CHUNK: usize = 500;
/// The `column` of a problem with the file as a whole.
const FILE: &str = "file";
const NUMBER: &str = "employee_number";

/// A problem found in an imported file: the row it is on (`0` for the file as a whole), the column
/// it is in (one of `COLUMNS`, or `file`), and what is wrong, in Indonesian.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RowError {
    pub row: usize,
    pub column: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Imported { created: usize, updated: usize },
    Rejected(Vec<RowError>),
}

/// Creates and updates the tenant's employees from the rows of a file, the header first, matching
/// them by employee number. Every row is checked before anything is written, with the rules of the
/// employee form: one wrong row and nothing is saved, and every problem is returned. Otherwise all
/// the rows, the links to accounts and one audit event are written in a single transaction.
pub async fn run(tenant: &Tenant, actor: &User, rows: Vec<SheetRow>) -> laravel::Result<Outcome> {
    let mut rows = rows.into_iter();
    let Some(header) = rows.next() else {
        return Ok(rejected(0, FILE, "File kosong."));
    };
    let positions = match positions(&header) {
        Ok(positions) => positions,
        Err(error) => return Ok(Outcome::Rejected(vec![error])),
    };
    let rows: Vec<SheetRow> = rows.collect();
    if rows.is_empty() {
        return Ok(rejected(0, FILE, "File tidak berisi baris data."));
    }
    if rows.len() > MAX_ROWS {
        return Ok(rejected(
            0,
            FILE,
            format!(
                "File berisi {} baris data, padahal paling banyak {MAX_ROWS} baris dapat diimpor sekaligus.",
                rows.len()
            ),
        ));
    }

    let rows: Vec<(usize, Cells)> = rows.iter().map(|row| (row.number, arrange(row, &positions))).collect();
    let mut existing = existing(tenant.id, &rows).await?;

    let mut errors = Vec::new();
    let mut forms = Vec::new();
    let mut first_rows: HashMap<&str, usize> = HashMap::new();
    for (row, cells) in &rows {
        let mut problems = Vec::new();
        let form = form(*row, cells.clone(), &mut problems).await?;

        let number = number(cells);
        if let Some(first) = first_rows.get(number) {
            problems.push(error(
                *row,
                NUMBER,
                format!("Nomor karyawan sudah dipakai di baris {first}."),
            ));
        } else if !number.is_empty() {
            first_rows.insert(number, *row);
            if existing
                .get(number)
                .is_some_and(|employee| employee.deleted_at.is_some())
            {
                problems.push(error(
                    *row,
                    NUMBER,
                    "Nomor karyawan dipakai karyawan yang sudah dihapus.",
                ));
            }
        }

        if problems.is_empty() {
            forms.push(form);
        } else {
            errors.append(&mut problems);
        }
    }
    if !errors.is_empty() {
        errors.sort_by_key(|error| (error.row, COLUMNS.iter().position(|name| *name == error.column)));
        return Ok(Outcome::Rejected(errors));
    }

    let mut changes = Changes {
        rows: rows.len(),
        ..Changes::default()
    };
    for form in forms {
        match existing.remove(&form.employee_number) {
            None => changes.new.push(form),
            Some(employee) if form.changes(&employee).is_empty() => changes.unchanged += 1,
            Some(employee) => changes.changed.push((employee, form)),
        }
    }

    save(tenant, actor, changes).await
}

/// The cells of a row in the order of `COLUMNS`.
type Cells = [String; 11];

/// What a file that passed every check does to the tenant's employees.
#[derive(Default)]
struct Changes {
    new: Vec<EmployeeForm>,
    changed: Vec<(Employee, EmployeeForm)>,
    unchanged: usize,
    rows: usize,
}

async fn save(tenant: &Tenant, actor: &User, mut changes: Changes) -> laravel::Result<Outcome> {
    let accounts = member_emails(tenant.id).await?;
    let (created, updated) = (changes.new.len(), changes.changed.len());

    let saved = db::transaction(async |_| {
        for form in &changes.new {
            let mut employee = create!(Employee {
                tenant_id: tenant.id,
                ..form
            })
            .await?;
            link(&mut employee, &accounts).await?;
        }

        // An existing employee's email that changes may link it, as editing it on the form does.
        for (employee, form) in &mut changes.changed {
            let email_changed = employee.email != form.email;
            update!(employee { ..&*form }).await?;
            if email_changed {
                link(employee, &accounts).await?;
            }
        }

        audit::record(
            tenant,
            Some(actor),
            "employee.imported",
            "employees",
            json!({
                "created": created,
                "updated": updated,
                "unchanged": changes.unchanged,
                "rows": changes.rows,
            }),
        )
        .await
    })
    .await;

    match saved {
        Ok(()) => Ok(Outcome::Imported { created, updated }),
        // Someone saved one of these numbers between the check and the write.
        Err(error) if db::is_unique_violation(&error) => Ok(rejected(
            0,
            NUMBER,
            "Nomor karyawan baru saja dipakai oleh data lain. Impor ulang file ini.",
        )),
        Err(error) => Err(error),
    }
}

/// Where each of `COLUMNS` is in the file, found by its name in the header in any order or case.
/// Other columns are not read, so a file cannot set anything the employee form does not.
fn positions(header: &SheetRow) -> Result<[usize; 11], RowError> {
    let names: Vec<String> = header.cells.iter().map(|name| name.trim().to_lowercase()).collect();
    let found = COLUMNS.map(|column| names.iter().position(|name| name == column));

    let missing: Vec<&str> = COLUMNS
        .iter()
        .zip(found)
        .filter_map(|(column, position)| position.is_none().then_some(*column))
        .collect();
    if !missing.is_empty() {
        return Err(error(
            header.number,
            FILE,
            format!("Kolom berikut tidak ada di baris judul: {}.", missing.join(", ")),
        ));
    }

    Ok(found.map(Option::unwrap_or_default))
}

fn number(cells: &Cells) -> &str {
    &cells[0]
}

/// The row's cells in the order of `COLUMNS`. A row shorter than the header has empty cells.
fn arrange(row: &SheetRow, positions: &[usize; 11]) -> Cells {
    positions.map(|position| row.cells.get(position).cloned().unwrap_or_default())
}

/// The tenant's employees, deleted ones included, that have one of the rows' numbers.
async fn existing(tenant_id: u64, rows: &[(usize, Cells)]) -> laravel::Result<HashMap<String, Employee>> {
    let numbers: Vec<&str> = rows
        .iter()
        .map(|(_, cells)| number(cells))
        .filter(|number| !number.is_empty())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    let mut found = HashMap::new();
    for chunk in numbers.chunks(LOOKUP_CHUNK) {
        let employees = Employee::query()
            .filter(Employee::tenant_id.eq(tenant_id) & Employee::employee_number.is_in(chunk.to_vec()))
            .get()
            .await?;
        found.extend(
            employees
                .into_iter()
                .map(|employee| (employee.employee_number.clone(), employee)),
        );
    }

    Ok(found)
}

/// The row as an employee form, checked with the form's rules. Every problem is added to
/// `problems`; the form is only of use when there are none.
async fn form(row: usize, cells: Cells, problems: &mut Vec<RowError>) -> laravel::Result<EmployeeForm> {
    let [
        employee_number,
        full_name,
        email,
        phone,
        birth_date,
        gender,
        department,
        position,
        hire_date,
        status,
        address,
    ] = cells;

    let form = EmployeeForm {
        employee_number,
        full_name,
        // The form lowercases the email it is sent; so does the import.
        email: filled(email).map(|email| email.to_lowercase()),
        phone: filled(phone),
        birth_date: date(&birth_date).unwrap_or_else(|()| {
            problems.push(error(row, "birth_date", "Tanggal lahir harus berformat YYYY-MM-DD."));
            None
        }),
        gender: filled(gender),
        department: filled(department),
        position: filled(position),
        hire_date: date(&hire_date).unwrap_or_else(|()| {
            problems.push(error(row, "hire_date", "Tanggal masuk harus berformat YYYY-MM-DD."));
            None
        }),
        status: employee_status(&status).unwrap_or_else(|| {
            problems.push(error(row, "status", "Status harus active, inactive, atau terminated."));
            EmployeeStatus::Active
        }),
        address: filled(address),
    };

    match form.validate().await {
        Ok(()) => {}
        Err(ValidationError::Invalid(invalid)) => {
            for (field, messages) in invalid.errors() {
                problems.push(error(row, field, messages.join(" ")));
            }
        }
        Err(ValidationError::Failed(failure)) => return Err(failure),
    }

    Ok(form)
}

/// A blank cell is no value, as an empty form field is.
fn filled(cell: String) -> Option<String> {
    (!cell.is_empty()).then_some(cell)
}

/// The date in a cell, `None` when it is blank, or `Err` when it holds something else. A date is
/// `YYYY-MM-DD`, or the day number a spreadsheet stores a date as (from 10000, which is 1927-05-18,
/// so that a bare year such as `1990` is never taken for a day in 1905).
fn date(cell: &str) -> Result<Option<Date>, ()> {
    if cell.is_empty() {
        return Ok(None);
    }
    if let Some(serial) = serial(cell) {
        let (year, month, day, ..) = ExcelDateTime::new(serial, ExcelDateTimeType::DateTime, false).to_ymd_hms_milli();
        let (year, month, day) = (
            year.try_into().map_err(|_| ())?,
            month.try_into().map_err(|_| ())?,
            day.try_into().map_err(|_| ())?,
        );
        return Date::new(year, month, day).map(Some).map_err(|_| ());
    }

    let shaped = cell.len() == 10
        && cell.bytes().enumerate().all(|(index, byte)| {
            if index == 4 || index == 7 {
                byte == b'-'
            } else {
                byte.is_ascii_digit()
            }
        });
    if !shaped {
        return Err(());
    }

    cell.parse::<Date>().map(Some).map_err(|_| ())
}

fn serial(cell: &str) -> Option<f64> {
    let (whole, fraction) = cell.split_once('.').unwrap_or((cell, "0"));
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if !digits(whole) || !digits(fraction) {
        return None;
    }

    cell.parse::<f64>()
        .ok()
        .filter(|serial| (10_000.0..2_958_466.0).contains(serial))
}

/// The status in a cell, blank being `active`. Values are matched exactly, as the form matches them.
fn employee_status(cell: &str) -> Option<EmployeeStatus> {
    match cell {
        "" | "active" => Some(EmployeeStatus::Active),
        "inactive" => Some(EmployeeStatus::Inactive),
        "terminated" => Some(EmployeeStatus::Terminated),
        _ => None,
    }
}

/// The emails of the accounts an employee of the tenant could be linked to, lowercased. Only an
/// employee with one of them is handed to `linking::link_new`, which decides; for the others the
/// lookup it makes per employee would find nobody.
async fn member_emails(tenant_id: u64) -> laravel::Result<HashSet<String>> {
    let emails = User::query()
        .filter(
            User::deleted_at.is_null() & User::email_verified.eq(true) & User::id.is_in(TenantUser::members(tenant_id)),
        )
        .pluck(User::email)
        .await?;

    Ok(emails.into_iter().map(|email| email.trim().to_lowercase()).collect())
}

async fn link(employee: &mut Employee, accounts: &HashSet<String>) -> laravel::Result<()> {
    if employee.email.as_ref().is_some_and(|email| accounts.contains(email)) {
        linking::link_new(employee).await?;
    }

    Ok(())
}

fn error(row: usize, column: &str, message: impl Into<String>) -> RowError {
    RowError {
        row,
        column: column.to_owned(),
        message: message.into(),
    }
}

fn rejected(row: usize, column: &str, message: impl Into<String>) -> Outcome {
    Outcome::Rejected(vec![error(row, column, message)])
}
