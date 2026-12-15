//! Overtime read back: the hours by person and department, and the work past a shift that nobody
//! asked to be paid for.

use std::collections::{BTreeMap, HashMap, HashSet};

use laravel::time::civil::Date;
use serde::Serialize;

use super::request_overtime;
use crate::domains::organization::{People as _, Person, Ports as _};
use crate::domains::overtime::OvertimeStatus;
use crate::domains::overtime::application::ports::{Attendance, Ports};
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::branch_access;

const NO_DEPARTMENT: &str = "Tanpa departemen";

#[derive(Debug, Serialize)]
pub struct PersonHours {
    pub name: String,
    pub department: String,
    pub minutes: u32,
    pub multiplied_hours: f64,
}

#[derive(Debug, Serialize)]
pub struct DepartmentHours {
    pub department: String,
    pub minutes: u32,
    pub multiplied_hours: f64,
}

#[derive(Debug, Serialize)]
pub struct Unasked {
    pub name: String,
    pub date: String,
    pub minutes: u32,
}

#[derive(Debug, Serialize)]
pub struct Summary {
    /// The most hours first.
    pub people: Vec<PersonHours>,
    pub departments: Vec<DepartmentHours>,
    pub unasked: Vec<Unasked>,
}

/// The overtime of a stretch of days.
pub async fn run(ports: &impl Ports, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Summary> {
    let people: HashMap<u64, Person> = ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .filter(|person| branch_access::sees(person.id))
        .map(|person| (person.id, person))
        .collect();
    let department = |person: &Person| person.department.clone().unwrap_or_else(|| NO_DEPARTMENT.to_owned());

    let lines = request_overtime::lines(ports, scope, None, from, to).await?;
    // Minutes, and those minutes times twice their multiplier.
    let mut theirs: HashMap<u64, (u32, u32)> = HashMap::new();
    let mut asked: HashSet<(u64, Date)> = HashSet::new();
    for line in &lines {
        if matches!(line.request.status, OvertimeStatus::Pending | OvertimeStatus::Approved) {
            asked.insert((line.request.employee_id, line.request.work_date));
        }
        if let Some(worth) = line.worth {
            let sums = theirs.entry(line.request.employee_id).or_default();
            sums.0 += worth.minutes;
            sums.1 += worth.weighted;
        }
    }
    let hours = |weighted: u32| f64::from(weighted) / 120.0;

    let mut by_department: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    let mut rows = Vec::new();
    for (employee_id, (minutes, weighted)) in theirs {
        let Some(person) = people.get(&employee_id) else {
            continue;
        };
        let sums = by_department.entry(department(person)).or_default();
        sums.0 += minutes;
        sums.1 += weighted;
        rows.push(PersonHours {
            name: person.name.clone(),
            department: department(person),
            minutes,
            multiplied_hours: hours(weighted),
        });
    }
    rows.sort_by(|one, other| (other.minutes, &one.name).cmp(&(one.minutes, &other.name)));

    let mut exempt: HashMap<u64, bool> = HashMap::new();
    let mut unasked = Vec::new();
    for (employee_id, date, minutes) in ports.attendance().beyond_shift(scope, from, to).await? {
        let Some(person) = people.get(&employee_id) else {
            continue;
        };
        if asked.contains(&(employee_id, date)) {
            continue;
        }
        // Those whose position earns no overtime are not missing a request.
        let skipped = match exempt.get(&employee_id) {
            Some(known) => *known,
            None => {
                let found = request_overtime::is_exempt(ports, scope, person).await?;
                exempt.insert(employee_id, found);
                found
            }
        };
        if !skipped {
            unasked.push(Unasked {
                name: person.name.clone(),
                date: date.to_string(),
                minutes,
            });
        }
    }
    unasked.sort_by(|one, other| (&one.date, &one.name).cmp(&(&other.date, &other.name)));

    Ok(Summary {
        people: rows,
        departments: by_department
            .into_iter()
            .map(|(department, (minutes, weighted))| DepartmentHours {
                department,
                minutes,
                multiplied_hours: hours(weighted),
            })
            .collect(),
        unasked,
    })
}
