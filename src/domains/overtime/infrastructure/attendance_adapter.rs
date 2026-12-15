//! Working days and presence, as attendance knows them.

use laravel::time::ToSpan;
use laravel::time::civil::{Date, Time};

use crate::domains::attendance::{self, DayKind, manage_calendar, report_attendance};
use crate::domains::overtime::application::ports::{Attendance, Seen};
use crate::shared::tenancy::TenantScope;

const DAY_SECONDS: i64 = 24 * 60 * 60;

pub struct AttendanceAdapter;

impl Attendance for AttendanceAdapter {
    async fn week_days(&self, scope: TenantScope) -> laravel::Result<u8> {
        manage_calendar::week_days(&attendance::ports(), scope).await
    }

    async fn day_kinds(
        &self,
        scope: TenantScope,
        employee_id: u64,
        from: Date,
        to: Date,
    ) -> laravel::Result<Vec<(Date, DayKind)>> {
        manage_calendar::day_kinds(&attendance::ports(), scope, employee_id, from, to).await
    }

    async fn today(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Date> {
        report_attendance::today(&attendance::ports(), scope, employee_id).await
    }

    async fn beyond_shift(&self, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<(u64, Date, u32)>> {
        report_attendance::beyond_shift(&attendance::ports(), scope, from, to).await
    }

    async fn seen(
        &self,
        scope: TenantScope,
        employee_id: u64,
        day: Date,
        start_minute: u16,
        minutes: u32,
    ) -> laravel::Result<Seen> {
        let around = report_attendance::around(&attendance::ports(), scope, employee_id, day).await?;
        let time = Time::new(i8::try_from(start_minute / 60)?, i8::try_from(start_minute % 60)?, 0, 0)?;
        let start = around.zone.instant(day.to_datetime(time))?;
        let end = start.checked_add(i64::from(minutes).minutes())?;
        // A stretch nobody closed stops counting a day after it began.
        let during: Vec<_> = around
            .stretches
            .iter()
            .filter(|(came, left)| {
                *came < end && left.map_or(start.as_second() - came.as_second() < DAY_SECONDS, |left| left > start)
            })
            .collect();

        Ok(Seen {
            window: (start, end),
            came: during.iter().map(|(came, _)| *came).min(),
            left: during.iter().filter_map(|(_, left)| *left).max(),
            shifts: around.shifts,
        })
    }
}
