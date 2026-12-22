//! The rows of the workforce that those who count it are given: one per person, and one per change
//! of employment. They carry no model and no way back to the records; who reads them is told by
//! `branch_access`, as for every list of people.

use std::collections::HashMap;

use laravel::time::civil::Date;

use crate::domains::employees::application::ports::Ports;
use crate::domains::employees::domain::repositories::{EmployeeRepository, EmploymentRepository};
use crate::domains::employees::domain::{Employee, EmployeeStatus, Movement};
use crate::domains::organization::{People as _, Person, Ports as _};
use crate::shared::tenancy::{TenantScope, branch_access};

/// One person of the workforce, as they stand on the day the figures are read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RosterRow {
    pub employee_id: u64,
    pub number: String,
    pub name: String,
    pub department: Option<String>,
    pub position: Option<String>,
    pub branch_id: Option<u64>,
    pub branch: Option<String>,
    /// `active`, `inactive`, `resigned`, `terminated`, or `removed` for a record that was deleted. The
    /// last three are people who left.
    pub status: &'static str,
    pub employment_type: Option<String>,
    pub joined_on: Option<Date>,
    /// The first day they are no longer employed, once they have left and the day is known.
    pub left_on: Option<Date>,
    pub gender: Option<String>,
    /// Whole years on the day asked; none without a birth date.
    pub age: Option<u32>,
    /// Whole months from the first day to the day asked, or to the day they left; none without a first day.
    pub tenure_months: Option<u32>,
}

/// One change of employment that took effect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovementRow {
    pub employee_id: u64,
    pub number: String,
    pub name: String,
    pub movement: &'static str,
    pub effective_date: Date,
    pub employment_type: &'static str,
    pub department: Option<String>,
    pub position: Option<String>,
    pub branch_id: Option<u64>,
    pub branch: Option<String>,
}

/// Everyone in the workforce, those who left included and those who have not yet started left out,
/// as the turnover report has them. Age and tenure are as of `as_of`.
pub async fn roster(ports: &impl Ports, scope: TenantScope, as_of: Date) -> laravel::Result<Vec<RosterRow>> {
    let people = ports.organization().people().all(scope).await?;
    let live: HashMap<u64, Employee> = ports
        .employees()
        .everyone(scope)
        .await?
        .into_iter()
        .map(|employee| (employee.id, employee))
        .collect();

    Ok(people
        .into_iter()
        .filter(|person| !person.incoming && branch_access::sees(person.id))
        .map(|person| {
            let record = live.get(&person.id);
            row_of(person, record, as_of)
        })
        .collect())
}

fn row_of(person: Person, record: Option<&Employee>, as_of: Date) -> RosterRow {
    let status = match record {
        None => "removed",
        Some(record) => status_word(record.status),
    };
    let until = person.left_on.map_or(as_of, |left| left.min(as_of));

    RosterRow {
        employee_id: person.id,
        number: person.number,
        name: person.name,
        department: person.department,
        position: person.position,
        branch_id: person.branch_id,
        branch: person.branch,
        status,
        employment_type: person.employment_type,
        joined_on: person.joined_on,
        left_on: person.left_on,
        gender: record.and_then(|record| record.gender.clone()),
        age: record
            .and_then(|record| record.birth_date)
            .and_then(|born| whole_years(born, as_of)),
        tenure_months: person.joined_on.and_then(|first| whole_months(first, until)),
    }
}

/// The changes that took effect from `from` to `to`, both days included, of those the request may
/// see, the earliest first.
pub async fn movements(
    ports: &impl Ports,
    scope: TenantScope,
    from: Date,
    to: Date,
) -> laravel::Result<Vec<MovementRow>> {
    let people: HashMap<u64, Person> = ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .map(|person| (person.id, person))
        .collect();
    let mut changes = ports.employments().applied(scope).await?;
    changes.retain(|change| from <= change.terms.effective_date && change.terms.effective_date <= to);
    changes.sort_by_key(|change| (change.terms.effective_date, change.id));

    Ok(changes
        .into_iter()
        .filter(|change| branch_access::sees(change.employee_id))
        .filter_map(|change| {
            let person = people.get(&change.employee_id)?;
            let terms = change.terms;

            Some(MovementRow {
                employee_id: person.id,
                number: person.number.clone(),
                name: person.name.clone(),
                movement: movement_word(terms.movement),
                effective_date: terms.effective_date,
                employment_type: terms.employment_type.as_str(),
                department: terms.department,
                position: terms.position,
                branch_id: terms.branch_id,
                branch: terms.branch,
            })
        })
        .collect())
}

fn status_word(status: EmployeeStatus) -> &'static str {
    match status {
        EmployeeStatus::Active => "active",
        EmployeeStatus::Inactive => "inactive",
        EmployeeStatus::Terminated => "terminated",
        EmployeeStatus::Resigned => "resigned",
        EmployeeStatus::Incoming => "incoming",
    }
}

fn movement_word(movement: Movement) -> &'static str {
    match movement {
        Movement::Placement => "placement",
        Movement::Renewal => "renewal",
        Movement::Permanent => "permanent",
        Movement::Promotion => "promotion",
        Movement::Mutation => "mutation",
        Movement::Demotion => "demotion",
        Movement::Termination => "termination",
        Movement::Resignation => "resignation",
        Movement::Correction => "correction",
    }
}

/// Whole months from `first` to `until`; none when `until` is before it.
fn whole_months(first: Date, until: Date) -> Option<u32> {
    if until < first {
        return None;
    }
    let months = (i32::from(until.year()) - i32::from(first.year())) * 12 + i32::from(until.month())
        - i32::from(first.month())
        - i32::from(until.day() < first.day());

    u32::try_from(months).ok()
}

fn whole_years(born: Date, on: Date) -> Option<u32> {
    whole_months(born, on).map(|months| months / 12)
}
