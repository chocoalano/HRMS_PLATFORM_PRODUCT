//! The rows `leave` offers to those who count the workforce: what each person who works here has
//! left, and the requests of a period without what was said in them, for no more people than the
//! request may see.

use std::collections::HashSet;
use std::sync::Arc;

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::domains::leave::infrastructure::postgres_leave_repository::PostgresLeaveRepository;
use crate::domains::leave::{
    Accrual, Days, EntryKind, LeaveRepository as _, LeaveRequest, LeaveStatus, LedgerEntry, TypeDetails, ports,
    report_leave, share_figures,
};
use crate::shared::tenancy::{Tenant, TenantScope, branch_access};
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

async fn staff(scope: TenantScope, number: &str, status: EmployeeStatus, hired: &str) -> u64 {
    create!(Employee {
        tenant_id: scope.id(),
        employee_number: number.to_owned(),
        full_name: format!("Nama {number}"),
        status: status,
        hire_date: Some(day(hired)),
    })
    .await
    .unwrap()
    .id
}

async fn kind(scope: TenantScope, name: &str) -> u64 {
    PostgresLeaveRepository
        .add_type(
            scope,
            &TypeDetails {
                name: name.to_owned(),
                paid: true,
                has_balance: true,
                half_day: true,
                max_days: None,
                default_days: 12,
                accrual: Accrual::Manual,
                accrues_from: None,
                carry_max: None,
                carry_expiry_month: None,
                carry_since: None,
                min_service_months: 0,
                needs_attachment: false,
                employment_types: Vec::new(),
            },
        )
        .await
        .unwrap()
        .id
}

async fn entry(scope: TenantScope, employee: u64, kind_id: u64, kind: EntryKind, days: Days, on: &str) {
    PostgresLeaveRepository
        .record(
            scope,
            &LedgerEntry {
                employee_id: employee,
                leave_type_id: kind_id,
                kind,
                days,
                effective_on: day(on),
                period: None,
                request_id: None,
                note: Some("Catatan".to_owned()),
                recorded_by_sub: "sub-sari".to_owned(),
            },
        )
        .await
        .unwrap();
}

async fn asked(
    scope: TenantScope,
    employee: u64,
    kind_id: u64,
    (from, to, days): (&str, &str, Days),
    status: LeaveStatus,
) {
    PostgresLeaveRepository
        .add_request(
            scope,
            LeaveRequest {
                id: 0,
                employee_id: employee,
                leave_type_id: kind_id,
                starts_on: day(from),
                ends_on: day(to),
                days,
                portion: None,
                paid: true,
                has_balance: true,
                reason: "Alasan pribadi".to_owned(),
                attachment_name: Some("surat.pdf".to_owned()),
                attachment_path: Some("private/surat.pdf".to_owned()),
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
async fn balances_are_what_the_ledger_leaves_of_those_who_still_work_here(app: Application) {
    now(&app);
    let scope = tenant("maju-jaya").await;
    in_tenant("maju-jaya", async || {
        let annual = kind(scope, "Cuti tahunan").await;
        let andi = staff(scope, "E-1", EmployeeStatus::Active, "2024-01-02").await;
        let bela = staff(scope, "E-2", EmployeeStatus::Active, "2024-01-02").await;
        let gone = staff(scope, "E-3", EmployeeStatus::Resigned, "2024-01-02").await;
        let coming = staff(scope, "E-4", EmployeeStatus::Incoming, "2027-01-04").await;
        for who in [andi, bela, gone, coming] {
            entry(scope, who, annual, EntryKind::Grant, Days::whole(12), "2026-01-01").await;
        }
        entry(
            scope,
            andi,
            annual,
            EntryKind::Used,
            Days::whole(-2) + Days::halves(-1),
            "2026-12-02",
        )
        .await;
        entry(scope, bela, annual, EntryKind::Expiry, Days::whole(-3), "2026-04-01").await;
        // Not given yet on the day asked about.
        entry(scope, andi, annual, EntryKind::Grant, Days::whole(12), "2027-01-01").await;

        let rows = share_figures::balances(&ports(), scope, day("2026-12-14"))
            .await
            .unwrap();

        let by_number = |number: &str| rows.iter().find(|row| row.number == number);
        assert_eq!(
            rows.len(),
            2,
            "the one who left and the one still to start are not here"
        );
        assert_eq!(by_number("E-1").unwrap().balance_halves, 24 - 5);
        assert_eq!(by_number("E-1").unwrap().leave_type, "Cuti tahunan");
        assert_eq!(by_number("E-2").unwrap().balance_halves, 24 - 6);
        assert_eq!(by_number("E-2").unwrap().expired_halves, 6);

        // The report of balances, for the same books, says the same of the same people.
        let report = report_leave::run(&ports(), scope).await.unwrap();
        // It counts everything on the books, so the grant of next year is the one difference.
        for one in &report.balances {
            let row = rows.iter().find(|row| row.name == one.name).unwrap();
            let next_year = if row.number == "E-1" {
                Days::whole(12).in_halves()
            } else {
                0
            };
            assert_eq!(row.balance_halves + next_year, one.balance.in_halves(), "{}", row.name);
            assert_eq!(row.expired_halves, one.expired.in_halves(), "{}", row.name);
        }
        assert_eq!(report.balances.len(), rows.len());
    })
    .await;
}

#[laravel::test(app = create)]
async fn requests_are_those_touching_the_period_without_the_reason_or_the_attachment(app: Application) {
    now(&app);
    let scope = tenant("maju-jaya").await;
    in_tenant("maju-jaya", async || {
        let annual = kind(scope, "Cuti tahunan").await;
        let andi = staff(scope, "E-1", EmployeeStatus::Active, "2024-01-02").await;
        asked(
            scope,
            andi,
            annual,
            ("2026-12-02", "2026-12-03", Days::whole(2)),
            LeaveStatus::Approved,
        )
        .await;
        asked(
            scope,
            andi,
            annual,
            ("2026-12-21", "2026-12-21", Days::halves(1)),
            LeaveStatus::Pending,
        )
        .await;
        asked(
            scope,
            andi,
            annual,
            ("2026-10-05", "2026-10-06", Days::whole(2)),
            LeaveStatus::Approved,
        )
        .await;
        asked(
            scope,
            andi,
            annual,
            ("2026-12-09", "2026-12-09", Days::whole(1)),
            LeaveStatus::Rejected,
        )
        .await;

        let rows = share_figures::requests(&ports(), scope, day("2026-12-01"), day("2026-12-31"))
            .await
            .unwrap();

        assert_eq!(
            rows.iter()
                .map(|row| (row.starts_on, row.status, row.days_halves))
                .collect::<Vec<_>>(),
            [
                (day("2026-12-02"), "approved", 4),
                (day("2026-12-09"), "rejected", 2),
                (day("2026-12-21"), "pending", 1),
            ]
        );
        assert_eq!(rows[0].number, "E-1");
        assert_eq!(rows[0].leave_type, "Cuti tahunan");
        assert_eq!(rows[0].ends_on, day("2026-12-03"));
        // The day the request was kept, on the clock of the tenant.
        assert_eq!(rows[0].requested_on, day("2026-12-14"));
        assert!(rows[0].paid);
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_rows_are_only_of_the_people_the_request_may_see(app: Application) {
    now(&app);
    let scope = tenant("maju-jaya").await;
    in_tenant("maju-jaya", async || {
        let annual = kind(scope, "Cuti tahunan").await;
        let andi = staff(scope, "E-1", EmployeeStatus::Active, "2024-01-02").await;
        let bela = staff(scope, "E-2", EmployeeStatus::Active, "2024-01-02").await;
        for who in [andi, bela] {
            entry(scope, who, annual, EntryKind::Grant, Days::whole(12), "2026-01-01").await;
            asked(
                scope,
                who,
                annual,
                ("2026-12-02", "2026-12-02", Days::whole(1)),
                LeaveStatus::Approved,
            )
            .await;
        }
        let seen: HashSet<u64> = [bela].into();

        let (balances, requests) = branch_access::within(Some(Arc::new(seen)), async {
            (
                share_figures::balances(&ports(), scope, day("2026-12-14"))
                    .await
                    .unwrap(),
                share_figures::requests(&ports(), scope, day("2026-12-01"), day("2026-12-31"))
                    .await
                    .unwrap(),
            )
        })
        .await;

        assert_eq!(
            balances.iter().map(|row| row.number.as_str()).collect::<Vec<_>>(),
            ["E-2"]
        );
        assert_eq!(
            requests.iter().map(|row| row.number.as_str()).collect::<Vec<_>>(),
            ["E-2"]
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn another_tenant_has_no_row_here(app: Application) {
    now(&app);
    let scope = tenant("maju-jaya").await;
    let other = tenant("sentosa").await;
    in_tenant("sentosa", async || {
        let annual = kind(other, "Cuti tahunan").await;
        let who = staff(other, "S-1", EmployeeStatus::Active, "2024-01-02").await;
        entry(other, who, annual, EntryKind::Grant, Days::whole(12), "2026-01-01").await;
        asked(
            other,
            who,
            annual,
            ("2026-12-02", "2026-12-02", Days::whole(1)),
            LeaveStatus::Approved,
        )
        .await;
    })
    .await;
    in_tenant("maju-jaya", async || {
        let annual = kind(scope, "Cuti tahunan").await;
        let who = staff(scope, "M-1", EmployeeStatus::Active, "2024-01-02").await;
        entry(scope, who, annual, EntryKind::Grant, Days::whole(12), "2026-01-01").await;
        asked(
            scope,
            who,
            annual,
            ("2026-12-03", "2026-12-03", Days::whole(1)),
            LeaveStatus::Approved,
        )
        .await;

        let balances = share_figures::balances(&ports(), scope, day("2026-12-14"))
            .await
            .unwrap();
        let requests = share_figures::requests(&ports(), scope, day("2026-12-01"), day("2026-12-31"))
            .await
            .unwrap();

        assert_eq!(
            balances.iter().map(|row| row.number.as_str()).collect::<Vec<_>>(),
            ["M-1"]
        );
        assert_eq!(
            requests.iter().map(|row| row.number.as_str()).collect::<Vec<_>>(),
            ["M-1"]
        );
    })
    .await;
}
