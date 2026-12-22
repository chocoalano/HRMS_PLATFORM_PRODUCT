//! Who joined and who left, month by month.

use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde::Serialize;

use crate::domains::organization::{People as _, Person};
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::branch_access;

const MONTHS: i64 = 12;

#[derive(Debug, Serialize)]
pub struct Month {
    /// `YYYY-MM`.
    pub month: String,
    pub joined: u32,
    pub left: u32,
    /// Those employed at the end of the month.
    pub headcount: u32,
    /// Those who left, as a percentage of the average headcount.
    pub rate: f64,
}

/// The twelve months up to the one `today` is in, oldest first.
pub async fn run(
    organization: &impl crate::domains::organization::Ports,
    scope: TenantScope,
    today: Date,
) -> laravel::Result<Vec<Month>> {
    let mut people = organization.people().all(scope).await?;
    people.retain(|person| !person.incoming && branch_access::sees(person.id));
    let count = |wanted: &dyn Fn(&Person) -> bool| {
        u32::try_from(people.iter().filter(|person| wanted(person)).count()).unwrap_or(u32::MAX)
    };
    // Someone who left with no day on record can't be placed in any month.
    let employed = |person: &Person, day: Date| {
        person.joined_on.is_none_or(|joined| joined <= day)
            && (!person.has_left || person.left_on.is_some_and(|left| left > day))
    };

    let mut months = Vec::new();
    for back in (0..MONTHS).rev() {
        let first = today.first_of_month().checked_sub(back.months())?;
        let last = first.last_of_month();
        let before = first.checked_sub(1.day())?;
        let within = |day: Option<Date>| day.is_some_and(|day| first <= day && day <= last);
        let start = count(&|person| employed(person, before));
        let headcount = count(&|person| employed(person, last));
        let left = count(&|person| person.has_left && within(person.left_on));
        let average = f64::from(start + headcount) / 2.0;
        months.push(Month {
            month: first.strftime("%Y-%m").to_string(),
            joined: count(&|person| within(person.joined_on)),
            left,
            headcount,
            rate: if average > 0.0 {
                (f64::from(left) * 1000.0 / average).round() / 10.0
            } else {
                0.0
            },
        });
    }

    Ok(months)
}
