//! The overtime that those who count the workforce are given: what was approved and worked, by
//! person and month, in minutes. It is the overtime report's own count, from the same lines. What it
//! is paid is figured by payroll, which reads overtime, so no money is here. Who reads them is told
//! by `branch_access`, as for every list of people.

use std::collections::{BTreeMap, HashMap};

use laravel::time::civil::Date;

use super::request_overtime;
use crate::domains::organization::{People as _, Person, Ports as _};
use crate::domains::overtime::application::ports::Ports;
use crate::shared::tenancy::{TenantScope, branch_access};

/// One person's overtime of one month.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonthlyRow {
    pub employee_id: u64,
    pub number: String,
    pub name: String,
    pub department: Option<String>,
    pub branch_id: Option<u64>,
    pub branch: Option<String>,
    /// The first day of the month.
    pub month: Date,
    /// Approved requests whose day has come.
    pub requests: u32,
    /// Minutes at work that the requests asked for.
    pub minutes: u32,
    /// The minutes times twice their multiplier: 120 of them are an hour's pay at the usual rate.
    pub weighted_units: u32,
}

/// The overtime of the days from `from` to `to`, both included, of those the request may see, by
/// number and month.
pub async fn monthly(ports: &impl Ports, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<MonthlyRow>> {
    let people: HashMap<u64, Person> = ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .filter(|person| branch_access::sees(person.id))
        .map(|person| (person.id, person))
        .collect();
    let mut months: BTreeMap<(String, u64, Date), (u32, u32, u32)> = BTreeMap::new();
    for line in request_overtime::lines(ports, scope, None, from, to).await? {
        let (Some(worth), Some(person)) = (line.worth, people.get(&line.request.employee_id)) else {
            continue;
        };
        let key = (
            person.number.clone(),
            person.id,
            line.request.work_date.first_of_month(),
        );
        let sums = months.entry(key).or_default();
        sums.0 += 1;
        sums.1 += worth.minutes;
        sums.2 += worth.weighted;
    }

    Ok(months
        .into_iter()
        .filter_map(|((_, id, month), (requests, minutes, weighted_units))| {
            let person = people.get(&id)?;

            Some(MonthlyRow {
                employee_id: person.id,
                number: person.number.clone(),
                name: person.name.clone(),
                department: person.department.clone(),
                branch_id: person.branch_id,
                branch: person.branch.clone(),
                month,
                requests,
                minutes,
                weighted_units,
            })
        })
        .collect())
}
