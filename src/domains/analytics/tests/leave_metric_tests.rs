//! The leave metrics: balances of those who still work here, days taken by the day leave starts, and
//! that no reason or attachment is among what is offered.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;

use super::audience_tests::{World, day, user, world};
use super::metric_tests::{december, figure};
use crate::domains::analytics::{
    FeedQuery, LEAVE_BALANCES, LEAVE_REQUESTS, MetricKey, Period, Reading, Row, Value, compute_metrics, definition,
    ports, read_dataset,
};
use crate::domains::leave::{
    Accrual, Days, EntryKind, LeaveRepository as _, LeaveRequest, LeaveStatus, LedgerEntry, Ports as _, TypeDetails,
    ports as leave, report_leave,
};
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::{in_tenant, platform};

/// Twelve days of annual leave for the eight of the company. Dewi took the 2nd and 3rd of December
/// and Fani the 10th, both approved; Eko asked for the 21st to the 23rd and is waiting; Gita was
/// refused the 4th.
pub(super) async fn seed_leave(world: &World) {
    let scope = TenantScope::of(&world.tenant);
    in_tenant("maju-jaya", async || {
        let ports = leave();
        let kind = ports
            .leave()
            .add_type(
                scope,
                &TypeDetails {
                    name: "Cuti tahunan".to_owned(),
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
            .id;
        let ledger = |employee_id: u64, kind_of: EntryKind, days: Days, on: &str| LedgerEntry {
            employee_id,
            leave_type_id: kind,
            kind: kind_of,
            days,
            effective_on: day(on),
            period: None,
            request_id: None,
            note: Some("Catatan".to_owned()),
            recorded_by_sub: "sub-sari".to_owned(),
        };
        for who in [
            world.dewi, world.eko, world.fani, world.gita, world.hana, world.iwan, world.joko, world.kiki,
        ] {
            let grant = ledger(who, EntryKind::Grant, Days::whole(12), "2026-01-01");
            ports.leave().record(scope, &grant).await.unwrap();
        }
        let used = ledger(world.dewi, EntryKind::Used, Days::whole(-2), "2026-12-02");
        ports.leave().record(scope, &used).await.unwrap();
        let used = ledger(world.fani, EntryKind::Used, Days::whole(-1), "2026-12-10");
        ports.leave().record(scope, &used).await.unwrap();

        let asked = |employee_id: u64, (from, to): (&str, &str), days: Days, status: LeaveStatus| LeaveRequest {
            id: 0,
            employee_id,
            leave_type_id: kind,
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
        };
        let all = [
            asked(
                world.dewi,
                ("2026-12-02", "2026-12-03"),
                Days::whole(2),
                LeaveStatus::Approved,
            ),
            asked(
                world.fani,
                ("2026-12-10", "2026-12-10"),
                Days::whole(1),
                LeaveStatus::Approved,
            ),
            asked(
                world.eko,
                ("2026-12-21", "2026-12-23"),
                Days::whole(3),
                LeaveStatus::Pending,
            ),
            asked(
                world.gita,
                ("2026-12-04", "2026-12-04"),
                Days::whole(1),
                LeaveStatus::Rejected,
            ),
        ];
        for request in all {
            ports.leave().add_request(scope, request).await.unwrap();
        }
    })
    .await;
}

fn days(figure: &crate::domains::analytics::Figure) -> f64 {
    match figure.reading {
        Reading::Days(days) => days,
        ref other => panic!("days, not {other:?}"),
    }
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn leave_balances_exclude_leavers(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_leave(&world).await;
    let scope = TenantScope::of(&world.tenant);
    let user = user("sub-sari").await;

    let balance = figure(&world, "sub-sari", MetricKey::LeaveBalanceDays, december())
        .await
        .unwrap();
    let rows = in_tenant("maju-jaya", async || {
        read_dataset::run(
            &ports(),
            &world.tenant,
            &user,
            &LEAVE_BALANCES,
            &FeedQuery::new(december()),
        )
        .await
    })
    .await
    .unwrap()
    .unwrap()
    .rows;

    // Iwan, Joko, and Kiki left; Lina has not started. Twelve each of five, less the three taken.
    let mut who: Vec<i64> = rows.iter().filter_map(|row| row.int("employee_id")).collect();
    who.sort_unstable();
    let mut staying: Vec<i64> = [world.dewi, world.eko, world.fani, world.gita, world.hana]
        .map(|id| id as i64)
        .into();
    staying.sort_unstable();
    assert_eq!(who, staying);
    assert_eq!(days(&balance), 57.0);
    assert_eq!(balance.lineage.dataset, "leave.balances");
    // The leave report's balances are the same people with the same sum.
    let report = in_tenant("maju-jaya", async || report_leave::run(&leave(), scope).await.unwrap()).await;
    let reported: i64 = report.balances.iter().map(|one| one.balance.in_halves()).sum();
    assert_eq!(f64::from(i32::try_from(reported).unwrap()) / 2.0, days(&balance));
    assert_eq!(report.balances.len(), rows.len());
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn days_taken_are_the_approved_leave_that_starts_in_the_period(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_leave(&world).await;
    let at = |from: &str, to: &str| Period {
        from: day(from),
        to: day(to),
    };

    let taken = |period: Period| figure(&world, "sub-sari", MetricKey::LeaveDaysTaken, period);

    // Dewi's two and Fani's one; not Eko's, who is waiting, and not Gita's, who was refused.
    assert_eq!(days(&taken(december()).await.unwrap()), 3.0);
    assert_eq!(days(&taken(at("2026-12-05", "2026-12-31")).await.unwrap()), 1.0);
    assert_eq!(days(&taken(at("2026-11-01", "2026-11-30")).await.unwrap()), 0.0);
}

#[test]
fn leave_requests_dataset_has_no_reason_or_attachment_field() {
    let names: Vec<&str> = LEAVE_REQUESTS.fields.iter().map(|field| field.name).collect();

    assert_eq!(
        names,
        [
            "employee_id",
            "number",
            "name",
            "department",
            "branch_id",
            "branch",
            "leave_type",
            "status",
            "starts_on",
            "ends_on",
            "days_halves",
            "paid",
            "requested_on",
        ]
    );
    for field in LEAVE_BALANCES.fields.iter().chain(LEAVE_REQUESTS.fields) {
        assert!(
            !["reason", "attachment", "note", "evidence"]
                .iter()
                .any(|word| field.name.contains(word)),
            "{} is not for counting",
            field.name
        );
    }
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn a_reason_or_an_attachment_in_a_row_breaks_the_contract(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_leave(&world).await;
    let user = user("sub-sari").await;

    let rows = in_tenant("maju-jaya", async || {
        read_dataset::run(
            &ports(),
            &world.tenant,
            &user,
            &LEAVE_REQUESTS,
            &FeedQuery::new(december()),
        )
        .await
    })
    .await
    .unwrap()
    .unwrap()
    .rows;

    assert_eq!(rows.len(), 4);
    for row in &rows {
        assert_eq!(LEAVE_REQUESTS.mismatch(row), None);
        assert!(
            row.names()
                .all(|name| !name.contains("reason") && !name.contains("attachment"))
        );
        // Were an adapter to hand one over, the reading would fail instead of passing it on.
        assert!(
            LEAVE_REQUESTS
                .mismatch(&row.clone().with("reason", Value::Text("Alasan".into())))
                .is_some()
        );
    }
}

fn request(id: i64, status: &str, starts: &str, halves: i64) -> Row {
    Row::new([
        ("employee_id", Value::Int(id)),
        ("number", Value::Text(format!("E-{id}"))),
        ("name", Value::Text(format!("Nama {id}"))),
        ("department", Value::Null),
        ("branch_id", Value::Null),
        ("branch", Value::Null),
        ("leave_type", Value::Text("Cuti tahunan".to_owned())),
        ("status", Value::Text(status.to_owned())),
        ("starts_on", Value::Date(day(starts))),
        ("ends_on", Value::Date(day(starts))),
        ("days_halves", Value::Int(halves)),
        ("paid", Value::Bool(true)),
        ("requested_on", Value::Date(day("2026-12-01"))),
    ])
}

#[test]
fn half_days_are_counted_as_halves_and_nothing_else_is() {
    let rows = [
        request(1, "approved", "2026-12-03", 3),
        request(2, "approved", "2026-12-31", 1),
        request(3, "approved", "2026-11-30", 2),
        request(4, "pending", "2026-12-10", 2),
        request(5, "cancelled", "2026-12-10", 2),
    ];

    let reading = compute_metrics::compute(definition(MetricKey::LeaveDaysTaken), &rows, december(), 5);

    assert_eq!(reading, Ok(Reading::Days(2.0)));
    assert_eq!(
        compute_metrics::compute(definition(MetricKey::LeaveDaysTaken), &[], december(), 5),
        Ok(Reading::Days(0.0))
    );
    assert_eq!(
        compute_metrics::compute(definition(MetricKey::LeaveDaysTaken), &rows[..1], december(), 5),
        Ok(Reading::Days(1.5))
    );
}
