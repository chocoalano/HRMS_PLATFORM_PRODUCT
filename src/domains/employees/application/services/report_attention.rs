//! What needs someone to act: agreements running out, papers missing and things not returned.

use std::collections::{BTreeMap, HashSet};

use laravel::time::civil::Date;

use crate::domains::employees::application::ports::Ports;
use crate::domains::employees::domain::repositories::{
    AssetRepository, DocumentRepository, EmployeeRepository, EmploymentRepository,
};
use crate::domains::employees::domain::{DocumentKind, Employee, EmployeeCriteria, EmployeeStatus, EmploymentChange};
use crate::domains::organization::{People as _, Ports as _, manage_reporting, manager_on};
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::branch_access;

/// How far ahead an agreement's end is worth seeing.
const HORIZON: i64 = 90;

/// The papers every record should hold.
const EXPECTED: [DocumentKind; 2] = [DocumentKind::Ktp, DocumentKind::Contract];

pub struct EndingContract {
    pub employee: Employee,
    pub ends: Date,
    /// Below zero once it is over.
    pub days_left: i64,
    /// The primary manager, who is responsible for the decision.
    pub manager: Option<String>,
    /// A change already asked for and not yet on the record.
    pub decision: Option<EmploymentChange>,
}

pub struct Attention {
    /// The soonest to end first, those already over before the rest.
    pub contracts: Vec<EndingContract>,
    /// Active employees and what they lack, by employee number.
    pub missing_documents: Vec<(Employee, Vec<DocumentKind>)>,
    /// Those who left and the names of what they still hold, by employee number.
    pub unreturned: Vec<(Employee, Vec<String>)>,
}

pub async fn run(ports: &impl Ports, scope: TenantScope, today: Date) -> laravel::Result<Attention> {
    let mut employees = ports.employees().matching(scope, &EmployeeCriteria::default()).await?;
    employees.sort_by(|a, b| a.employee_number.cmp(&b.employee_number));

    let mut agreements: BTreeMap<u64, Vec<EmploymentChange>> = BTreeMap::new();
    for change in ports.employments().applied(scope).await? {
        agreements.entry(change.employee_id).or_default().push(change);
    }
    let papers: HashSet<(u64, DocumentKind)> = ports.documents().kinds_held(scope).await?.into_iter().collect();
    let mut held: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    for (employee_id, asset) in ports.assets().unreturned(scope).await? {
        held.entry(employee_id).or_default().push(asset.handover.name);
    }

    let mut attention = Attention {
        contracts: Vec::new(),
        missing_documents: Vec::new(),
        unreturned: Vec::new(),
    };
    for employee in employees {
        if employee.status.has_left() {
            if let Some(assets) = held.remove(&employee.id) {
                attention.unreturned.push((employee, assets));
            }
            continue;
        }
        let ends = agreements
            .get(&employee.id)
            .and_then(|changes| EmploymentChange::in_force(changes))
            .and_then(|change| change.terms.contract_end);
        // An agreement that has not begun is nothing to decide about yet.
        if let Some(ends) = ends.filter(|_| employee.status != EmployeeStatus::Incoming) {
            let days_left = i64::from((ends - today).get_days());
            if days_left <= HORIZON {
                attention.contracts.push(EndingContract {
                    employee: employee.clone(),
                    ends,
                    days_left,
                    manager: None,
                    decision: None,
                });
            }
        }
        if employee.status == EmployeeStatus::Active {
            let missing: Vec<DocumentKind> = EXPECTED
                .into_iter()
                .filter(|kind| !papers.contains(&(employee.id, *kind)))
                .collect();
            if !missing.is_empty() {
                attention.missing_documents.push((employee, missing));
            }
        }
    }
    attention.contracts.sort_by_key(|contract| contract.ends);
    decide_and_assign(ports, scope, today, &mut attention.contracts).await?;

    Ok(attention)
}

/// Says of each ending agreement who is responsible and whether something was asked already.
async fn decide_and_assign(
    ports: &impl Ports,
    scope: TenantScope,
    today: Date,
    contracts: &mut [EndingContract],
) -> laravel::Result<()> {
    if contracts.is_empty() {
        return Ok(());
    }
    let organization = ports.organization();
    let lines = manage_reporting::lines(organization, scope).await?;
    let mut people = organization.people().all(scope).await?;
    people.retain(|person| branch_access::sees(person.id));
    for contract in contracts {
        contract.manager = manager_on(&lines, contract.employee.id, today)
            .and_then(|manager| people.iter().find(|person| person.id == manager && person.here()))
            .map(|manager| manager.name.clone());
        let changes = ports.employments().of_employee(scope, contract.employee.id).await?;
        // One that leaves this end where it is decides nothing about it.
        contract.decision = changes
            .into_iter()
            .find(|change| change.is_waiting() && change.terms.contract_end != Some(contract.ends));
    }

    Ok(())
}
