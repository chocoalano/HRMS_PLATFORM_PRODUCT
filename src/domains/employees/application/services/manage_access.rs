//! Login access for employees. The platform owns it; HRMS asks for it through the app-access API
//! and keeps what came of each request.
//!
//! Everything here works in the database of the tenant in scope.

use std::collections::{HashMap, HashSet};

use laravel::db;
use serde_json::{Value, json};

use super::link_account as linking;
use crate::domains::employees::application::jobs::RevokeAccess;
use crate::domains::employees::application::ports::{Answer, AppAccess, Journal, Ports};
use crate::domains::employees::domain::repositories::{AccessRepository, AccountDirectory, EmployeeRepository};
use crate::domains::employees::domain::{
    AccessChange, AccessStatus, AuditAction, AuditEntry, Employee, LoginAccess, address, email_problem, may_invite,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

/// The most people the platform takes in one request.
const PER_REQUEST: usize = 100;

/// The problem with each of these employees' email, for those that have one. An address counts as
/// shared when another employee who is still here holds it.
pub async fn email_problems(
    ports: &impl Ports,
    scope: TenantScope,
    employees: &[Employee],
) -> laravel::Result<HashMap<u64, &'static str>> {
    let emails: Vec<String> = employees.iter().filter_map(address).collect();
    let mut count: HashMap<String, usize> = HashMap::new();
    for email in ports
        .employees()
        .holding_emails(scope, emails)
        .await?
        .into_iter()
        .filter_map(|holder| holder.email)
    {
        *count.entry(email).or_default() += 1;
    }

    Ok(employees
        .iter()
        .filter_map(|employee| {
            let holders = address(employee).and_then(|email| count.get(&email).copied());
            email_problem(employee, holders.unwrap_or_default()).map(|problem| (employee.id, problem))
        })
        .collect())
}

/// The rows of these employees, by employee.
pub async fn rows(ports: &impl Ports, scope: TenantScope, ids: Vec<u64>) -> laravel::Result<HashMap<u64, LoginAccess>> {
    ports.access().of_employees(scope, ids).await
}

/// The employees nobody has asked for yet, or whose request failed, at most `limit` of them.
pub async fn waiting(ports: &impl Ports, scope: TenantScope, limit: usize) -> laravel::Result<Vec<Employee>> {
    let asked: HashSet<u64> = ports.access().asked_for(scope).await?;
    let employees = ports.employees().without_account(scope).await?;
    let problems = email_problems(ports, scope, &employees).await?;
    let today = tenancy::today();

    Ok(employees
        .into_iter()
        .filter(|employee| may_invite(employee.status, employee.hire_date, today))
        .filter(|employee| !asked.contains(&employee.id) && !problems.contains_key(&employee.id))
        .take(limit)
        .collect())
}

/// What came of asking for access.
#[derive(Debug, Default)]
pub struct Invitation {
    pub invited: usize,
    pub failed: usize,
    /// Left out: gone, starting more than a week from now, without an email, or sharing one.
    pub skipped: usize,
    /// Why the platform was not, or not fully, asked.
    pub problem: Option<String>,
}

/// Asks the platform to let these employees in, as `actor`, whose access token this is. `None`
/// when their session has none left. Every invitation that goes out is kept in the trail.
pub async fn invite(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    actor_token: Option<String>,
    employees: Vec<Employee>,
) -> laravel::Result<Invitation> {
    let scope = TenantScope::of(tenant);
    let problems = email_problems(ports, scope, &employees).await?;
    let total = employees.len();
    let eligible: Vec<Employee> = employees
        .into_iter()
        .filter(|employee| may_invite(employee.status, employee.hire_date, tenancy::today()))
        .filter(|employee| !problems.contains_key(&employee.id))
        .collect();
    let mut report = Invitation {
        skipped: total - eligible.len(),
        ..Invitation::default()
    };
    if eligible.is_empty() {
        return Ok(report);
    }
    let Some(token) = actor_token else {
        report.problem = Some("Sesi Anda sudah berakhir. Keluar, lalu masuk ulang.".to_owned());
        return Ok(report);
    };

    for batch in eligible.chunks(PER_REQUEST) {
        let people: Vec<Value> = batch
            .iter()
            .map(|employee| json!({ "email": address(employee), "name": employee.full_name }))
            .collect();
        let body = json!({ "actor_token": token, "people": people });

        match ports.platform().call(tenant, "app-access", &body, None).await {
            Ok(Answer::Accepted(answer)) => {
                let results: HashMap<&str, &Value> = answer["results"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|result| result["email"].as_str().map(|email| (email, result)))
                    .collect();
                for employee in batch {
                    let email = address(employee).unwrap_or_default();
                    let result = results.get(email.as_str());
                    match result.and_then(|result| result["status"].as_str()) {
                        Some("invited" | "active") => {
                            db::transaction(async |_| {
                                record(ports, scope, employee.id, &email, AccessStatus::Invited, None, None).await?;
                                audit(ports, tenant, actor, AuditAction::AccessInvited, employee).await
                            })
                            .await?;
                            report.invited += 1;
                        }
                        _ => {
                            let why = result
                                .and_then(|result| result["message"].as_str())
                                .unwrap_or("Platform tidak memberi jawaban.");
                            record_refusal(ports, scope, employee.id, &email, why).await?;
                            report.failed += 1;
                        }
                    }
                }
            }
            // The platform understood and said no: nothing about these people changed.
            Ok(Answer::Refused { status, code, message }) if status < 500 => {
                report.problem = Some(explain(&code, message));
                break;
            }
            outcome => {
                if let Err(error) = outcome {
                    laravel::report(error);
                }
                let why = "Permintaan tidak sampai ke platform SSO. Coba lagi.";
                for employee in batch {
                    let email = address(employee).unwrap_or_default();
                    record_refusal(ports, scope, employee.id, &email, why).await?;
                    report.failed += 1;
                }
                report.problem = Some(why.to_owned());
                break;
            }
        }
    }

    Ok(report)
}

/// Takes an employee's access away because `actor` asked for it, and keeps that they did. Access
/// lost through a change to the record is not repeated here: the change itself is in the trail.
pub async fn revoke(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &Employee,
    sub: Option<String>,
) -> laravel::Result<()> {
    let revocation = db::transaction(async |_| {
        let revocation = take_away(ports, tenant, employee, sub.clone(), &actor.sub).await?;
        if revocation.is_some() {
            audit(ports, tenant, actor, AuditAction::AccessRevocationRequested, employee).await?;
        }

        Ok(revocation)
    })
    .await?;
    send(ports, revocation).await;

    Ok(())
}

/// Records what a change to the record means for the employee's login. Call it in the transaction
/// that makes the change, so that neither is saved without the other, and [`send`] what it returns
/// once that has committed.
pub async fn follow(
    ports: &impl Ports,
    tenant: &Tenant,
    before: &Employee,
    after: &Employee,
    actor: &str,
) -> laravel::Result<Option<RevokeAccess>> {
    let left = after.status.has_left() && !before.status.has_left();
    if left {
        let sub = linking::account_of(ports, before).await?.map(|account| account.sub);
        take_away(ports, tenant, before, sub, actor).await
    } else if after.email != before.email && before.user_id.is_none() {
        withdraw_invitation(ports, tenant, before.id, actor).await
    } else {
        Ok(None)
    }
}

/// Records that whatever access this employee has, as they were before they left, is to be taken
/// away. Access given in the console counts too, so an employee HRMS never invited is included.
pub async fn take_away(
    ports: &impl Ports,
    tenant: &Tenant,
    employee: &Employee,
    sub: Option<String>,
    actor: &str,
) -> laravel::Result<Option<RevokeAccess>> {
    let scope = TenantScope::of(tenant);
    let row = rows(ports, scope, vec![employee.id]).await?.remove(&employee.id);
    let sub = sub.or_else(|| row.as_ref().and_then(|row| row.sub.clone()));
    let email = row.map(|row| row.email).or_else(|| address(employee));
    if sub.is_none() && email.is_none() {
        return Ok(None);
    }
    let named = email.clone().unwrap_or_default();
    record(
        ports,
        scope,
        employee.id,
        &named,
        AccessStatus::Revoking,
        None,
        sub.as_deref(),
    )
    .await?;

    Ok(Some(RevokeAccess::new(tenant, employee.id, sub, email, actor, true)))
}

/// Withdraws an invitation sent to an address that turned out to be wrong, before anyone used it.
/// The employee reads as never asked for.
pub async fn withdraw_invitation(
    ports: &impl Ports,
    tenant: &Tenant,
    employee_id: u64,
    actor: &str,
) -> laravel::Result<Option<RevokeAccess>> {
    let scope = TenantScope::of(tenant);
    let Some(row) = rows(ports, scope, vec![employee_id]).await?.remove(&employee_id) else {
        return Ok(None);
    };
    ports.access().remove(scope, row.id).await?;

    Ok(Some(RevokeAccess::new(
        tenant,
        employee_id,
        None,
        Some(row.email),
        actor,
        false,
    )))
}

/// Queues a revocation. The change behind it is saved by now, so a queue that will not take it
/// leaves the revocation marked as not done rather than failing the request.
pub async fn send(ports: &impl Ports, job: Option<RevokeAccess>) {
    let Some(job) = job else { return };
    if let Err(error) = job.clone().dispatch().await {
        laravel::report(error);
        if let Err(error) = job.give_up(ports).await {
            laravel::report(error);
        }
    }
}

/// What of `sub` and `email` may be revoked for this employee.
///
/// Another employee who is still here may hold the same account or address (a person hired again, a
/// desk address handed on); what is theirs is left alone.
pub async fn not_held_by_others(
    ports: &impl Ports,
    scope: TenantScope,
    employee_id: u64,
    sub: Option<&str>,
    email: Option<&str>,
) -> laravel::Result<(Option<String>, Option<String>)> {
    let employees = ports.employees();
    let mut free_sub = sub.map(str::to_owned);
    if let Some(sub) = sub
        && let Some(account) = ports.accounts().by_sub(sub).await?
        && employees
            .another_holds_account(scope, employee_id, account.id, &account.email.trim().to_lowercase())
            .await?
    {
        free_sub = None;
    }
    let mut free_email = email.map(str::to_owned);
    if let Some(email) = email
        && employees.another_has_email(scope, employee_id, email).await?
    {
        free_email = None;
    }

    Ok((free_sub, free_email))
}

/// Deleted employees whose access is not yet taken away, with their row. No page shows them
/// otherwise.
pub async fn unrevoked(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<(Employee, LoginAccess)>> {
    let mut left: HashMap<u64, LoginAccess> = ports
        .access()
        .with_status(scope, [AccessStatus::Revoking, AccessStatus::RevokeFailed])
        .await?
        .into_iter()
        .map(|row| (row.employee_id, row))
        .collect();
    if left.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<u64> = left.keys().copied().collect();

    Ok(ports
        .employees()
        .deleted_among(scope, ids)
        .await?
        .into_iter()
        .filter_map(|employee| left.remove(&employee.id).map(|row| (employee, row)))
        .collect())
}

fn explain(code: &str, message: String) -> String {
    match code {
        "not_enabled" => "Organisasi belum mengizinkan aplikasi ini mengelola akses karyawan. Pemilik atau Admin \
                          menyalakannya di console SSO, halaman Aplikasi."
            .to_owned(),
        "invalid_actor" => "Sesi Anda tidak berlaku lagi. Keluar, lalu masuk ulang.".to_owned(),
        _ => message,
    }
}

/// Keeps where an employee's access stands. The message is cut to what the column holds.
pub async fn record(
    ports: &impl Ports,
    scope: TenantScope,
    employee_id: u64,
    email: &str,
    status: AccessStatus,
    message: Option<&str>,
    sub: Option<&str>,
) -> laravel::Result<()> {
    let change = AccessChange {
        email: email.to_owned(),
        status,
        message: message.map(cut),
        sub: sub.map(str::to_owned),
    };

    ports.access().record(scope, employee_id, change).await
}

/// Notes that an invitation did not go through. An earlier invitation may still stand, and access
/// taken away stays taken away, so only someone without either reads as failed.
async fn record_refusal(
    ports: &impl Ports,
    scope: TenantScope,
    employee_id: u64,
    email: &str,
    why: &str,
) -> laravel::Result<()> {
    let row = rows(ports, scope, vec![employee_id]).await?.remove(&employee_id);
    match row {
        Some(row) if row.status != AccessStatus::Failed => ports.access().note(scope, row.id, cut(why)).await,
        _ => record(ports, scope, employee_id, email, AccessStatus::Failed, Some(why), None).await,
    }
}

async fn audit(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    action: AuditAction,
    employee: &Employee,
) -> laravel::Result<()> {
    let entry = AuditEntry {
        action,
        subject: employee.employee_number.clone(),
        meta: json!({}),
        before: None,
        after: None,
    };

    ports.journal().audit(tenant, Some(actor), entry).await
}

fn cut(text: &str) -> String {
    text.chars().take(255).collect()
}
