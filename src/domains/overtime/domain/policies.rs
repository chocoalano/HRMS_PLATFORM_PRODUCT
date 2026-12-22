//! PP 35/2021: the limits of article 26 and the multipliers of article 31.

use laravel::time::Timestamp;
use laravel::time::civil::{Date, Weekday};
use serde::Serialize;

use super::OvertimeRefusal;
use crate::domains::attendance::DayKind;

pub const DAY_MINUTES: u32 = 4 * 60;
pub const WEEK_MINUTES: u32 = 18 * 60;
/// How far back overtime may still be asked for, and how far ahead.
pub const BACKDATE_DAYS: i64 = 7;
pub const AHEAD_DAYS: i64 = 60;

/// Which multiplier table a day follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DayType {
    Workday,
    /// A weekly rest day or holiday where the week has five days.
    RestFive,
    RestSix,
    /// An official holiday on the shortest day of a six-day week.
    ShortHoliday,
}

pub fn day_type(kind: DayKind, day: Date, week_days: u8) -> DayType {
    match kind {
        DayKind::Workday => DayType::Workday,
        _ if week_days != 6 => DayType::RestFive,
        DayKind::Holiday if day.weekday() == Weekday::Saturday => DayType::ShortHoliday,
        _ => DayType::RestSix,
    }
}

pub const fn minutes_between(start: u16, end: u16) -> u32 {
    if start == end {
        0
    } else if end > start {
        (end - start) as u32
    } else {
        24 * 60 - (start - end) as u32
    }
}

/// The minutes times twice their multiplier: an hour's wage is 120 of these.
pub fn weighted_half_minutes(day: DayType, minutes: u32) -> u32 {
    // Up to which minute each doubled multiplier holds.
    let tiers: &[(u32, u32)] = match day {
        DayType::Workday => &[(60, 3), (u32::MAX, 4)],
        DayType::RestFive => &[(8 * 60, 4), (9 * 60, 6), (u32::MAX, 8)],
        DayType::RestSix => &[(7 * 60, 4), (8 * 60, 6), (u32::MAX, 8)],
        DayType::ShortHoliday => &[(5 * 60, 4), (6 * 60, 6), (u32::MAX, 8)],
    };
    let mut from = 0;
    let mut weighted = 0;
    for &(until, twice) in tiers {
        let upto = minutes.min(until);
        weighted += upto.saturating_sub(from) * twice;
        from = until;
    }

    weighted
}

/// The limits hold on working days only. `same_day` and `same_week` are the working-day minutes
/// already waiting or approved.
pub const fn limit_refusal(day: DayType, minutes: u32, same_day: u32, same_week: u32) -> Option<OvertimeRefusal> {
    if !matches!(day, DayType::Workday) {
        return None;
    }
    if same_day + minutes > DAY_MINUTES {
        Some(OvertimeRefusal::DayLimit)
    } else if same_week + minutes > WEEK_MINUTES {
        Some(OvertimeRefusal::WeekLimit)
    } else {
        None
    }
}

/// What attendance could not confirm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Flag {
    NoClockOut,
    NoAttendance,
}

/// The minutes to pay: the part of the approved window someone was seen at work, stretch by stretch,
/// so that the time between two is not paid, and nothing when nobody was. A stretch without a
/// clock-out has nothing to compare: the approved minutes stand from where it began, and all of them
/// when no stretch was closed. Either is flagged.
pub fn counted(window: (Timestamp, Timestamp), stretches: &[(Timestamp, Option<Timestamp>)]) -> (u32, Option<Flag>) {
    let minutes = |seconds: i64| u32::try_from(seconds / 60).unwrap_or(0);
    if stretches.is_empty() {
        return (0, Some(Flag::NoAttendance));
    }
    if stretches.iter().all(|(_, left)| left.is_none()) {
        return (
            minutes(window.1.as_second() - window.0.as_second()),
            Some(Flag::NoClockOut),
        );
    }
    let mut seen: Vec<_> = stretches
        .iter()
        .map(|&(came, left)| (came.max(window.0), left.unwrap_or(window.1).min(window.1)))
        .collect();
    seen.sort_unstable();
    // Two stretches may cover the same time, which counts once.
    let mut reached = window.0;
    let mut seconds = 0;
    for (from, to) in seen {
        let from = from.max(reached);
        if to > from {
            seconds += to.as_second() - from.as_second();
            reached = to;
        }
    }
    let open = stretches.iter().any(|(_, left)| left.is_none());

    (minutes(seconds), open.then_some(Flag::NoClockOut))
}
