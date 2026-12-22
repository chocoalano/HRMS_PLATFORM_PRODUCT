//! The rows `overtime` offers to those who count the workforce: the approved overtime of each person
//! by month, as the overtime report adds it, in minutes and not in money, for no more people than the
//! request may see.

use std::collections::HashSet;
use std::sync::Arc;

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::domains::overtime::infrastructure::postgres_overtime_repository::PostgresOvertimeRepository;
use crate::domains::overtime::{
    OvertimeRepository as _, OvertimeRequest, OvertimeStatus, ports, report_overtime, share_figures,
};
use crate::shared::tenancy::{Tenant, TenantScope, branch_access};
use crate::testing::fixtures::workforce::{employee, punched, rostered};
use crate::testing::fixtures::{create, in_tenant, tenant_id};

fn day(text: &str) -> Date {
    text.parse().unwrap()
}

async fn tenant(slug: &str) -> TenantScope {
    let tenant = create!(Tenant {
        sso_tenant_id: tenant_id(slug),
        name: slug,
    })
    .await
    .unwrap();

    TenantScope::of(&tenant)
}

/// Rostered from eight to five, at work from `came` to `left` (UTC), and asked to stay on
/// from 17:00 to `until`, which was decided as `status`.
async fn stayed(
    scope: TenantScope,
    employee_id: u64,
    on: &str,
    (came, left): (&str, &str),
    (until, status): (u16, OvertimeStatus),
) {
    rostered(employee_id, on, 480, 1020).await;
    punched(
        employee_id,
        on,
        &format!("{on}T{came}:00Z"),
        &format!("{on}T{left}:00Z"),
    )
    .await;
    PostgresOvertimeRepository
        .add(
            scope,
            OvertimeRequest {
                id: 0,
                employee_id,
                work_date: day(on),
                start_minute: 17 * 60,
                end_minute: until,
                reason: "Tutup buku".to_owned(),
                status,
                requested_by_sub: "sub-budi".to_owned(),
                created_at: "2026-12-01T02:00:00Z".parse::<Timestamp>().unwrap(),
            },
        )
        .await
        .unwrap();
}

fn now(app: &Application) {
    app.travel_to("2026-12-14T03:00:00Z".parse::<Timestamp>().unwrap());
}

#[laravel::test(app = create)]
async fn a_month_is_what_the_overtime_report_adds_up(app: Application) {
    now(&app);
    let scope = tenant("maju-jaya").await;
    let andi = employee("E-1", "Andi Pratama", "2024-03-01", None).await;
    let bela = employee("E-2", "Bela Sari", "2024-03-01", None).await;
    let cici = employee("E-3", "Cici Putri", "2024-03-01", None).await;
    in_tenant("maju-jaya", async || {
        let approved = OvertimeStatus::Approved;
        // Three hours until 20:00, and an hour on the last day of November; Bela an hour.
        stayed(scope, andi, "2026-12-09", ("01:00", "13:00"), (20 * 60, approved)).await;
        stayed(scope, andi, "2026-11-30", ("01:00", "11:00"), (18 * 60, approved)).await;
        stayed(scope, bela, "2026-12-10", ("01:00", "11:00"), (18 * 60, approved)).await;
        // Asked for and not decided, and refused: nothing to count.
        stayed(
            scope,
            cici,
            "2026-12-08",
            ("01:00", "12:00"),
            (19 * 60, OvertimeStatus::Pending),
        )
        .await;
        stayed(
            scope,
            cici,
            "2026-12-07",
            ("01:00", "12:00"),
            (19 * 60, OvertimeStatus::Rejected),
        )
        .await;

        let rows = share_figures::monthly(&ports(), scope, day("2026-11-01"), day("2026-12-31"))
            .await
            .unwrap();

        let key = |row: &share_figures::MonthlyRow| (row.number.clone(), row.month);
        assert_eq!(
            rows.iter()
                .map(|row| (key(row), row.requests, row.minutes, row.weighted_units))
                .collect::<Vec<_>>(),
            [
                (("E-1".to_owned(), day("2026-11-01")), 1, 60, 180),
                (("E-1".to_owned(), day("2026-12-01")), 1, 180, 660),
                (("E-2".to_owned(), day("2026-12-01")), 1, 60, 180),
            ]
        );
        assert_eq!(rows[1].name, "Andi Pratama");

        // The report says the same of December, in hours.
        let summary = report_overtime::run(&ports(), scope, day("2026-12-01"), day("2026-12-31"))
            .await
            .unwrap();
        for person in &summary.people {
            let theirs: Vec<_> = rows
                .iter()
                .filter(|row| row.name == person.name && row.month == day("2026-12-01"))
                .collect();
            assert_eq!(
                theirs.iter().map(|row| row.minutes).sum::<u32>(),
                person.minutes,
                "{}",
                person.name
            );
            let weighted: u32 = theirs.iter().map(|row| row.weighted_units).sum();
            assert!(
                (f64::from(weighted) / 120.0 - person.multiplied_hours).abs() < 1e-9,
                "{}",
                person.name
            );
        }
        assert_eq!(summary.people.len(), 2);
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_rows_are_only_of_the_people_the_request_may_see(app: Application) {
    now(&app);
    let scope = tenant("maju-jaya").await;
    let andi = employee("E-1", "Andi Pratama", "2024-03-01", None).await;
    let bela = employee("E-2", "Bela Sari", "2024-03-01", None).await;
    in_tenant("maju-jaya", async || {
        let approved = OvertimeStatus::Approved;
        stayed(scope, andi, "2026-12-09", ("01:00", "11:00"), (18 * 60, approved)).await;
        stayed(scope, bela, "2026-12-09", ("01:00", "11:00"), (18 * 60, approved)).await;
        let seen: HashSet<u64> = [bela].into();

        let rows = branch_access::within(Some(Arc::new(seen)), async {
            share_figures::monthly(&ports(), scope, day("2026-12-01"), day("2026-12-31"))
                .await
                .unwrap()
        })
        .await;

        assert_eq!(rows.iter().map(|row| row.number.as_str()).collect::<Vec<_>>(), ["E-2"]);
    })
    .await;
}

#[laravel::test(app = create)]
async fn another_tenant_has_no_row_here(app: Application) {
    now(&app);
    let scope = tenant("maju-jaya").await;
    let other = tenant("sentosa").await;
    let andi = employee("E-1", "Andi Pratama", "2024-03-01", None).await;
    in_tenant("maju-jaya", async || {
        stayed(
            scope,
            andi,
            "2026-12-09",
            ("01:00", "11:00"),
            (18 * 60, OvertimeStatus::Approved),
        )
        .await;

        let rows = share_figures::monthly(&ports(), scope, day("2026-12-01"), day("2026-12-31"))
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
    })
    .await;
    in_tenant("sentosa", async || {
        let rows = share_figures::monthly(&ports(), other, day("2026-12-01"), day("2026-12-31"))
            .await
            .unwrap();
        assert!(rows.is_empty());
    })
    .await;
}
