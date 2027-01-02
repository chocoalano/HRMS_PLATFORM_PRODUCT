use std::collections::{HashMap, HashSet};

use calamine::{ExcelDateTime, ExcelDateTimeType};
use laravel::db;
use laravel::time::civil::Date;
use laravel::validation::{Validate, ValidationError};
use serde_json::{Value, json};

use super::{link_account as linking, manage_access};
use crate::domains::employees::application::commands::{COLUMNS, EmployeeForm, REQUIRED_COLUMNS};
use crate::domains::employees::application::ports::{Journal, NoShows, Ports};
use crate::domains::employees::application::services::export_employees::Employed;
use crate::domains::employees::domain::repositories::{
    AccountDirectory, EmployeeRepository, EmploymentRepository, HistoryRepository, IdentityRepository,
    OffboardingRepository,
};
use crate::domains::employees::domain::{
    ALREADY_WORKING, Conflict, START_PASSED, incoming_problem, movement_only, movement_only_message,
};
use crate::domains::employees::domain::{
    AuditAction, AuditEntry, ContractEndProblem, Employee, EmployeeDetails, EmployeeEvent, EmployeeStatus,
    EmploymentChange, EmploymentTerms, EmploymentType, EventName, FieldChange, HistorySource, Movement, Note, Snapshot,
    nik_taken,
};
use crate::domains::organization::{Approval, Ports as _, StructureRepository};
use crate::shared::auth::User;
use crate::shared::files::spreadsheet::SheetRow;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

pub use crate::shared::files::spreadsheet::MAX_ROWS;

/// How many employee numbers one lookup asks for, well below SQLite's limit on bound values.
const LOOKUP_CHUNK: usize = 500;
/// The `column` of a problem with the file as a whole.
const FILE: &str = "file";
const NUMBER: &str = "employee_number";

pub use crate::domains::employees::domain::RowError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Imported { created: usize, updated: usize },
    Rejected(Vec<RowError>),
}

/// Creates and updates the tenant's employees from the rows of a file, the header first, matching
/// them by employee number. Every row is checked before anything is written, with the rules of the
/// employee form: one wrong row and nothing is saved, and every problem is returned. Otherwise all
/// the rows, the links to accounts and one audit event are written in a single transaction.
pub async fn run(ports: &impl Ports, tenant: &Tenant, actor: &User, rows: Vec<SheetRow>) -> laravel::Result<Outcome> {
    match judge(ports, tenant, rows).await? {
        Ok(changes) => save(ports, tenant, actor, changes).await,
        Err(errors) => Ok(Outcome::Rejected(errors)),
    }
}

/// What the file would do, without doing it: the same checks, and the counts an import would report.
pub async fn check(ports: &impl Ports, tenant: &Tenant, rows: Vec<SheetRow>) -> laravel::Result<Outcome> {
    Ok(match judge(ports, tenant, rows).await? {
        Ok(changes) => Outcome::Imported {
            created: changes.new.len(),
            updated: changes.changed.len() + changes.only_employment,
        },
        Err(errors) => Outcome::Rejected(errors),
    })
}

async fn judge(
    ports: &impl Ports,
    tenant: &Tenant,
    rows: Vec<SheetRow>,
) -> laravel::Result<Result<Changes, Vec<RowError>>> {
    let scope = TenantScope::of(tenant);
    let mut rows = rows.into_iter();
    let Some(header) = rows.next() else {
        return Ok(Err(rejected(0, FILE, "Berkas kosong.")));
    };
    let positions = match positions(&header) {
        Ok(positions) => positions,
        Err(error) => return Ok(Err(vec![error])),
    };
    let rows: Vec<SheetRow> = rows.collect();
    if rows.is_empty() {
        return Ok(Err(rejected(0, FILE, "Berkas tidak berisi baris data.")));
    }
    if rows.len() > MAX_ROWS {
        return Ok(Err(rejected(
            0,
            FILE,
            format!(
                "Berkas berisi lebih dari {MAX_ROWS} baris data. Paling banyak {MAX_ROWS} baris dapat diimpor sekaligus."
            ),
        )));
    }

    let rows: Vec<(usize, Cells)> = rows.iter().map(|row| (row.number, arrange(row, &positions))).collect();
    let mut existing = existing(ports, scope, &rows).await?;
    let kept = ports.employments().kept(scope).await?;
    // Anything ever asked about them, refused ones too.
    let asked: HashSet<u64> = kept.iter().map(|change| change.employee_id).collect();
    let agreements = agreements(kept);
    let today = tenancy::today();
    let structured = ports.keeps_structure(scope).await?;

    let mut errors = Vec::new();
    let mut forms = Vec::new();
    let mut first_rows: HashMap<&str, usize> = HashMap::new();
    let mut email_rows: HashMap<String, usize> = HashMap::new();
    let taken = emails_held_outside(ports, scope, &rows).await?;
    let mut returning_niks: HashSet<String> = HashSet::new();
    for (row, cells) in &rows {
        let mut problems = Vec::new();
        let form = form(*row, cells.clone(), &mut problems).await?;

        let number = number(cells);
        let repeated = first_rows.contains_key(number);
        // Someone who left frees their email, as on the form. A repeated number is one problem.
        if let Some(email) = &form.email
            && !repeated
            && !form.status.has_left()
        {
            if let Some(first) = email_rows.get(email) {
                problems.push(error(*row, "email", format!("Email sudah dipakai di baris {first}.")));
            } else {
                if taken.contains(email) {
                    problems.push(error(*row, "email", "Email sudah dipakai karyawan lain."));
                }
                email_rows.insert(email.clone(), *row);
            }
        }
        if let Some(employee) = existing.get(number)
            && !repeated
            && employee.status.has_left()
            && !form.status.has_left()
            && let Some(identity) = ports.identities().of_employee(scope, employee.id).await?
            && let Some(nik) = identity.nik
            && (!returning_niks.insert(nik.clone())
                || nik_taken(ports.employees(), ports.identities(), scope, &nik, employee.id).await?)
        {
            problems.push(error(*row, "status", "NIK karyawan ini sedang dipakai karyawan lain."));
        }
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

        if structured
            && !repeated
            && let Some(employee) = existing.get(number)
            && let Some(field) = movement_only(employee, &form.details())
        {
            problems.push(error(*row, field, movement_only_message(field)));
        }
        let before = existing.get(number);
        if !repeated
            && before.is_none_or(|employee| employee.deleted_at.is_none())
            && let Some(conflict) = incoming_problem(before, &form.details(), today)
        {
            problems.push(match conflict {
                Conflict::AlreadyWorking => error(*row, "status", ALREADY_WORKING),
                _ => error(*row, "hire_date", START_PASSED),
            });
        }

        let held = existing.get(number).and_then(|employee| agreements.get(&employee.id));
        let joins = (!existing.contains_key(number)).then_some(form.hire_date).flatten();
        let employment = employment(*row, &form, held, joins.unwrap_or(today), &mut problems);

        if problems.is_empty() {
            forms.push((form, employment));
        } else {
            errors.append(&mut problems);
        }
    }
    if !errors.is_empty() {
        errors.sort_by_key(|error| (error.row, COLUMNS.iter().position(|name| *name == error.column)));
        return Ok(Err(errors));
    }

    let mut changes = Changes {
        rows: rows.len(),
        ..Changes::default()
    };
    for (form, employment) in forms {
        match existing.remove(&form.employee_number) {
            None => changes.new.push((form.details(), employment)),
            Some(employee) => {
                let details = form.details();
                let changed = !details.changes(&employee).is_empty();
                if !changed && employment.is_none() {
                    changes.unchanged += 1;
                    continue;
                }
                if let Some(mut terms) = employment {
                    // Filling in a first agreement is data; changing one needs a second person.
                    let approval = if asked.contains(&employee.id) {
                        terms.movement = Movement::Correction;
                        Approval::Pending
                    } else {
                        Approval::Approved
                    };
                    changes.employments.push((employee.id, terms, approval));
                }
                if changed {
                    changes.changed.push((employee, details));
                } else {
                    changes.only_employment += 1;
                }
            }
        }
    }

    Ok(Ok(changes))
}

/// The cells of a row in the order of `COLUMNS`.
type Cells = [String; 13];

/// What a file that passed every check does to the tenant's employees.
#[derive(Default)]
struct Changes {
    new: Vec<(EmployeeDetails, Option<EmploymentTerms>)>,
    changed: Vec<(Employee, EmployeeDetails)>,
    /// Agreements that differ from the ones already kept, by employee.
    employments: Vec<(u64, EmploymentTerms, Approval)>,
    /// Employees whose agreement changes and nothing else.
    only_employment: usize,
    unchanged: usize,
    rows: usize,
}

fn together(records: Vec<Value>) -> Option<Snapshot> {
    (!records.is_empty()).then(|| Snapshot::new(Value::Array(records)))
}

async fn save(ports: &impl Ports, tenant: &Tenant, actor: &User, mut changes: Changes) -> laravel::Result<Outcome> {
    let scope = TenantScope::of(tenant);
    let members = ports.accounts().member_emails(scope).await?;
    let (created, updated) = (changes.new.len(), changes.changed.len() + changes.only_employment);

    let mut revocations = Vec::new();
    // The one entry of the trail fingerprints every record the file changed, together.
    let (mut records_before, mut records_after) = (Vec::new(), Vec::new());
    let note = Note {
        reason: "Impor file".to_owned(),
        effective_date: tenancy::today(),
        source: HistorySource::Import,
    };
    let saved = db::transaction(async |_| {
        // Nothing is written yet, so a refusal here leaves nothing behind.
        ports.organization().structure().lock(scope).await?;
        if email_taken_meanwhile(ports, scope, &changes).await? {
            return Ok(false);
        }
        for (details, terms) in &changes.new {
            let mut employee = ports.employees().insert(scope, details).await?;
            if let Some(terms) = terms {
                employ(ports, scope, actor, employee.id, terms, Approval::Approved).await?;
            }
            link(ports, tenant, &mut employee, &members).await?;
            let event = EmployeeEvent::new(EventName::Created, &employee, Vec::new());
            ports.journal().publish(tenant, Some(actor), event).await?;
            let kept = FieldChange::of_new(&employee.snapshot());
            ports
                .history()
                .add(scope, employee.id, &kept, &note, Some(&actor.sub))
                .await?;
            records_after.push(employee.snapshot().value().clone());
        }

        // An existing employee's email that changes may link it, as editing it on the form does.
        for (employee, details) in &mut changes.changed {
            let fields = details.changes(employee);
            let before = employee.clone();
            records_before.push(before.snapshot().value().clone());
            ports.employees().save(scope, employee, details).await?;
            if before.status.has_left() && !employee.status.has_left() {
                ports.offboarding().clear(scope, employee.id).await?;
            }
            if fields.contains(&"email") {
                link(ports, tenant, employee, &members).await?;
            }
            let kept = FieldChange::between(Some(&before.snapshot()), &employee.snapshot(), &fields);
            ports
                .history()
                .add(scope, employee.id, &kept, &note, Some(&actor.sub))
                .await?;
            let name = EventName::of_change(before.status, employee.status);
            let event = EmployeeEvent::new(name, employee, fields);
            ports.journal().publish(tenant, Some(actor), event).await?;
            if before.status == EmployeeStatus::Incoming && employee.status.has_left() {
                ports.no_shows().never_started(tenant, Some(actor), employee.id).await?;
            }
            records_after.push(employee.snapshot().value().clone());
            revocations.push(manage_access::follow(ports, tenant, &before, employee, &actor.sub).await?);
        }

        for (employee_id, terms, approval) in &changes.employments {
            employ(ports, scope, actor, *employee_id, terms, *approval).await?;
        }

        // The trail keeps one entry for the file; the events above are one per employee.
        let entry = AuditEntry {
            action: AuditAction::Imported,
            subject: "employees".to_owned(),
            meta: json!({
                "created": created,
                "updated": updated,
                "unchanged": changes.unchanged,
                "rows": changes.rows,
            }),
            before: together(records_before),
            after: together(records_after),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(true)
    })
    .await;

    match saved {
        Ok(false) => Ok(Outcome::Rejected(rejected(
            0,
            "email",
            "Email baru saja dipakai oleh data lain. Impor ulang file ini.",
        ))),
        Ok(true) => {
            for revocation in revocations {
                manage_access::send(ports, revocation).await;
            }

            Ok(Outcome::Imported { created, updated })
        }
        // Someone saved one of these numbers between the check and the write.
        Err(error) if db::is_unique_violation(&error) => Ok(Outcome::Rejected(rejected(
            0,
            NUMBER,
            "Nomor karyawan baru saja dipakai oleh data lain. Impor ulang file ini.",
        ))),
        Err(error) => Err(error),
    }
}

/// Where each of `COLUMNS` is in the file, found by its name in the header in any order or case.
/// Other columns are not read, so a file cannot set anything the employee form does not.
fn positions(header: &SheetRow) -> Result<[Option<usize>; 13], RowError> {
    let names: Vec<String> = header.cells.iter().map(|name| name.trim().to_lowercase()).collect();
    let found = COLUMNS.map(|column| names.iter().position(|name| name == column));

    let missing: Vec<&str> = COLUMNS
        .iter()
        .take(REQUIRED_COLUMNS)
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

    Ok(found)
}

fn number(cells: &Cells) -> &str {
    &cells[0]
}

/// The row's cells in the order of `COLUMNS`. A row shorter than the header has empty cells.
fn arrange(row: &SheetRow, positions: &[Option<usize>; 13]) -> Cells {
    positions.map(|position| {
        position
            .and_then(|position| row.cells.get(position).cloned())
            .unwrap_or_default()
    })
}

/// The tenant's employees, deleted ones included, that have one of the rows' numbers.
async fn existing(
    ports: &impl Ports,
    scope: TenantScope,
    rows: &[(usize, Cells)],
) -> laravel::Result<HashMap<String, Employee>> {
    let numbers: Vec<&str> = rows
        .iter()
        .map(|(_, cells)| number(cells))
        .filter(|number| !number.is_empty())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    let mut found = HashMap::new();
    for chunk in numbers.chunks(LOOKUP_CHUNK) {
        let employees = ports
            .employees()
            .by_numbers(scope, chunk.iter().map(|number| (*number).to_owned()).collect())
            .await?;
        found.extend(
            employees
                .into_iter()
                .map(|employee| (employee.employee_number.clone(), employee)),
        );
    }

    Ok(found)
}

/// The emails of the file that an employee the file does not name, and who is still here, holds.
/// Those the file names get the email their row gives them.
async fn emails_held_outside(
    ports: &impl Ports,
    scope: TenantScope,
    rows: &[(usize, Cells)],
) -> laravel::Result<HashSet<String>> {
    let numbers: HashSet<&str> = rows.iter().map(|(_, cells)| number(cells)).collect();
    let emails: Vec<String> = rows
        .iter()
        .map(|(_, cells)| cells[2].to_lowercase())
        .filter(|email| !email.is_empty())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    let mut taken = HashSet::new();
    for chunk in emails.chunks(LOOKUP_CHUNK) {
        let holders = ports.employees().holding_emails(scope, chunk.to_vec()).await?;
        taken.extend(
            holders
                .into_iter()
                .filter(|holder| !numbers.contains(holder.employee_number.as_str()))
                .filter_map(|holder| holder.email),
        );
    }

    Ok(taken)
}

/// Whether someone the file does not write took one of its new emails since the file was checked.
async fn email_taken_meanwhile(ports: &impl Ports, scope: TenantScope, changes: &Changes) -> laravel::Result<bool> {
    let written: HashSet<&str> = changes
        .new
        .iter()
        .map(|(details, _)| details)
        .chain(changes.changed.iter().map(|(_, details)| details))
        .map(|details| details.employee_number.as_str())
        .collect();
    let claimed: Vec<String> = changes
        .new
        .iter()
        .filter(|(details, _)| !details.status.has_left())
        .map(|(details, _)| details)
        .chain(
            changes
                .changed
                .iter()
                .filter(|(before, details)| {
                    !details.status.has_left() && (before.status.has_left() || before.email != details.email)
                })
                .map(|(_, details)| details),
        )
        .filter_map(|details| details.email.clone())
        .collect();

    for chunk in claimed.chunks(LOOKUP_CHUNK) {
        let holders = ports.employees().holding_emails(scope, chunk.to_vec()).await?;
        if holders
            .iter()
            .any(|holder| !written.contains(holder.employee_number.as_str()))
        {
            return Ok(true);
        }
    }

    Ok(false)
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
        employment_type,
        contract_end,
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
            problems.push(error(
                row,
                "status",
                "Status harus active, inactive, terminated, resigned, atau incoming.",
            ));
            EmployeeStatus::Active
        }),
        address: filled(address),
        reason: None,
        effective_date: None,
        // An unknown word stays as written, for the form's rule to refuse.
        employment_type: filled(employment_type)
            .map(|word| EmploymentType::parse(&word).map_or(word, |kind| kind.as_str().to_owned())),
        contract_end: date(&contract_end).unwrap_or_else(|()| {
            problems.push(error(row, "contract_end", "Akhir kontrak harus berformat YYYY-MM-DD."));
            None
        }),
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

/// Each employee's latest agreement, whether or not its day has come.
fn agreements(kept: Vec<EmploymentChange>) -> HashMap<u64, Employed> {
    let mut latest: HashMap<u64, EmploymentChange> = HashMap::new();
    for change in kept {
        // Neither says what someone is employed as.
        if change.approval == Approval::Rejected || change.terms.movement.ends().is_some() {
            continue;
        }
        let newer = latest
            .get(&change.employee_id)
            .is_none_or(|held| (change.terms.effective_date, change.id) > (held.terms.effective_date, held.id));
        if newer {
            latest.insert(change.employee_id, change);
        }
    }

    latest
        .into_iter()
        .map(|(employee, change)| (employee, (change.terms.employment_type, change.terms.contract_end)))
        .collect()
}

/// The agreement a row asks to record: none when it says nothing, or says what is already kept.
fn employment(
    row: usize,
    form: &EmployeeForm,
    held: Option<&Employed>,
    starts: Date,
    problems: &mut Vec<RowError>,
) -> Option<EmploymentTerms> {
    let Some(word) = &form.employment_type else {
        if form.contract_end.is_some() {
            problems.push(error(
                row,
                "employment_type",
                "Isi jenis hubungan kerja untuk akhir kontrak ini.",
            ));
        }

        return None;
    };
    // The form's rule has already said what is wrong with a word it does not know.
    let employment_type = EmploymentType::parse(word)?;
    if held == Some(&(employment_type, form.contract_end)) {
        return None;
    }
    let problem = match employment_type.contract_end_problem(starts, form.contract_end) {
        None => {
            return Some(EmploymentTerms {
                movement: Movement::Placement,
                employment_type,
                position: None,
                department: None,
                branch_id: None,
                branch: None,
                manager_id: None,
                contract_end: form.contract_end,
                effective_date: starts,
                reason: "Impor file".to_owned(),
                affects_salary: false,
                document_id: None,
                never_started: false,
            });
        }
        Some(ContractEndProblem::Missing) => "Isi akhir kontrak untuk jenis ini.",
        Some(ContractEndProblem::NotAllowed) => "Karyawan tetap tidak punya akhir kontrak.",
        Some(ContractEndProblem::BeforeItStarts) => "Akhir kontrak tidak boleh sebelum tanggal berlaku.",
    };
    problems.push(error(row, "contract_end", problem));

    None
}

async fn employ(
    ports: &impl Ports,
    scope: TenantScope,
    actor: &User,
    employee_id: u64,
    terms: &EmploymentTerms,
    approval: Approval,
) -> laravel::Result<()> {
    let change = ports
        .employments()
        .add(scope, employee_id, terms, &actor.sub, approval)
        .await?;
    // One dated ahead is applied on its day, as any other.
    if approval == Approval::Approved && terms.effective_date <= tenancy::today() {
        ports.employments().mark_applied(scope, change.id).await?;
    }

    Ok(())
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
        "resigned" => Some(EmployeeStatus::Resigned),
        "incoming" => Some(EmployeeStatus::Incoming),
        _ => None,
    }
}

/// Only an employee with one of the members' emails is handed to `linking::link_new`, which
/// decides; for the others the lookup it makes per employee would find nobody.
async fn link(
    ports: &impl Ports,
    tenant: &Tenant,
    employee: &mut Employee,
    accounts: &HashSet<String>,
) -> laravel::Result<()> {
    if employee.email.as_ref().is_some_and(|email| accounts.contains(email)) {
        linking::link_new(ports, tenant, employee).await?;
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

fn rejected(row: usize, column: &str, message: impl Into<String>) -> Vec<RowError> {
    vec![error(row, column, message)]
}
