//! Which days are worked: the tenant's week, its official holidays, and what a roster says instead.

use laravel::time::civil::{Date, Weekday};
use serde::Serialize;

use super::RosterEntry;

/// The working weeks the law knows.
pub const WEEK_DAYS: [u8; 2] = [5, 6];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DayKind {
    Workday,
    RestDay,
    Holiday,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holiday {
    pub id: u64,
    pub day: Date,
    pub name: String,
}

/// What the calendar says about a stretch of days.
#[derive(Clone, Debug)]
pub struct WorkCalendar {
    /// Five or six.
    pub week_days: u8,
    /// By day.
    pub holidays: Vec<Holiday>,
}

/// An official holiday wins; else the person's roster for that day; else the tenant's week.
pub fn day_kind(day: Date, rostered: &[RosterEntry], holiday: bool, week_days: u8) -> DayKind {
    if holiday {
        return DayKind::Holiday;
    }
    let mut entries = rostered.iter().filter(|entry| entry.work_date == day).peekable();
    let works = if entries.peek().is_some() {
        entries.any(|entry| entry.hours.is_some())
    } else {
        match day.weekday() {
            Weekday::Sunday => false,
            Weekday::Saturday => week_days == 6,
            _ => true,
        }
    };

    if works { DayKind::Workday } else { DayKind::RestDay }
}
