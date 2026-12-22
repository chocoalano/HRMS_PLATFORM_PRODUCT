use laravel::db;
use serde_json::json;

use super::link_account as linking;
use crate::domains::employees::application::commands::Starting;
use crate::domains::employees::application::ports::{Journal, Ports};
use crate::domains::employees::domain::repositories::{EmployeeRepository, EmploymentRepository, HistoryRepository};
use crate::domains::employees::domain::{
    AuditAction, AuditEntry, Conflict, Employee, EmployeeDetails, EmployeeEvent, EmploymentTerms, EventName,
    FieldChange, HistorySource, Movement, Note, conflicts, incoming_problem,
};
use crate::domains::organization::{Approval, Ports as _, StructureRepository, manage_structure};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::branch_access;
use crate::shared::tenancy::{Tenant, TenantScope};

const FIRST: &str = "Data awal karyawan";

/// Adds an employee, linked to the account with its email if there is one, with its audit event, the
/// start of its history and, when told, how the person is employed.
pub async fn run(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    details: EmployeeDetails,
    starting: Starting,
) -> laravel::Result<Result<Employee, Conflict>> {
    let scope = TenantScope::of(tenant);
    if let Some(conflict) = incoming_problem(None, &details, tenancy::today()) {
        return Ok(Err(conflict));
    }
    let created = db::transaction(async |_| {
        // Saves take turns, so two can't both find the same email free.
        ports.organization().structure().lock(scope).await?;
        if let Some(conflict) = conflicts(ports.employees(), scope, &details, None).await? {
            return Ok(Err(conflict));
        }
        let mut employee = ports.employees().insert(scope, &details).await?;
        // Someone limited to branches adds people to theirs, or they could not see whom they added.
        if branch_access::limit().is_some()
            && let Some(branch_id) = branch_access::of(scope, actor.id).await?.first()
            && let Some(branch) = manage_structure::branches(ports.organization())
                .await?
                .into_iter()
                .find(|branch| branch.id == *branch_id)
        {
            ports
                .employees()
                .place(scope, &mut employee, branch.id, &branch.name)
                .await?;
        }
        linking::link_new(ports, tenant, &mut employee).await?;
        let today = tenancy::today();
        let note = Note {
            reason: starting.reason.clone().unwrap_or_else(|| FIRST.to_owned()),
            effective_date: starting.effective_date.or(employee.hire_date).unwrap_or(today),
            source: HistorySource::Form,
        };
        let changes = FieldChange::of_new(&employee.snapshot());
        ports
            .history()
            .add(scope, employee.id, &changes, &note, Some(&actor.sub))
            .await?;
        if let Some((employment_type, contract_end)) = starting.employment {
            let terms = EmploymentTerms {
                movement: Movement::Placement,
                employment_type,
                position: None,
                department: None,
                branch_id: None,
                branch: None,
                manager_id: None,
                contract_end,
                effective_date: note.effective_date,
                reason: note.reason.clone(),
                affects_salary: false,
                document_id: None,
                never_started: false,
            };
            // The first agreement is part of adding the person, so it waits for nobody.
            let change = ports
                .employments()
                .add(scope, employee.id, &terms, &actor.sub, Approval::Approved)
                .await?;
            // One dated ahead is applied on its day, as any other.
            if terms.effective_date <= today {
                ports.employments().mark_applied(scope, change.id).await?;
            }
        }
        let entry = AuditEntry {
            action: AuditAction::Created,
            subject: employee.employee_number.clone(),
            meta: json!({ "employee_number": employee.employee_number }),
            before: None,
            after: Some(employee.snapshot()),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        let event = EmployeeEvent::new(EventName::Created, &employee, Vec::new());
        ports.journal().publish(tenant, Some(actor), event).await?;

        Ok(Ok(employee))
    })
    .await;

    match created {
        Ok(created) => Ok(created),
        // Someone took the number between the check and the write.
        Err(error) if db::is_unique_violation(&error) => Ok(Err(Conflict::Number)),
        Err(error) => Err(error),
    }
}
