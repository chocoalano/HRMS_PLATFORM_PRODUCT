//! Who is away in a month, as far as the person looking may know: their manager, those under the
//! same manager, and those who report to them. Whoever keeps leave sees everyone.

use laravel::time::ToSpan;
use laravel::time::civil::{Date, Weekday};

use crate::domains::leave::application::ports::{Calendar, Ports};
use crate::domains::leave::domain::repositories::LeaveRepository;
use crate::domains::leave::domain::{CollectiveDay, LeaveStatus, Portion};
use crate::domains::organization::{People as _, Person, Ports as _, ReportingLine, manage_reporting, manager_on};
use crate::shared::tenancy;
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::branch_access;

/// What someone is to the person looking.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Relation {
    Own,
    Manager,
    Peer,
    Report,
    Other,
}

#[derive(Debug)]
pub struct Away {
    pub day: Date,
    /// The kind of leave, or only that they are on leave.
    pub label: String,
    pub portion: Option<Portion>,
    pub pending: bool,
}

#[derive(Debug)]
pub struct Member {
    pub person: Person,
    pub relation: Relation,
    pub away: Vec<Away>,
}

#[derive(Debug)]
pub struct Day {
    pub date: Date,
    /// Nobody on the ordinary week works it.
    pub off: bool,
    pub holiday: Option<String>,
    pub collective: Option<String>,
}

#[derive(Debug)]
pub struct Month {
    pub days: Vec<Day>,
    pub members: Vec<Member>,
}

fn relation(lines: &[ReportingLine], viewer: Option<u64>, other: u64, on: Date) -> Relation {
    let Some(viewer) = viewer else { return Relation::Other };
    let mine = manager_on(lines, viewer, on);
    let theirs = manager_on(lines, other, on);
    if other == viewer {
        Relation::Own
    } else if mine == Some(other) {
        Relation::Manager
    } else if theirs == Some(viewer) {
        Relation::Report
    } else if mine.is_some() && mine == theirs {
        Relation::Peer
    } else {
        Relation::Other
    }
}

/// The month from `from` to `to`, for the person looking, who sees everyone with `sees_all`.
pub async fn month(
    ports: &impl Ports,
    scope: TenantScope,
    viewer: Option<u64>,
    sees_all: bool,
    from: Date,
    to: Date,
) -> laravel::Result<Month> {
    let lines = manage_reporting::lines(ports.organization(), scope).await?;
    let now = tenancy::today();
    let mut members: Vec<Member> = ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .filter(|person| !person.incoming && (!person.has_left || person.left_on.is_some_and(|left| left > from)))
        .map(|person| Member {
            relation: relation(&lines, viewer, person.id, now),
            person,
            away: Vec::new(),
        })
        .filter(|member| (sees_all || member.relation != Relation::Other) && branch_access::sees(member.person.id))
        .collect();
    members.sort_by(|one, two| (one.relation, &one.person.name).cmp(&(two.relation, &two.person.name)));

    let collective = ports.leave().collective_days(scope, from, to).await?;
    let types = ports.leave().types(scope).await?;
    let requests = ports.leave().requests_between(scope, from, to).await?;
    for member in &mut members {
        // The kind of leave, and what still waits, concern only whoever answers for it.
        let knows = sees_all || matches!(member.relation, Relation::Own | Relation::Report);
        for request in requests.iter().filter(|one| one.employee_id == member.person.id) {
            let pending = match request.status {
                LeaveStatus::Approved => false,
                LeaveStatus::Pending if knows => true,
                _ => continue,
            };
            let label = types
                .iter()
                .find(|kind| knows && kind.id == request.leave_type_id)
                .map_or_else(|| "Cuti".to_owned(), |kind| kind.details.name.clone());
            let mut day = request.starts_on.max(from);
            while day <= request.ends_on.min(to) {
                member.away.push(Away {
                    day,
                    label: label.clone(),
                    portion: request.portion,
                    pending,
                });
                day = day.checked_add(1.day())?;
            }
        }
        for one in collective.iter().filter(|one| one.takes(member.person.id)) {
            if !member.away.iter().any(|away| away.day == one.day) {
                member.away.push(Away {
                    day: one.day,
                    label: one.name.clone(),
                    portion: None,
                    pending: false,
                });
            }
        }
        member.away.sort_by_key(|one| one.day);
    }

    Ok(Month {
        days: days(ports, scope, &collective, from, to).await?,
        members,
    })
}

async fn days(
    ports: &impl Ports,
    scope: TenantScope,
    collective: &[CollectiveDay],
    from: Date,
    to: Date,
) -> laravel::Result<Vec<Day>> {
    let (week_days, holidays) = ports.calendar().week(scope, from, to).await?;
    let mut days = Vec::new();
    let mut date = from;
    while date <= to {
        let holiday = holidays
            .iter()
            .find(|(day, _)| *day == date)
            .map(|(_, name)| name.clone());
        let weekend = match date.weekday() {
            Weekday::Sunday => true,
            Weekday::Saturday => week_days == 5,
            _ => false,
        };
        days.push(Day {
            date,
            off: weekend || holiday.is_some(),
            holiday,
            collective: collective
                .iter()
                .find(|one| one.day == date)
                .map(|one| one.name.clone()),
        });
        date = date.checked_add(1.day())?;
    }

    Ok(days)
}
