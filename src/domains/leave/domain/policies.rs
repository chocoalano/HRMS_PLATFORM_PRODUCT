//! Who may take which leave, and how many days a request is.

use laravel::time::civil::{Date, date};

use super::{Accrual, Days, EntryKind, LeaveType, LedgerEntry, Portion, TypeDetails};
use crate::domains::attendance::DayKind;

/// How long after its first day leave may still be asked for.
pub const BACKDATE_DAYS: i64 = 30;

/// Why someone may not take a kind of leave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ineligible {
    NoJoinDate,
    TooNew,
    Employment,
}

pub fn working_days(days: &[(Date, DayKind)]) -> u16 {
    days.iter()
        .filter(|(_, kind)| *kind == DayKind::Workday)
        .count()
        .try_into()
        .unwrap_or(u16::MAX)
}

/// Whole months from the day someone joined.
pub fn months_of_service(joined: Date, on: Date) -> u32 {
    let months = (i32::from(on.year()) - i32::from(joined.year())) * 12 + i32::from(on.month())
        - i32::from(joined.month())
        - i32::from(on.day() < joined.day());

    u32::try_from(months).unwrap_or(0)
}

pub fn ineligibility(kind: &LeaveType, joined: Option<Date>, employment: Option<&str>, on: Date) -> Option<Ineligible> {
    let details = &kind.details;
    if !details.employment_types.is_empty()
        && !employment.is_some_and(|held| details.employment_types.iter().any(|one| one == held))
    {
        return Some(Ineligible::Employment);
    }
    if details.min_service_months == 0 {
        return None;
    }
    match joined {
        None => Some(Ineligible::NoJoinDate),
        Some(joined) if months_of_service(joined, on) < u32::from(details.min_service_months) => {
            Some(Ineligible::TooNew)
        }
        Some(_) => None,
    }
}

/// What can still be asked: what was granted and not used, less what is waiting.
pub fn available(balance: Days, pending: Days) -> Days {
    balance - pending
}

/// Two requests may share a date only when each is for a different half of it.
pub fn clashes(one: (Date, Date, Option<Portion>), other: (Date, Date, Option<Portion>)) -> bool {
    overlaps((one.0, one.1), (other.0, other.1)) && !matches!((one.2, other.2), (Some(a), Some(b)) if a != b)
}

pub fn overlaps(one: (Date, Date), other: (Date, Date)) -> bool {
    one.0 <= other.1 && other.0 <= one.1
}

/// What one month of a yearly quota gives, in halves, so that twelve months make the year exactly.
pub fn monthly_share(quota: u16, month: i8) -> Days {
    let halves = i64::from(quota) * 2;
    let by_end_of = |month: i64| (halves * month + 6) / 12;

    Days::halves(by_end_of(i64::from(month)) - by_end_of(i64::from(month) - 1))
}

/// A movement the calendar owes.
#[derive(Debug)]
pub struct Due {
    pub kind: EntryKind,
    pub days: Days,
    pub effective_on: Date,
    pub period: String,
}

/// What was brought into `year`: what was left of the years before, less what the cap took.
struct Carried {
    days: Days,
    over_cap: Days,
}

fn carried(kind: &LeaveType, book: &[LedgerEntry], year: i16) -> Option<Carried> {
    let details = &kind.details;
    let new_year = date(year, 1, 1);
    let held = details.carry_max.is_some() || details.carry_expiry_month.is_some();
    if !held || details.carry_since.is_none_or(|since| since >= new_year) {
        return None;
    }
    let left: Days = book
        .iter()
        .filter(|entry| entry.effective_on < new_year)
        .map(|entry| entry.days)
        .sum();
    let left = left.max(Days::default());
    let days = details
        .carry_max
        .map_or(left, |max| left.min(Days::whole(i64::from(max))));

    // Days already booked for the new year are spoken for: the cap takes only what is still free.
    let booked: Days = book
        .iter()
        .filter(|entry| entry.effective_on >= new_year && matches!(entry.kind, EntryKind::Used | EntryKind::Reversal))
        .map(|entry| entry.days)
        .sum();

    Some(Carried {
        days,
        over_cap: (left - days).min((left + booked).max(Days::default())),
    })
}

/// Carried days still unused, and the last day they can be used. Carried days are used first.
fn at_stake(kind: &LeaveType, book: &[LedgerEntry], year: i16) -> Option<(Days, Date)> {
    let month = kind.details.carry_expiry_month?;
    let brought = carried(kind, book, year)?.days;
    let deadline = date(year, i8::try_from(month).ok()?, 1).last_of_month();
    let taken: Days = book
        .iter()
        .filter(|entry| entry.effective_on >= date(year, 1, 1) && entry.effective_on <= deadline)
        .filter(|entry| match entry.kind {
            EntryKind::Used | EntryKind::Reversal => true,
            EntryKind::Adjustment => entry.days < Days::default(),
            EntryKind::Grant | EntryKind::Expiry => false,
        })
        .map(|entry| entry.days)
        .sum();
    let unused = brought - (-taken).max(Days::default());

    (unused > Days::default()).then_some((unused, deadline))
}

fn written(book: &[LedgerEntry], period: &str) -> bool {
    book.iter().any(|entry| entry.period.as_deref() == Some(period))
}

/// Carried days that will be lost if not used by the date given.
pub fn expiring(kind: &LeaveType, book: &[LedgerEntry], on: Date) -> Option<(Days, Date)> {
    let year = on.year();

    at_stake(kind, book, year).filter(|(_, deadline)| on <= *deadline && !written(book, &expiry_period(year)))
}

fn expiry_period(year: i16) -> String {
    format!("carry-expiry:{year}")
}

/// Carried days, not yet written off, that are gone before leave starting on `starts_on` begins, and
/// the last day they could be used.
pub fn lapsing_before(kind: &LeaveType, book: &[LedgerEntry], on: Date, starts_on: Date) -> Option<(Days, Date)> {
    [on.year(), starts_on.year()]
        .into_iter()
        .filter_map(|year| {
            at_stake(kind, book, year)
                .filter(|(_, deadline)| starts_on > *deadline && !written(book, &expiry_period(year)))
        })
        .max_by_key(|(days, _)| *days)
}

/// What one person's book of one type is owed on `on`. `waiting` holds the first days of what they
/// asked for and nobody has answered: carried days such a request may still use do not lapse yet.
pub fn due(kind: &LeaveType, book: &[LedgerEntry], on: Date, eligible: bool, waiting: &[Date]) -> Vec<Due> {
    let mut owed = Vec::new();
    let (year, month) = (on.year(), on.month());
    let expiry = |days: Days, effective_on: Date, period: String| Due {
        kind: EntryKind::Expiry,
        days: -days,
        effective_on,
        period,
    };
    let cap = format!("carry-cap:{year}");
    if let Some(brought) = carried(kind, book, year)
        && brought.over_cap > Days::default()
        && !written(book, &cap)
    {
        owed.push(expiry(brought.over_cap, date(year, 1, 1), cap));
    }
    if let Some((unused, deadline)) = at_stake(kind, book, year)
        && on > deadline
        && !written(book, &expiry_period(year))
        && !waiting.iter().any(|&day| day.year() == year && day <= deadline)
    {
        let effective_on = deadline.tomorrow().unwrap_or(deadline);
        owed.push(expiry(unused, effective_on, expiry_period(year)));
    }
    let details = &kind.details;
    // A year changed from one way to the other is given once: what came by the month counts
    // against the whole quota, and after the whole quota no month brings more.
    let by_month = format!("accrual:{year}-");
    let came_by_month: Days = book
        .iter()
        .filter(|one| one.kind == EntryKind::Grant)
        .filter(|one| {
            one.period
                .as_deref()
                .is_some_and(|period| period.starts_with(&by_month))
        })
        .map(|one| one.days)
        .sum();
    let quota = match details.accrual {
        Accrual::Manual => None,
        Accrual::Yearly => Some((
            Days::whole(i64::from(details.default_days)) - came_by_month,
            format!("accrual:{year}"),
            date(year, 12, 31),
        )),
        Accrual::Monthly if written(book, &format!("accrual:{year}")) => None,
        Accrual::Monthly => Some((
            monthly_share(details.default_days, month),
            format!("accrual:{year}-{month:02}"),
            on.last_of_month(),
        )),
    };
    if let Some((days, period, ends)) = quota
        && eligible
        && days > Days::default()
        && details.accrues_from.is_some_and(|from| ends >= from)
        && !written(book, &period)
    {
        owed.push(Due {
            kind: EntryKind::Grant,
            days,
            effective_on: on,
            period,
        });
    }

    owed
}

/// The starting set, after UU 13/2003 articles 79, 82 and 93. HR is to check it before use.
pub fn default_types() -> Vec<TypeDetails> {
    let paid = |name: &str, max_days: Option<u16>| TypeDetails {
        name: name.to_owned(),
        paid: true,
        has_balance: false,
        half_day: false,
        accrual: Accrual::Manual,
        accrues_from: None,
        carry_max: None,
        carry_expiry_month: None,
        carry_since: None,
        max_days,
        default_days: 0,
        min_service_months: 0,
        needs_attachment: false,
        employment_types: Vec::new(),
    };

    vec![
        TypeDetails {
            has_balance: true,
            half_day: true,
            default_days: 12,
            min_service_months: 12,
            ..paid("Cuti tahunan", None)
        },
        TypeDetails {
            needs_attachment: true,
            ..paid("Sakit", None)
        },
        // Three months in a six-day week (UU 4/2024); HR gives an extension as its own type.
        TypeDetails {
            needs_attachment: true,
            ..paid("Melahirkan", Some(78))
        },
        paid("Menikah", Some(3)),
        paid("Menikahkan anak", Some(2)),
        paid("Khitan atau baptis anak", Some(2)),
        paid("Istri melahirkan atau keguguran", Some(2)),
        paid("Suami/istri, anak, menantu, orang tua, atau mertua meninggal", Some(2)),
        paid("Anggota keluarga serumah meninggal", Some(1)),
        TypeDetails {
            paid: false,
            half_day: true,
            ..paid("Cuti tanpa upah", None)
        },
    ]
}
