//! Reading attendance back.

use std::collections::{BTreeMap, HashMap, HashSet};

use laravel::time::Timestamp;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde_json::json;

use crate::domains::attendance::application::ports::{Journal, Ports, TimeOff as _};
use crate::domains::attendance::application::services::manage_roster::Viewer;
use crate::domains::attendance::application::services::review_requests;
use crate::domains::attendance::domain::repositories::{
    CalendarRepository, CorrectionRepository, PunchRepository, RosterRepository, SiteRepository,
};
use crate::domains::attendance::domain::{
    Assignment, AuditAction, AuditEntry, Away, CORRECTION_DAYS, Correction, Direction, Punch, Punched, RosterEntry,
    Session, SessionStatus, Shift, Site, Zone, corrected, evaluate, excuse, still_open,
};
use crate::domains::organization::{People as _, Person, Ports as _, manage_delegations};
use crate::shared::auth::User;
use crate::shared::files::spreadsheet;
use crate::shared::tenancy;
use crate::shared::tenancy::branch_access;
use crate::shared::tenancy::{Tenant, TenantScope};

/// How far back someone's own page looks, and how far ahead.
const BEHIND_DAYS: i64 = 14;
const AHEAD_DAYS: i64 = 7;

/// What someone sees of their own attendance.
#[derive(Debug)]
pub struct Mine {
    /// None when the account has no record of someone still working.
    pub person: Option<Person>,
    /// Where they may clock in today, and whether each leaves the radius open.
    pub places: Vec<(Site, bool)>,
    pub zone: Zone,
    pub today: Date,
    /// What the next punch is.
    pub next: Direction,
    /// The past days and today, oldest first; then the days ahead.
    pub sessions: Vec<Session>,
    pub shifts: Vec<Shift>,
    /// What they asked to have put right, newest first.
    pub corrections: Vec<Correction>,
    /// The shifts of the days that can still be put right, oldest first.
    pub correctable: Vec<RosterEntry>,
}

pub async fn mine(ports: &impl Ports, scope: TenantScope, user_id: u64) -> laravel::Result<Mine> {
    let person = manage_delegations::person_of(ports.organization(), scope, user_id).await?;
    let now = laravel::now().timestamp();
    let sites = ports.sites().sites(scope).await?;
    let shifts = ports.rosters().shifts(scope).await?;
    let Some(person) = person else {
        return Ok(Mine {
            person: None,
            places: Vec::new(),
            zone: Zone::fallback(),
            today: crate::shared::tenancy::date_of(now),
            next: Direction::In,
            sessions: Vec::new(),
            shifts,
            corrections: Vec::new(),
            correctable: Vec::new(),
        });
    };

    let assigned: Vec<(Assignment, Site)> = ports
        .sites()
        .assignments(scope)
        .await?
        .into_iter()
        .filter(|one| one.employee_id == person.id)
        .filter_map(|one| {
            let site = sites.iter().find(|site| site.id == one.site_id && !site.archived)?;

            Some((one, site.clone()))
        })
        .collect();
    let places_for = |direction: Direction| -> Vec<(Site, bool)> {
        assigned
            .iter()
            .filter(|(one, site)| one.serves(direction, site.details.zone.date(now)))
            .map(|(one, site)| (site.clone(), one.flexible))
            .collect()
    };
    let arriving = places_for(Direction::In);
    let zone = arriving
        .first()
        .or(places_for(Direction::Out).first())
        .map_or(Zone::fallback(), |(site, _)| site.details.zone);
    let today = zone.date(now);
    let from = today.checked_sub(BEHIND_DAYS.days())?;
    let to = today.checked_add(AHEAD_DAYS.days())?;
    let entries = ports.rosters().entries_of(scope, person.id, from, to).await?;
    let punched: Vec<Punched> = ports
        .punches()
        .of(scope, person.id, from, to)
        .await?
        .iter()
        .map(Punched::from)
        .collect();
    let mut corrections = ports
        .corrections()
        .of(scope, person.id, today.checked_sub(CORRECTION_DAYS.days())?, to)
        .await?;
    let punched = corrected(punched, &corrections);
    corrections.reverse();
    let next = match still_open(&punched, &entries, now, zone)? {
        Some(_) => Direction::Out,
        None => Direction::In,
    };
    let mut sessions = evaluate(&entries, &punched, now, zone)?;
    Excuses::read(ports, scope, from, to)
        .await?
        .apply(person.id, &mut sessions, zone)?;
    let places = match next {
        Direction::In => arriving,
        Direction::Out => places_for(Direction::Out),
    };
    let mut correctable = ports
        .rosters()
        .entries_of(scope, person.id, today.checked_sub(CORRECTION_DAYS.days())?, today)
        .await?;
    correctable.retain(|entry| entry.hours.is_some());

    Ok(Mine {
        person: Some(person),
        places,
        zone,
        today,
        next,
        sessions,
        shifts,
        corrections,
        correctable,
    })
}

/// How far attendance is set up, for the tenant and for one person.
#[derive(Debug, Default)]
pub struct Setup {
    pub has_site: bool,
    pub has_shift: bool,
    /// Someone may clock in somewhere today.
    pub has_assignment: bool,
    /// The person may.
    pub own_site: bool,
    pub punched: bool,
}

/// `person` is the employee record of whoever asks, when they have one.
pub async fn setup(ports: &impl Ports, scope: TenantScope, person: Option<u64>) -> laravel::Result<Setup> {
    let sites = ports.sites().sites(scope).await?;
    let assigned: Vec<Assignment> = ports
        .sites()
        .assignments(scope)
        .await?
        .into_iter()
        .filter(|one| {
            sites.iter().any(|site| {
                site.id == one.site_id
                    && !site.archived
                    && one.holds_on(site.details.zone.date(laravel::now().timestamp()))
            })
        })
        .collect();
    let shifts = ports.rosters().shifts(scope).await?;

    Ok(Setup {
        has_site: sites.iter().any(|site| !site.archived),
        has_shift: shifts.iter().any(|shift| !shift.archived),
        has_assignment: !assigned.is_empty(),
        own_site: assigned.iter().any(|one| Some(one.employee_id) == person),
        punched: match person {
            Some(person) => ports.punches().has_any(scope, person).await?,
            None => false,
        },
    })
}

/// How long an exception stays on the list.
const OPEN_DAYS: i64 = 31;

/// One session of one person, with what is needed to show it.
#[derive(Debug)]
pub struct Line {
    pub person: Person,
    /// The clock their day is read by.
    pub zone: Zone,
    /// Where they were assigned during the period.
    pub site_ids: Vec<u64>,
    pub session: Session,
}

impl Line {
    /// A shift that has been and for which someone was expected: not a day off, a day to come, a
    /// holiday, or leave. The branch comparison and the figures offered to analytics count these.
    pub fn is_due(&self) -> bool {
        let shift = self.session.entry.as_ref().is_some_and(|entry| entry.hours.is_some());
        let been = !matches!(
            self.session.status,
            SessionStatus::Off | SessionStatus::Upcoming | SessionStatus::Holiday | SessionStatus::OnLeave
        );

        shift && been
    }
}

/// The attendance of those a viewer oversees, over a period.
#[derive(Debug)]
pub struct Book {
    /// By day, then by name.
    pub lines: Vec<Line>,
    /// Punches that carry an anomaly, oldest first.
    pub anomalies: Vec<(Person, Punch)>,
    pub people: Vec<Person>,
    pub sites: Vec<Site>,
    pub shifts: Vec<Shift>,
    /// Those overseen, with what the roster says of them.
    pub rostered: Vec<Rostered>,
}

/// One person's place in the roster of a period.
#[derive(Debug)]
pub struct Rostered {
    pub person: Person,
    pub site_ids: Vec<u64>,
    /// Each day they have an entry on, and whether it is a shift rather than a day off.
    pub days: HashMap<Date, bool>,
}

/// Which part of a book to keep.
#[derive(Clone, Debug, Default)]
pub struct Filter {
    pub site_id: Option<u64>,
    pub department: Option<String>,
}

impl Filter {
    pub fn keeps(&self, line: &Line) -> bool {
        self.keeps_person(&line.person, &line.site_ids)
    }

    fn keeps_person(&self, person: &Person, site_ids: &[u64]) -> bool {
        self.site_id.is_none_or(|site| site_ids.contains(&site))
            && self
                .department
                .as_ref()
                .is_none_or(|department| person.department.as_ref() == Some(department))
    }
}

pub async fn book(
    ports: &impl Ports,
    scope: TenantScope,
    viewer: &Viewer,
    from: Date,
    to: Date,
) -> laravel::Result<Book> {
    let now = laravel::now().timestamp();
    let mut people = ports.organization().people().all(scope).await?;
    people.retain(|person| branch_access::sees(person.id));
    let sites = ports.sites().sites(scope).await?;
    let shifts = ports.rosters().shifts(scope).await?;
    let assignments = ports.sites().assignments(scope).await?;
    let excuses = Excuses::read(ports, scope, from, to).await?;

    let mut entries: HashMap<u64, Vec<_>> = HashMap::new();
    for entry in ports.rosters().entries(scope, from, to).await? {
        entries.entry(entry.employee_id).or_default().push(entry);
    }
    let mut punches: HashMap<u64, Vec<Punch>> = HashMap::new();
    for punch in ports.punches().between(scope, from, to).await? {
        punches.entry(punch.employee_id).or_default().push(punch);
    }
    let mut corrections: HashMap<u64, Vec<Correction>> = HashMap::new();
    for correction in ports.corrections().between(scope, from, to).await? {
        corrections.entry(correction.employee_id).or_default().push(correction);
    }

    let mut lines = Vec::new();
    let mut anomalies = Vec::new();
    let mut rostered = Vec::new();
    for person in people.iter().filter(|person| viewer.oversees(person.id)) {
        let due = entries.remove(&person.id).unwrap_or_default();
        let done = punches.remove(&person.id).unwrap_or_default();
        let asked = corrections.remove(&person.id).unwrap_or_default();
        let site_ids: Vec<u64> = assignments
            .iter()
            .filter(|one| {
                one.employee_id == person.id
                    && one.starts_on <= to
                    && one.ends_on.is_none_or(|last| last >= from && last >= one.starts_on)
            })
            .map(|one| one.site_id)
            .collect();
        // By the latest assignment of the period: someone who moved is read by where they are now.
        let zone = assignments
            .iter()
            .filter(|one| one.employee_id == person.id && site_ids.contains(&one.site_id) && one.starts_on <= to)
            .max_by_key(|one| (one.starts_on, one.id))
            .and_then(|one| sites.iter().find(|site| site.id == one.site_id))
            .map_or(Zone::fallback(), |site| site.details.zone);
        let mut days: HashMap<Date, bool> = HashMap::new();
        for entry in &due {
            *days.entry(entry.work_date).or_default() |= entry.hours.is_some();
        }
        rostered.push(Rostered {
            person: person.clone(),
            site_ids: site_ids.clone(),
            days,
        });
        let punched = corrected(done.iter().map(Punched::from).collect(), &asked);
        let mut sessions = evaluate(&due, &punched, now, zone)?;
        excuses.apply(person.id, &mut sessions, zone)?;
        for session in sessions {
            lines.push(Line {
                person: person.clone(),
                zone,
                site_ids: site_ids.clone(),
                session,
            });
        }
        anomalies.extend(
            done.into_iter()
                .filter(|punch| punch.outside || punch.low_accuracy || punch.mocked || punch.on_network == Some(false))
                .map(|punch| (person.clone(), punch)),
        );
    }
    lines.sort_by(|one, other| {
        (one.session.work_date, &one.person.name).cmp(&(other.session.work_date, &other.person.name))
    });
    anomalies.sort_by_key(|(_, punch)| punch.received_at);

    Ok(Book {
        lines,
        anomalies,
        people,
        sites,
        shifts,
        rostered,
    })
}

/// How many of those overseen the roster covers on one day.
#[derive(Debug)]
pub struct Coverage {
    pub date: Date,
    pub people: u32,
    pub scheduled: u32,
    pub off: u32,
    /// Nothing says whether they are to come.
    pub unscheduled: u32,
}

/// The roster's coverage of each day of the book's period, of those employed that day.
pub fn coverage(book: &Book, filter: &Filter, from: Date, to: Date) -> laravel::Result<Vec<Coverage>> {
    let mut days = Vec::new();
    let mut date = from;
    while date <= to {
        let mut day = Coverage {
            date,
            people: 0,
            scheduled: 0,
            off: 0,
            unscheduled: 0,
        };
        for one in &book.rostered {
            let employed = one.person.joined_on.is_none_or(|joined| joined <= date)
                && (!one.person.has_left || one.person.left_on.is_some_and(|left| left > date));
            if !employed || !filter.keeps_person(&one.person, &one.site_ids) {
                continue;
            }
            day.people += 1;
            match one.days.get(&date) {
                Some(true) => day.scheduled += 1,
                Some(false) => day.off += 1,
                None => day.unscheduled += 1,
            }
        }
        days.push(day);
        date = date.checked_add(1.day())?;
    }

    Ok(days)
}

/// What the shifts of one branch came to over a period.
#[derive(Debug)]
pub struct BranchRecap {
    pub branch: String,
    pub people: u32,
    /// Shifts that have been and for which someone was expected.
    pub due: u32,
    pub present: u32,
    pub late: u32,
    pub late_minutes: u32,
    pub absent: u32,
    /// Present as a percentage of due.
    pub rate: u32,
}

const NO_BRANCH: &str = "Tanpa cabang";

/// One row per branch with anyone on a shift that has been, by name.
pub fn branches<'a>(lines: impl Iterator<Item = &'a Line>) -> Vec<BranchRecap> {
    let mut theirs: BTreeMap<String, Vec<&Line>> = BTreeMap::new();
    for line in lines {
        if line.is_due() {
            let branch = line.person.branch.clone().unwrap_or_else(|| NO_BRANCH.to_owned());
            theirs.entry(branch).or_default().push(line);
        }
    }
    let count = |number: usize| u32::try_from(number).unwrap_or(u32::MAX);

    theirs
        .into_iter()
        .map(|(branch, lines)| {
            let counted =
                |wanted: fn(&Session) -> bool| count(lines.iter().filter(|line| wanted(&line.session)).count());
            let due = count(lines.len());
            let present = counted(Session::was_present);

            BranchRecap {
                branch,
                people: count(lines.iter().map(|line| line.person.id).collect::<HashSet<_>>().len()),
                due,
                present,
                late: counted(|session| session.late_minutes > 0),
                late_minutes: lines.iter().map(|line| line.session.late_minutes).sum(),
                absent: counted(|session| session.status == SessionStatus::Absent),
                rate: (present * 100 + due / 2) / due,
            }
        })
        .collect()
}

/// Staying at least this long past the end of a shift is worth asking about.
const BEYOND_MINUTES: i64 = 30;

/// Who stayed past the end of a shift, on which day and for how many minutes.
pub async fn beyond_shift(
    ports: &impl Ports,
    scope: TenantScope,
    from: Date,
    to: Date,
) -> laravel::Result<Vec<(u64, Date, u32)>> {
    let everyone = Viewer {
        employee_id: None,
        all: true,
        team: HashSet::new(),
    };
    let mut found = Vec::new();
    for line in book(ports, scope, &everyone, from, to).await?.lines {
        let hours = line.session.entry.as_ref().and_then(|entry| entry.hours);
        let (Some(hours), Some(left)) = (hours, line.session.clock_out) else {
            continue;
        };
        let end = hours.bounds(line.session.work_date, line.zone)?.1;
        let beyond = (left.as_second() - end.as_second()) / 60;
        if beyond >= BEYOND_MINUTES {
            let minutes = u32::try_from(beyond).unwrap_or(u32::MAX);
            found.push((line.person.id, line.session.work_date, minutes));
        }
    }

    Ok(found)
}

/// What one person's sessions of a period add up to.
#[derive(Debug)]
pub struct Recap {
    pub person: Person,
    pub days_present: u32,
    pub late_days: u32,
    pub late_minutes: u32,
    pub early_minutes: u32,
    pub exceptions: u32,
}

/// One row per person with anything on the period, by name.
pub fn recap<'a>(lines: impl Iterator<Item = &'a Line>) -> Vec<Recap> {
    let mut theirs: HashMap<u64, Vec<&Line>> = HashMap::new();
    for line in lines {
        theirs.entry(line.person.id).or_default().push(line);
    }
    let days = |lines: &[&Line], wanted: fn(&Session) -> bool| {
        let dates: HashSet<Date> = lines
            .iter()
            .filter(|line| wanted(&line.session))
            .map(|line| line.session.work_date)
            .collect();

        u32::try_from(dates.len()).unwrap_or(u32::MAX)
    };
    let mut rows: Vec<Recap> = theirs
        .into_values()
        .map(|lines| Recap {
            person: lines[0].person.clone(),
            days_present: days(&lines, Session::was_present),
            late_days: days(&lines, |session| session.late_minutes > 0),
            late_minutes: lines.iter().map(|line| line.session.late_minutes).sum(),
            early_minutes: lines.iter().map(|line| line.session.early_minutes).sum(),
            exceptions: u32::try_from(lines.iter().filter(|line| line.session.is_exception()).count())
                .unwrap_or(u32::MAX),
        })
        .collect();
    rows.sort_by(|one, other| (&one.person.name, one.person.id).cmp(&(&other.person.name, other.person.id)));

    rows
}

/// The first and last day of `YYYY-MM`, the last no later than today.
pub fn month_bounds(month: &str, today: Date) -> Option<(Date, Date)> {
    let first: Date = format!("{month}-01").parse().ok()?;
    let last = first.last_of_month();

    Some((first, last.min(today)))
}

/// The days whose exceptions are still listed.
pub fn open_since(today: Date) -> laravel::Result<Date> {
    Ok(today.checked_sub(OPEN_DAYS.days())?)
}

/// The month's recap as a workbook, and that it was taken.
pub async fn export_recap(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    viewer: &Viewer,
    filter: &Filter,
    (from, to): (Date, Date),
) -> laravel::Result<Vec<u8>> {
    let book = book(ports, TenantScope::of(tenant), viewer, from, to).await?;
    let heading = [
        "Nomor",
        "Nama",
        "Departemen",
        "Hari hadir",
        "Hari terlambat",
        "Menit terlambat",
        "Menit pulang cepat",
        "Pengecualian",
    ];
    let mut rows = vec![heading.iter().map(|cell| (*cell).to_owned()).collect::<Vec<_>>()];
    for one in recap(book.lines.iter().filter(|line| filter.keeps(line))) {
        rows.push(vec![
            one.person.number,
            one.person.name,
            one.person.department.unwrap_or_default(),
            one.days_present.to_string(),
            one.late_days.to_string(),
            one.late_minutes.to_string(),
            one.early_minutes.to_string(),
            one.exceptions.to_string(),
        ]);
    }
    let bytes = spreadsheet::xlsx_bytes(&rows)?;
    let entry = AuditEntry {
        action: AuditAction::RecapExported,
        subject: "attendance:recap".to_owned(),
        meta: json!({ "from": from.to_string(), "to": to.to_string(), "rows": rows.len() - 1 }),
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;

    Ok(bytes)
}

/// The days of a stretch on which nobody, or someone in particular, was expected.
pub(super) struct Excuses {
    leave: Vec<(u64, Date, Away)>,
    holidays: Vec<Date>,
}

impl Excuses {
    pub(super) async fn read(ports: &impl Ports, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Self> {
        Ok(Self {
            leave: ports.time_off().away(scope, from, to).await?,
            holidays: ports
                .calendar()
                .holidays(scope, from, to)
                .await?
                .into_iter()
                .map(|holiday| holiday.day)
                .collect(),
        })
    }

    /// Nobody was expected at all that day.
    pub(super) fn covers(&self, employee_id: u64, day: Date) -> bool {
        let has = |part| self.leave.contains(&(employee_id, day, part));

        self.holidays.contains(&day) || has(Away::Day) || (has(Away::FirstHalf) && has(Away::SecondHalf))
    }

    /// They are on leave until the middle of their shift.
    pub(super) fn late_start(&self, employee_id: u64, day: Date) -> bool {
        self.leave.contains(&(employee_id, day, Away::FirstHalf))
    }

    fn apply(&self, employee_id: u64, sessions: &mut [Session], zone: Zone) -> laravel::Result<()> {
        let theirs: Vec<(Date, Away)> = self
            .leave
            .iter()
            .filter(|(one, ..)| *one == employee_id)
            .map(|&(_, day, part)| (day, part))
            .collect();

        excuse(sessions, &theirs, &self.holidays, zone)
    }
}

/// The date where this person works, by the clock of their site.
pub async fn today(ports: &impl Ports, scope: TenantScope, employee_id: u64) -> laravel::Result<Date> {
    let now = laravel::now().timestamp();
    let zone = review_requests::zone_of(ports, scope, employee_id, tenancy::today()).await?;

    Ok(zone.date(now))
}

/// What surrounds a day: the shifts due from the day before to the day after, and every stretch
/// at work then. A night that runs over midnight is in it from whichever day it is asked about.
pub struct Around {
    pub zone: Zone,
    /// The day each counts for, and when it starts and ends.
    pub shifts: Vec<(Date, Timestamp, Timestamp)>,
    /// When someone came, and when they left if they clocked out.
    pub stretches: Vec<(Timestamp, Option<Timestamp>)>,
}

pub async fn around(ports: &impl Ports, scope: TenantScope, employee_id: u64, day: Date) -> laravel::Result<Around> {
    let (from, to) = (day.checked_sub(1.day())?, day.checked_add(1.day())?);
    let zone = review_requests::zone_of(ports, scope, employee_id, day).await?;
    let due = ports.rosters().entries_of(scope, employee_id, from, to).await?;
    let done = ports.punches().of(scope, employee_id, from, to).await?;
    let asked = ports.corrections().of(scope, employee_id, from, to).await?;
    let punched = corrected(done.iter().map(Punched::from).collect(), &asked);
    let sessions = evaluate(&due, &punched, laravel::now().timestamp(), zone)?;
    let mut shifts = Vec::new();
    for entry in &due {
        if let Some(hours) = entry.hours {
            let (start, end) = hours.bounds(entry.work_date, zone)?;
            shifts.push((entry.work_date, start, end));
        }
    }

    Ok(Around {
        zone,
        shifts,
        stretches: sessions
            .iter()
            .filter_map(|session| session.clock_in.map(|came| (came, session.clock_out)))
            .collect(),
    })
}
