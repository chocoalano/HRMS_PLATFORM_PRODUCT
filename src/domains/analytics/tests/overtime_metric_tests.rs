//! The overtime metrics: hours as the overtime report adds them, and the cost, which overtime does
//! not know and which is read from the figures of a locked payroll.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;

use super::audience_tests::{World, day, world};
use super::metric_tests::{certified, december, figure};
use crate::domains::analytics::infrastructure::postgres_certification_repository::PostgresCertificationRepository;
use crate::domains::analytics::{
    AnalyticsRefusal, CertificationRepository as _, FieldKind, MetricClass, MetricKey, OVERTIME_MONTHLY, Reading, Row,
    Sensitivity, Value, compute_metrics, definition,
};
use crate::domains::overtime::{
    OvertimeRepository as _, OvertimeRequest, OvertimeStatus, Ports as _, ports as overtime, report_overtime,
};
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::workforce::{punched, rostered};
use crate::testing::fixtures::{in_tenant, platform};

/// Overtime from five o'clock, approved, for Dewi on the 9th until seven (two hours), Fani on the 10th
/// until six (one), and Hana on the 10th until eight (three); Gita asked and is waiting.
pub(super) async fn seed_overtime(world: &World) {
    let scope = TenantScope::of(&world.tenant);
    let stays = [
        (world.dewi, "2026-12-09", 19, "12:00", OvertimeStatus::Approved),
        (world.fani, "2026-12-10", 18, "11:00", OvertimeStatus::Approved),
        (world.hana, "2026-12-10", 20, "13:00", OvertimeStatus::Approved),
        (world.gita, "2026-12-10", 19, "12:00", OvertimeStatus::Pending),
    ];
    for (who, on, until, left, status) in stays {
        rostered(who, on, 480, 1020).await;
        punched(who, on, &format!("{on}T01:00:00Z"), &format!("{on}T{left}:00Z")).await;
        in_tenant("maju-jaya", async || {
            overtime()
                .overtime()
                .add(
                    scope,
                    OvertimeRequest {
                        id: 0,
                        employee_id: who,
                        work_date: day(on),
                        start_minute: 17 * 60,
                        end_minute: until * 60,
                        reason: "Tutup buku".to_owned(),
                        status,
                        requested_by_sub: "sub-budi".to_owned(),
                        created_at: "2026-12-01T02:00:00Z".parse::<Timestamp>().unwrap(),
                    },
                )
                .await
                .unwrap();
        })
        .await;
    }
}

fn hours(figure: &crate::domains::analytics::Figure) -> f64 {
    match figure.reading {
        Reading::Hours(hours) => hours,
        ref other => panic!("hours, not {other:?}"),
    }
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn overtime_hours_match_report_overtime(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_overtime(&world).await;
    let scope = TenantScope::of(&world.tenant);

    let all = figure(&world, "sub-sari", MetricKey::OvertimeHours, december())
        .await
        .unwrap();
    let west = figure(&world, "sub-cabang", MetricKey::OvertimeHours, december())
        .await
        .unwrap();
    let east = figure(&world, "sub-timur", MetricKey::OvertimeHours, december())
        .await
        .unwrap();

    assert_eq!((hours(&all), hours(&west), hours(&east)), (6.0, 2.0, 4.0));
    assert_eq!(all.lineage.dataset, "overtime.monthly");
    // What the report adds up, in minutes, is the figure.
    let summary = in_tenant("maju-jaya", async || {
        report_overtime::run(&overtime(), scope, day("2026-12-01"), day("2026-12-31"))
            .await
            .unwrap()
    })
    .await;
    let minutes: u32 = summary.people.iter().map(|one| one.minutes).sum();
    assert_eq!(f64::from(minutes) / 60.0, hours(&all));
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn a_manager_is_given_the_overtime_of_the_team_only(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_overtime(&world).await;

    // Hana reports to Eko, and no one else here does.
    let team = figure(&world, "sub-eko", MetricKey::OvertimeHours, december())
        .await
        .unwrap();

    assert_eq!(hours(&team), 3.0);
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn overtime_cost_is_sensitive_and_company_scoped_for_non_managers(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_overtime(&world).await;
    let scope = TenantScope::of(&world.tenant);
    let one = definition(MetricKey::OvertimeCost);
    assert_eq!(
        (one.class, one.sensitivity),
        (MetricClass::Payroll, Sensitivity::Sensitive)
    );

    // Not for a branch, a department, a team: whatever their view of the hours.
    for sub in ["sub-cabang", "sub-dewi", "sub-eko"] {
        assert_eq!(
            figure(&world, sub, MetricKey::OvertimeCost, december())
                .await
                .map(|figure| figure.reading),
            Err(AnalyticsRefusal::BeyondScope),
            "{sub}"
        );
    }
    // For the company: not a figure until it is certified.
    assert_eq!(
        figure(&world, "sub-sari", MetricKey::OvertimeCost, december())
            .await
            .map(|figure| figure.reading),
        Err(AnalyticsRefusal::NotCertified)
    );
    in_tenant("maju-jaya", async || {
        PostgresCertificationRepository
            .save(scope, &certified(MetricKey::OvertimeCost))
            .await
            .unwrap();
    })
    .await;
    // And then it is the payroll's: what overtime is paid is worked out there, from the salary, and read
    // from the locked periods. Nothing is locked in this month, so the cost is none, and it is of the
    // second version, whose source is not the one that was certified before.
    let cost = figure(&world, "sub-sari", MetricKey::OvertimeCost, december())
        .await
        .unwrap();
    assert_eq!(cost.reading, Reading::Money(0));
    assert_eq!((cost.version, cost.lineage.dataset), (2, "payroll.person_figures"));
    // `overtime` itself offers hours and no money.
    assert!(
        OVERTIME_MONTHLY
            .fields
            .iter()
            .all(|field| field.kind != FieldKind::Money)
    );
    assert!(OVERTIME_MONTHLY.class() < Sensitivity::Sensitive);
    assert!(
        OVERTIME_MONTHLY
            .fields
            .iter()
            .all(|field| field.class < Sensitivity::Sensitive)
    );
}

fn month(id: i64, minutes: i64) -> Row {
    Row::new([
        ("employee_id", Value::Int(id)),
        ("number", Value::Text(format!("E-{id}"))),
        ("name", Value::Text(format!("Nama {id}"))),
        ("department", Value::Null),
        ("branch_id", Value::Null),
        ("branch", Value::Null),
        ("month", Value::Date(day("2026-12-01"))),
        ("requests", Value::Int(1)),
        ("minutes", Value::Int(minutes)),
        ("weighted_units", Value::Int(minutes * 2)),
    ])
}

#[test]
fn hours_are_minutes_over_sixty_to_two_decimals() {
    let compute = |rows: &[Row]| compute_metrics::compute(definition(MetricKey::OvertimeHours), rows, december(), 5);

    assert_eq!(compute(&[month(1, 100), month(2, 20)]), Ok(Reading::Hours(2.0)));
    assert_eq!(compute(&[month(1, 100)]), Ok(Reading::Hours(1.67)));
    assert_eq!(compute(&[]), Ok(Reading::Hours(0.0)));
    // Hours are not money: rows of `overtime` cost nothing, whatever they hold.
    assert_eq!(
        compute_metrics::compute(definition(MetricKey::OvertimeCost), &[month(1, 100)], december(), 5),
        Ok(Reading::Money(0))
    );
}
