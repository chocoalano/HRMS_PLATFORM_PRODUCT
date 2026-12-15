//! Holidays and the working week in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::{Holiday as HolidayRow, WorkCalendarSetting};
use crate::domains::attendance::{CalendarRepository, Holiday};
use crate::shared::tenancy::TenantScope;

pub struct PostgresCalendarRepository;

impl CalendarRepository for PostgresCalendarRepository {
    async fn week_days(&self, scope: TenantScope) -> laravel::Result<Option<u8>> {
        let rows = WorkCalendarSetting::query()
            .filter(WorkCalendarSetting::tenant_id.eq(scope.id()))
            .get()
            .await?;

        Ok(rows.first().and_then(|row| u8::try_from(row.week_days).ok()))
    }

    async fn save_week_days(&self, scope: TenantScope, days: u8) -> laravel::Result<()> {
        let written = update!(WorkCalendarSetting::query().filter(WorkCalendarSetting::tenant_id.eq(scope.id())) {
            week_days: i32::from(days),
        })
        .await?;
        if written == 0 {
            create!(WorkCalendarSetting {
                tenant_id: scope.id(),
                week_days: i32::from(days),
            })
            .await?;
        }

        Ok(())
    }

    async fn holidays(&self, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<Holiday>> {
        let rows = HolidayRow::query()
            .filter(HolidayRow::tenant_id.eq(scope.id()) & HolidayRow::day.ge(from) & HolidayRow::day.le(to))
            .order_by(HolidayRow::day.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(holiday).collect())
    }

    async fn add_holiday(&self, scope: TenantScope, day: Date, name: &str) -> laravel::Result<Option<Holiday>> {
        let name = name.to_owned();
        let created = create!(HolidayRow {
            tenant_id: scope.id(),
            day: day,
            name: name,
        })
        .await;

        match created {
            Err(error) if db::is_unique_violation(&error) => Ok(None),
            other => other.map(|row| Some(holiday(row))),
        }
    }

    async fn remove_holiday(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Holiday>> {
        let one = HolidayRow::tenant_id.eq(scope.id()) & HolidayRow::id.eq(id);
        let Some(row) = HolidayRow::query().filter(one.clone()).first().await? else {
            return Ok(None);
        };
        HolidayRow::query().filter(one).delete().await?;

        Ok(Some(holiday(row)))
    }
}

fn holiday(row: HolidayRow) -> Holiday {
    Holiday {
        id: row.id,
        day: row.day,
        name: row.name,
    }
}
