use super::repositories::{EmployeeRepository, IdentityRepository};
use super::{AccessStatus, Conflict, Employee, EmployeeDetails, EmployeeStatus, LoginAccess};
use crate::domains::organization::same_name;
use crate::shared::tenancy::TenantScope;
use laravel::time::ToSpan;
use laravel::time::civil::Date;

/// How many days before their first day someone may be let in.
const INVITED_AHEAD_DAYS: i32 = 7;

/// What stands in the way of giving an employee access, as far as their email goes.
pub const MISSING: &str = "missing";
pub const DUPLICATE: &str = "duplicate";

/// What of these details another employee of the tenant holds, the number before the email.
///
/// A deleted employee keeps its number, so deleted ones count. One who left frees their email.
pub async fn conflicts(
    employees: &impl EmployeeRepository,
    scope: TenantScope,
    details: &EmployeeDetails,
    except: Option<u64>,
) -> laravel::Result<Option<Conflict>> {
    if employees.number_taken(scope, &details.employee_number, except).await? {
        return Ok(Some(Conflict::Number));
    }
    if !details.status.has_left() && employees.email_taken(scope, details.email.as_deref(), except).await? {
        return Ok(Some(Conflict::Email));
    }

    Ok(None)
}

/// Whether another employee who has not left has the NIK. Someone who left frees it.
pub async fn nik_taken(
    employees: &impl EmployeeRepository,
    identities: &impl IdentityRepository,
    scope: TenantScope,
    nik: &str,
    except: u64,
) -> laravel::Result<bool> {
    let mut holders = identities.holding_nik(scope, nik).await?;
    holders.retain(|id| *id != except);

    Ok(employees
        .by_ids(scope, holders)
        .await?
        .iter()
        .any(|holder| !holder.status.has_left()))
}

/// The employee's email as the platform compares it.
pub fn address(employee: &Employee) -> Option<String> {
    employee
        .email
        .as_deref()
        .map(|email| email.trim().to_lowercase())
        .filter(|email| !email.is_empty())
}

/// The problem with an employee's email, given how many employees who are still here hold it.
pub fn email_problem(employee: &Employee, holders: usize) -> Option<&'static str> {
    match address(employee) {
        None => Some(MISSING),
        Some(_) if !employee.status.has_left() && holders > 1 => Some(DUPLICATE),
        Some(_) => None,
    }
}

/// How an employee's access reads. A linked account means they have signed in, unless access has
/// since been taken away or the last request failed.
pub fn access_state(employee: &Employee, access: Option<&LoginAccess>) -> &'static str {
    match access.map(|access| access.status) {
        Some(AccessStatus::Revoking) => "revoking",
        Some(AccessStatus::Revoked) => "revoked",
        Some(AccessStatus::Failed) => "failed",
        Some(AccessStatus::RevokeFailed) => "revoke_failed",
        _ if employee.user_id.is_some() => "active",
        Some(AccessStatus::Invited) => "invited",
        None => "none",
    }
}

/// The first field a direct edit may not change once the company keeps a structure: a department or
/// position already filled moves only by an approved movement, and so does leaving. Filling an empty
/// one is data, and so is writing the same name in another case.
pub fn movement_only(before: &Employee, after: &EmployeeDetails) -> Option<&'static str> {
    let moved = |was: &Option<String>, is: &Option<String>| {
        was.as_deref()
            .is_some_and(|was| is.as_deref().is_none_or(|is| !same_name(was, is)))
    };
    if moved(&before.department, &after.department) {
        return Some("department");
    }
    if moved(&before.position, &after.position) {
        return Some("position");
    }

    (after.status.has_left() && !before.status.has_left()).then_some("status")
}

/// What a form, a file or another system is told about each thing `incoming_problem` finds.
pub const START_PASSED: &str = "Karyawan berstatus Belum mulai memerlukan tanggal masuk hari ini atau sesudahnya.";
pub const ALREADY_WORKING: &str = "Karyawan yang sudah bekerja tidak dapat dikembalikan ke status Belum mulai.";

/// What stands in the way of saving a record that waits to start.
pub fn incoming_problem(before: Option<&Employee>, after: &EmployeeDetails, today: Date) -> Option<Conflict> {
    if after.status != EmployeeStatus::Incoming {
        return None;
    }
    match before {
        Some(before) if before.status != EmployeeStatus::Incoming => return Some(Conflict::AlreadyWorking),
        // Their day has come and the clock has not caught up: the rest may still be put right.
        Some(before) if before.hire_date == after.hire_date && after.hire_date.is_some() => return None,
        _ => {}
    }

    (after.hire_date.is_none_or(|day| day < today)).then_some(Conflict::StartDate)
}

/// Whether someone may be asked to sign in: not once they have left, and not long before they start.
pub fn may_invite(status: EmployeeStatus, hire_date: Option<Date>, today: Date) -> bool {
    match status {
        EmployeeStatus::Incoming => {
            hire_date.is_some_and(|day| day <= today.checked_add(i64::from(INVITED_AHEAD_DAYS).days()).unwrap_or(today))
        }
        status => !status.has_left(),
    }
}

/// What a form, a file or another system is told about such a field.
pub fn movement_only_message(field: &str) -> &'static str {
    match field {
        "status" => "Pemberhentian dan pengunduran diri dicatat lewat perubahan kerja yang disetujui.",
        "position" => "Jabatan yang sudah terisi hanya berubah lewat perubahan kerja yang disetujui.",
        _ => "Departemen yang sudah terisi hanya berubah lewat perubahan kerja yang disetujui.",
    }
}
