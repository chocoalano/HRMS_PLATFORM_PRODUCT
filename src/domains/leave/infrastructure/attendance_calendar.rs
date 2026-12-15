//! The working days, as attendance knows them.

use laravel::time::civil::Date;

use crate::domains::attendance::{self, DayKind, manage_calendar, report_attendance};
use crate::domains::leave::application::ports::Calendar;
use crate::shared::tenancy::TenantScope;

pub struct AttendanceCalendar;

impl Calendar for AttendanceCalendar {
    async fn day_kinds(
        &self,
        scope: TenantScope,
        employee_id: u64,
        from: Date,
        to: Date,
    ) -> laravel::Result<Vec<(Date, DayKind)>> {
        manage_calendar::day_kinds(&attendance::ports(), scope, employee_id, from, to).await
    }

    async fn week(&self, scope: TenantScope, from: Date, to: Date) -> laravel::Result<(u8, Vec<(Date, String)>)> {
        let calendar = manage_calendar::calendar(&attendance::ports(), scope, from, to).await?;
        let holidays = calendar.holidays.into_iter().map(|one| (one.day, one.name)).collect();

        Ok((calendar.week_days, holidays))
    }

    async fn today(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Date> {
        report_attendance::today(&attendance::ports(), scope, employee_id).await
    }
}
