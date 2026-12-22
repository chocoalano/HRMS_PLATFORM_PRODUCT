//! The months of attendance that those who count the workforce are given: one row per person per
//! month in which they had shifts. They are what the attendance report adds up, by the same
//! functions, on the clock of each person's site; they carry no punch and no place. Who reads them
//! is told by `branch_access`, as for every list of people.

use std::collections::{BTreeMap, HashSet};

use laravel::time::civil::Date;

use crate::domains::attendance::application::ports::Ports;
use crate::domains::attendance::application::services::manage_roster::Viewer;
use crate::domains::attendance::application::services::report_attendance::{self, Line};
use crate::domains::attendance::domain::SessionStatus;
use crate::shared::tenancy::TenantScope;

/// One person's shifts of one month. A day with two shifts counts twice.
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
    /// Shifts that have been and for which someone was expected: not days off, days to come, holidays,
    /// or leave.
    pub scheduled_days: u32,
    pub present_days: u32,
    pub late_days: u32,
    pub late_minutes: u32,
    pub absent_days: u32,
    /// Sessions that still wait for someone to look at them, among all of the month's.
    pub exceptions: u32,
}

/// The months of the days from `from` to `to`, both included, of those the request may see, by number
/// and month. A month cut by the period holds the days of the period only.
pub async fn monthly(ports: &impl Ports, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<MonthlyRow>> {
    let everyone = Viewer {
        employee_id: None,
        all: true,
        team: HashSet::new(),
    };
    let book = report_attendance::book(ports, scope, &everyone, from, to).await?;
    let mut months: BTreeMap<(String, u64, Date), Vec<&Line>> = BTreeMap::new();
    for line in &book.lines {
        let key = (
            line.person.number.clone(),
            line.person.id,
            line.session.work_date.first_of_month(),
        );
        months.entry(key).or_default().push(line);
    }

    Ok(months
        .into_iter()
        .map(|((_, _, month), lines)| {
            let person = &lines[0].person;
            let due: Vec<&&Line> = lines.iter().filter(|line| line.is_due()).collect();
            let count = |wanted: &dyn Fn(&&&Line) -> bool| {
                u32::try_from(due.iter().filter(|line| wanted(line)).count()).unwrap_or(u32::MAX)
            };

            MonthlyRow {
                employee_id: person.id,
                number: person.number.clone(),
                name: person.name.clone(),
                department: person.department.clone(),
                branch_id: person.branch_id,
                branch: person.branch.clone(),
                month,
                scheduled_days: count(&|_| true),
                present_days: count(&|line| line.session.was_present()),
                late_days: count(&|line| line.session.late_minutes > 0),
                late_minutes: due.iter().map(|line| line.session.late_minutes).sum(),
                absent_days: count(&|line| line.session.status == SessionStatus::Absent),
                exceptions: u32::try_from(lines.iter().filter(|line| line.session.is_exception()).count())
                    .unwrap_or(u32::MAX),
            }
        })
        .collect())
}
