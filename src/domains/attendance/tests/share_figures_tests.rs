//! The rows `attendance` offers to those who count the workforce: one per person per month, worked
//! out by the report's own functions, on the clock of each person's site, and no more than the
//! request may see of the people.

use std::collections::HashSet;
use std::sync::Arc;

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::domains::attendance::application::services::manage_roster::Viewer;
use crate::domains::attendance::records::{AttendanceSite, Punch, RosterEntry, SiteAssignment};
use crate::domains::attendance::{Direction, Review, Source, Zone, ports, report_attendance, share_figures};
use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::shared::tenancy::{Tenant, TenantScope, branch_access};
use crate::testing::fixtures::{create, in_tenant, tenant_id};

fn day(text: &str) -> Date {
    text.parse().unwrap()
}

/// The moment the clock of a place at `hours` from Greenwich shows `HH:MM` on the day.
fn at(day: &str, time: &str, hours: u8) -> Timestamp {
    format!("{day}T{time}:00+{hours:02}:00").parse().unwrap()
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

async fn staff(scope: TenantScope, number: &str, department: Option<&str>) -> u64 {
    let row = create!(Employee {
        tenant_id: scope.id(),
        employee_number: number.to_owned(),
        full_name: format!("Nama {number}"),
        status: EmployeeStatus::Active,
        hire_date: Some(day("2024-01-02")),
    })
    .await
    .unwrap();
    if let Some(department) = department {
        laravel::model::update!(Employee::query().filter(Employee::id.eq(row.id)) {
            department: Some(department.to_owned()),
        })
        .await
        .unwrap();
    }

    row.id
}

async fn site(scope: TenantScope, name: &str, zone: Zone) -> u64 {
    create!(AttendanceSite {
        tenant_id: scope.id(),
        name: name.to_owned(),
        latitude: -6.2,
        longitude: 106.8,
        radius_m: 100,
        zone: zone,
    })
    .await
    .unwrap()
    .id
}

async fn assigned(scope: TenantScope, employee: u64, site: u64) {
    create!(SiteAssignment {
        tenant_id: scope.id(),
        employee_id: employee,
        site_id: site,
        flexible: false,
        starts_on: day("2026-01-01"),
    })
    .await
    .unwrap();
}

/// A shift from 08:00 to 17:00 with no tolerance, on the clock of the place.
async fn due(scope: TenantScope, employee: u64, on: &str) {
    create!(RosterEntry {
        tenant_id: scope.id(),
        employee_id: employee,
        work_date: day(on),
        start_minute: Some(480),
        end_minute: Some(1020),
        break_minutes: 0,
        tolerance_minutes: 0,
    })
    .await
    .unwrap();
}

async fn punch(scope: TenantScope, employee: u64, site: u64, on: &str, direction: Direction, when: Timestamp) {
    let entry = RosterEntry::query()
        .filter(RosterEntry::employee_id.eq(employee))
        .filter(RosterEntry::work_date.eq(day(on)))
        .first()
        .await
        .unwrap()
        .map(|entry| entry.id);
    create!(Punch {
        tenant_id: scope.id(),
        employee_id: employee,
        direction: direction,
        source: Source::Web,
        received_at: when,
        work_date: day(on),
        roster_entry_id: entry,
        site_id: site,
        latitude: -6.2,
        longitude: 106.8,
        distance_m: 0,
        outside: false,
        unscheduled: false,
        low_accuracy: false,
        mocked: false,
        review: Review::None,
        client_key: format!("{employee}-{on}-{when}"),
    })
    .await
    .unwrap();
}

/// Came at `came` and left at 17:00, by the clock `hours` ahead of Greenwich.
async fn worked(scope: TenantScope, employee: u64, site: u64, on: &str, came: &str, hours: u8) {
    punch(scope, employee, site, on, Direction::In, at(on, came, hours)).await;
    punch(scope, employee, site, on, Direction::Out, at(on, "17:00", hours)).await;
}

fn now(app: &Application) {
    app.travel_to("2026-12-16T03:00:00Z".parse::<Timestamp>().unwrap());
}

fn everyone() -> Viewer {
    Viewer {
        employee_id: None,
        all: true,
        team: HashSet::new(),
    }
}

#[laravel::test(app = create)]
async fn a_month_is_what_the_attendance_report_adds_up(app: Application) {
    now(&app);
    let scope = tenant("maju-jaya").await;
    in_tenant("maju-jaya", async || {
        let office = site(scope, "Kantor", Zone::Wib).await;
        let (andi, bela, cici) = (
            staff(scope, "E-1", Some("Operasional")).await,
            staff(scope, "E-2", None).await,
            staff(scope, "E-3", None).await,
        );
        for who in [andi, bela, cici] {
            assigned(scope, who, office).await;
            due(scope, who, "2026-12-07").await;
            due(scope, who, "2026-12-08").await;
        }
        // Andi on time, then twenty minutes late; Bela late once and absent once; Cici on time twice.
        worked(scope, andi, office, "2026-12-07", "07:55", 7).await;
        worked(scope, andi, office, "2026-12-08", "08:20", 7).await;
        worked(scope, bela, office, "2026-12-07", "08:10", 7).await;
        worked(scope, cici, office, "2026-12-07", "08:00", 7).await;
        worked(scope, cici, office, "2026-12-08", "07:50", 7).await;

        let rows = share_figures::monthly(&ports(), scope, day("2026-12-01"), day("2026-12-31"))
            .await
            .unwrap();

        let by_number = |number: &str| rows.iter().find(|row| row.number == number).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(by_number("E-1").month, day("2026-12-01"));
        assert_eq!(by_number("E-1").department.as_deref(), Some("Operasional"));
        let counts = |number: &str| {
            let row = by_number(number);
            (
                row.scheduled_days,
                row.present_days,
                row.late_days,
                row.late_minutes,
                row.absent_days,
            )
        };
        assert_eq!(counts("E-1"), (2, 2, 1, 20, 0));
        assert_eq!(counts("E-2"), (2, 1, 1, 10, 1));
        assert_eq!(counts("E-3"), (2, 2, 0, 0, 0));

        // The report's own sums say the same: the dataset is not a second way of counting.
        let book = report_attendance::book(&ports(), scope, &everyone(), day("2026-12-01"), day("2026-12-31"))
            .await
            .unwrap();
        for one in report_attendance::recap(book.lines.iter()) {
            let row = by_number(&one.person.number);
            assert_eq!(row.present_days, one.days_present, "{}", row.number);
            assert_eq!(row.late_days, one.late_days, "{}", row.number);
            assert_eq!(row.late_minutes, one.late_minutes, "{}", row.number);
            assert_eq!(row.exceptions, one.exceptions, "{}", row.number);
        }
        let recap = report_attendance::branches(book.lines.iter());
        let sum = |part: fn(&report_attendance::BranchRecap) -> u32| recap.iter().map(part).sum::<u32>();
        let total = |part: fn(&share_figures::MonthlyRow) -> u32| rows.iter().map(part).sum::<u32>();
        assert_eq!(total(|row| row.scheduled_days), sum(|branch| branch.due));
        assert_eq!(total(|row| row.present_days), sum(|branch| branch.present));
        assert_eq!(total(|row| row.late_days), sum(|branch| branch.late));
        assert_eq!(total(|row| row.late_minutes), sum(|branch| branch.late_minutes));
        assert_eq!(total(|row| row.absent_days), sum(|branch| branch.absent));
    })
    .await;
}

#[laravel::test(app = create)]
async fn each_site_is_read_by_its_own_clock_not_the_tenants(app: Application) {
    now(&app);
    let scope = tenant("maju-jaya").await;
    in_tenant("maju-jaya", async || {
        let jakarta = site(scope, "Jakarta", Zone::Wib).await;
        let makassar = site(scope, "Makassar", Zone::Wita).await;
        let jayapura = site(scope, "Jayapura", Zone::Wit).await;
        let (west, middle, east) = (
            staff(scope, "E-1", None).await,
            staff(scope, "E-2", None).await,
            staff(scope, "E-3", None).await,
        );
        for (who, place) in [(west, jakarta), (middle, makassar), (east, jayapura)] {
            assigned(scope, who, place).await;
            due(scope, who, "2026-12-07").await;
        }
        // Each came twenty-five minutes after their own clock showed eight.
        worked(scope, west, jakarta, "2026-12-07", "08:25", 7).await;
        worked(scope, middle, makassar, "2026-12-07", "08:25", 8).await;
        worked(scope, east, jayapura, "2026-12-07", "08:25", 9).await;

        let rows = share_figures::monthly(&ports(), scope, day("2026-12-01"), day("2026-12-31"))
            .await
            .unwrap();

        for row in &rows {
            assert_eq!(
                (row.present_days, row.late_days, row.late_minutes),
                (1, 1, 25),
                "{}",
                row.number
            );
        }
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_person_has_a_row_for_each_month_they_have_days_in(app: Application) {
    now(&app);
    let scope = tenant("maju-jaya").await;
    in_tenant("maju-jaya", async || {
        let office = site(scope, "Kantor", Zone::Wib).await;
        let andi = staff(scope, "E-1", None).await;
        assigned(scope, andi, office).await;
        for on in ["2026-11-30", "2026-12-01"] {
            due(scope, andi, on).await;
            worked(scope, andi, office, on, "07:58", 7).await;
        }

        let both = share_figures::monthly(&ports(), scope, day("2026-11-01"), day("2026-12-31"))
            .await
            .unwrap();
        let december = share_figures::monthly(&ports(), scope, day("2026-12-01"), day("2026-12-31"))
            .await
            .unwrap();

        assert_eq!(
            both.iter().map(|row| row.month).collect::<Vec<_>>(),
            [day("2026-11-01"), day("2026-12-01")]
        );
        assert_eq!(december.len(), 1);
        assert_eq!(december[0].scheduled_days, 1);
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_rows_are_only_of_the_people_the_request_may_see(app: Application) {
    now(&app);
    let scope = tenant("maju-jaya").await;
    in_tenant("maju-jaya", async || {
        let office = site(scope, "Kantor", Zone::Wib).await;
        let (andi, bela) = (staff(scope, "E-1", None).await, staff(scope, "E-2", None).await);
        for who in [andi, bela] {
            assigned(scope, who, office).await;
            due(scope, who, "2026-12-07").await;
            worked(scope, who, office, "2026-12-07", "08:00", 7).await;
        }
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
    in_tenant("sentosa", async || {
        let office = site(other, "Kantor Sentosa", Zone::Wib).await;
        let who = staff(other, "S-1", None).await;
        assigned(other, who, office).await;
        due(other, who, "2026-12-07").await;
        worked(other, who, office, "2026-12-07", "08:00", 7).await;
    })
    .await;
    in_tenant("maju-jaya", async || {
        let office = site(scope, "Kantor", Zone::Wib).await;
        let who = staff(scope, "M-1", None).await;
        assigned(scope, who, office).await;
        due(scope, who, "2026-12-07").await;
        worked(scope, who, office, "2026-12-07", "08:00", 7).await;

        let rows = share_figures::monthly(&ports(), scope, day("2026-12-01"), day("2026-12-31"))
            .await
            .unwrap();

        assert_eq!(rows.iter().map(|row| row.number.as_str()).collect::<Vec<_>>(), ["M-1"]);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_period_counts_only_its_own_days(app: Application) {
    now(&app);
    let scope = tenant("maju-jaya").await;
    in_tenant("maju-jaya", async || {
        let office = site(scope, "Kantor", Zone::Wib).await;
        let andi = staff(scope, "E-1", None).await;
        assigned(scope, andi, office).await;
        for on in ["2026-12-07", "2026-12-08"] {
            due(scope, andi, on).await;
            worked(scope, andi, office, on, "08:00", 7).await;
        }

        let rows = share_figures::monthly(&ports(), scope, day("2026-12-08"), day("2026-12-31"))
            .await
            .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].scheduled_days, rows[0].present_days), (1, 1));
    })
    .await;
}
