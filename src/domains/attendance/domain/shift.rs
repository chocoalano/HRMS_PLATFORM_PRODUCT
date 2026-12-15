//! Working hours, and who is due for them on which day.

use laravel::time::civil::{Date, DateTime, Time};
use laravel::time::{Timestamp, ToSpan};

use super::Zone;

const DAY: i64 = 24 * 60;

/// The clock hours of one stretch of work, as minutes from midnight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hours {
    pub start_minute: u16,
    pub end_minute: u16,
    pub break_minutes: u16,
    pub tolerance_minutes: u16,
}

impl Hours {
    /// Whether it ends on the day after the one it starts on.
    pub fn overnight(self) -> bool {
        self.end_minute <= self.start_minute
    }

    /// Minutes from the midnight that opens its day to when it starts and ends.
    fn span(self) -> (i64, i64) {
        let end = i64::from(self.end_minute) + if self.overnight() { DAY } else { 0 };

        (i64::from(self.start_minute), end)
    }

    /// When it starts and ends, for the day it starts on, where the clocks show these hours.
    pub fn bounds(self, day: Date, zone: Zone) -> laravel::Result<(Timestamp, Timestamp)> {
        let last = if self.overnight() {
            day.checked_add(1.day())?
        } else {
            day
        };

        Ok((
            zone.instant(clock(day, self.start_minute)?)?,
            zone.instant(clock(last, self.end_minute)?)?,
        ))
    }

    /// Where a shift divides into its two halves.
    pub fn middle(self, day: Date, zone: Zone) -> laravel::Result<Timestamp> {
        let (start, end) = self.bounds(day, zone)?;

        Ok(start.checked_add(((end.as_second() - start.as_second()) / 2).seconds())?)
    }

    /// Whether someone working these on `day` would also be due for `other` on `other_day`.
    pub fn clashes(self, day: Date, other: Self, other_day: Date) -> bool {
        let Ok(apart) = day.until(other_day) else { return false };
        let apart = i64::from(apart.get_days()) * DAY;
        let (start, end) = self.span();
        let (other_start, other_end) = other.span();

        start < other_end + apart && other_start + apart < end
    }
}

fn clock(day: Date, minute: u16) -> laravel::Result<DateTime> {
    let time = Time::new((minute / 60).try_into()?, (minute % 60).try_into()?, 0, 0)?;

    Ok(day.to_datetime(time))
}

/// `HH:MM` as minutes from midnight.
pub fn minute_of(clock: &str) -> Option<u16> {
    let (hour, minute) = clock.split_once(':')?;
    let (hour, minute): (u16, u16) = (hour.parse().ok()?, minute.parse().ok()?);

    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

pub fn clock_of(minute: u16) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

#[derive(Clone, Debug)]
pub struct ShiftDetails {
    pub code: String,
    pub name: String,
    pub hours: Hours,
}

#[derive(Clone, Debug)]
pub struct Shift {
    pub id: u64,
    pub details: ShiftDetails,
    pub archived: bool,
}

/// One day of someone's roster: a shift, or a day off. It keeps the hours it was made with, so that
/// changing a shift later does not rewrite what was due before.
#[derive(Clone, Debug)]
pub struct RosterEntry {
    pub id: u64,
    pub employee_id: u64,
    pub work_date: Date,
    pub shift_id: Option<u64>,
    pub hours: Option<Hours>,
    /// Whether its absence has been told already.
    pub alerted: bool,
}
