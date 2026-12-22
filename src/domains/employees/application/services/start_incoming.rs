//! The first day of someone taken on ahead of it: from waiting to working.

use laravel::db;
use laravel::time::civil::Date;
use serde_json::json;

use super::{manage_access, manage_employment};
use crate::domains::employees::application::ports::{Journal, Ports};
use crate::domains::employees::domain::repositories::{EmployeeRepository, EmploymentRepository, HistoryRepository};
use crate::domains::employees::domain::{
    AuditAction, AuditEntry, Employee, EmployeeCriteria, EmployeeDetails, EmployeeEvent, EmployeeStatus,
    EmploymentChange, EventName, FieldChange, HistorySource, Movement, Note,
};
use crate::domains::organization::{Approval, Ports as _, StructureRepository};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

const STARTED: &str = "Mulai bekerja";

/// Starts everyone whose first day has come, and returns how many. Call it inside `tenancy::run`.
pub async fn due(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<u64> {
    let waiting = EmployeeCriteria {
        status: Some(EmployeeStatus::Incoming),
        ..EmployeeCriteria::default()
    };
    let today = tenancy::today();
    let mut started = 0;
    for employee in ports.employees().matching(TenantScope::of(tenant), &waiting).await? {
        if employee.hire_date.is_some_and(|day| day <= today) && now(ports, tenant, None, employee.id).await? {
            started += 1;
        }
    }

    Ok(started)
}

/// Starts one person, today at the latest, and says whether they were waiting. `actor` is `None`
/// when their day has simply come.
pub async fn now(ports: &impl Ports, tenant: &Tenant, actor: Option<&User>, employee_id: u64) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);
    let (started, revocation) = db::transaction(async |_| {
        // Saves take turns, so two can't start the same person twice.
        ports.organization().structure().lock(scope).await?;
        let Some(mut employee) = ports.employees().find(scope, employee_id).await? else {
            return Ok((false, None));
        };
        if employee.status != EmployeeStatus::Incoming {
            return Ok((false, None));
        }
        let today = tenancy::today();
        let before = employee.clone();
        let mut details = details_of(&employee);
        details.status = EmployeeStatus::Active;
        // Started early: the day they started is today, not the one that was planned.
        details.hire_date = Some(employee.hire_date.map_or(today, |day| day.min(today)));
        let fields = details.changes(&employee);
        ports.employees().save(scope, &mut employee, &details).await?;
        // Their first agreement was to begin on the planned day, so it begins with them.
        let first = first_agreement(&ports.employments().of_employee(scope, employee.id).await?, today);
        let mut meta = json!({ "fields": fields });
        if let Some(change) = &first {
            ports.employments().redate(scope, change.id, today).await?;
            meta["agreement_moved_from"] = json!(change.terms.effective_date.to_string());
        }

        let entry = AuditEntry {
            action: AuditAction::Updated,
            subject: employee.employee_number.clone(),
            meta,
            before: Some(before.snapshot()),
            after: Some(employee.snapshot()),
        };
        ports.journal().audit(tenant, actor, entry).await?;
        let note = Note {
            reason: STARTED.to_owned(),
            effective_date: employee.hire_date.unwrap_or(today),
            source: if actor.is_some() {
                HistorySource::Form
            } else {
                HistorySource::System
            },
        };
        let changes = FieldChange::between(Some(&before.snapshot()), &employee.snapshot(), &fields);
        ports
            .history()
            .add(scope, employee.id, &changes, &note, actor.map(|user| user.sub.as_str()))
            .await?;
        let event = EmployeeEvent::new(EventName::Updated, &employee, fields);
        ports.journal().publish(tenant, actor, event).await?;

        // One still to be decided stays so, and goes onto the record once it is approved.
        let revocation = match first.filter(|change| change.approval == Approval::Approved) {
            Some(mut change) => {
                change.terms.effective_date = today;
                manage_employment::apply(ports, tenant, actor, &mut employee, &change).await?
            }
            None => None,
        };

        Ok((true, revocation))
    })
    .await?;
    manage_access::send(ports, revocation).await;

    Ok(started)
}

/// The first agreement of someone none is in force for yet, when it waits for a later day.
fn first_agreement(changes: &[EmploymentChange], today: Date) -> Option<EmploymentChange> {
    if EmploymentChange::in_force(changes).is_some() {
        return None;
    }

    changes
        .iter()
        .filter(|change| change.is_waiting() && change.terms.movement == Movement::Placement)
        .min_by_key(|change| (change.terms.effective_date, change.id))
        .filter(|change| change.terms.effective_date > today)
        .cloned()
}

fn details_of(employee: &Employee) -> EmployeeDetails {
    EmployeeDetails {
        employee_number: employee.employee_number.clone(),
        full_name: employee.full_name.clone(),
        email: employee.email.clone(),
        phone: employee.phone.clone(),
        birth_date: employee.birth_date,
        gender: employee.gender.clone(),
        department: employee.department.clone(),
        position: employee.position.clone(),
        hire_date: employee.hire_date,
        status: employee.status,
        address: employee.address.clone(),
    }
}
