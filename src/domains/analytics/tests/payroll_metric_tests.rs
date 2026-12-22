//! The money metrics: read from the snapshots of locked periods and from nothing else, for the whole
//! company only, and not a figure until the tenant has certified it.

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::civil::Date;

use super::audience_tests::{World, day, user, world};
use super::metric_tests::{certified, figure};
use crate::domains::analytics::infrastructure::postgres_certification_repository::PostgresCertificationRepository;
use crate::domains::analytics::{
    AnalyticsRefusal, Audience, CertificationRepository as _, FeedQuery, Figure, MetricKey, PAYROLL_PEOPLE,
    PAYROLL_PERIODS, Period, Reading, Row, Sensitivity, Value, Variance, compute_metrics, dataset, definition, ports,
    read_dataset,
};
use crate::domains::payroll::{
    Component, CutoffRepository as _, CutoffState, Line, Ports as _, SnapshotState, bridge_export, ports as payroll,
    report_payroll,
};
use crate::shared::tenancy::{Tenant, TenantScope, branch_access};
use crate::testing::fixtures::{in_tenant, platform, tenant_id};

fn line(world: &World, who: u64, component: Component, amount: i64) -> Line {
    let (number, name) = match who {
        id if id == world.dewi => ("E-1", "Dewi Lestari"),
        id if id == world.eko => ("E-2", "Eko Prasetyo"),
        id if id == world.fani => ("E-3", "Fani Rahma"),
        _ => ("E-5", "Hana Putri"),
    };

    Line {
        id: 0,
        employee_id: who,
        employee_number: number.to_owned(),
        employee_name: name.to_owned(),
        component,
        amount,
        source_type: "salary".to_owned(),
        source_id: None,
        taxable: false,
        detail: String::new(),
        memo: 0,
        basis: None,
    }
}

/// A period as a locked one is kept: its draft written, turned into the final snapshot, its row locked.
pub(super) async fn fix(scope: TenantScope, period: &str, from: Date, to: Date, version: u32, lines: &[Line]) {
    let ports = payroll();
    let cutoff = match ports.cutoffs().cutoff(scope, period).await.unwrap() {
        Some(kept) => kept,
        None => ports
            .cutoffs()
            .add_cutoff(scope, period, from, to, "sub-sari")
            .await
            .unwrap(),
    };
    ports
        .cutoffs()
        .replace_draft(scope, cutoff.id, version, "rules-1", lines)
        .await
        .unwrap();
    ports
        .cutoffs()
        .set_snapshot_state(scope, cutoff.id, SnapshotState::Draft, SnapshotState::Final)
        .await
        .unwrap();
    let mut cutoff = cutoff;
    cutoff.state = CutoffState::Locked;
    cutoff.version = version;
    cutoff.locked_by_sub = Some("sub-fina".to_owned());
    ports.cutoffs().save_cutoff(scope, &cutoff).await.unwrap();
}

fn november(world: &World) -> Vec<Line> {
    vec![
        line(world, world.dewi, Component::BasePay, 10_000_000),
        line(world, world.eko, Component::BasePay, 8_000_000),
        line(world, world.fani, Component::BasePay, 6_000_000),
    ]
}

fn december_lines(world: &World) -> Vec<Line> {
    vec![
        line(world, world.dewi, Component::BasePay, 10_000_000),
        line(world, world.dewi, Component::Bpjs, -100_000),
        line(world, world.eko, Component::BasePay, 8_000_000),
        line(world, world.eko, Component::UnpaidLeave, -200_000),
        line(world, world.fani, Component::BasePay, 6_000_000),
        line(world, world.fani, Component::Overtime, 150_000),
        line(world, world.hana, Component::BasePay, 5_000_000),
        line(world, world.hana, Component::Overtime, 300_000),
        line(world, world.hana, Component::CashAdvance, -500_000),
    ]
}

/// November and December locked, and January still being composed, with a figure that would show.
pub(super) async fn seed_payroll(world: &World) {
    let scope = TenantScope::of(&world.tenant);
    in_tenant("maju-jaya", async || {
        fix(
            scope,
            "2026-11",
            day("2026-11-01"),
            day("2026-11-30"),
            1,
            &november(world),
        )
        .await;
        fix(
            scope,
            "2026-12",
            day("2026-12-01"),
            day("2026-12-31"),
            1,
            &december_lines(world),
        )
        .await;
        let ports = payroll();
        let open = ports
            .cutoffs()
            .add_cutoff(scope, "2027-01", day("2027-01-01"), day("2027-01-31"), "sub-sari")
            .await
            .unwrap();
        let huge = vec![line(world, world.dewi, Component::BasePay, 99_000_000)];
        ports
            .cutoffs()
            .replace_draft(scope, open.id, 1, "rules-1", &huge)
            .await
            .unwrap();
    })
    .await;
}

fn december() -> Period {
    super::metric_tests::december()
}

pub(super) fn january() -> Period {
    Period {
        from: day("2027-01-01"),
        to: day("2027-01-31"),
    }
}

async fn certify(world: &World, key: MetricKey) {
    let scope = TenantScope::of(&world.tenant);
    in_tenant("maju-jaya", async || {
        PostgresCertificationRepository
            .save(scope, &certified(key))
            .await
            .unwrap();
    })
    .await;
}

fn money(figure: &Figure) -> i64 {
    match figure.reading {
        Reading::Money(rupiah) => rupiah,
        ref other => panic!("money, not {other:?}"),
    }
}

fn variance(figure: &Figure) -> Option<&Variance> {
    match &figure.reading {
        Reading::Variance(found) => found.as_ref(),
        other => panic!("a variance, not {other:?}"),
    }
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn payroll_metrics_refuse_non_company_viewers(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_payroll(&world).await;
    for key in [
        MetricKey::PayrollGrossTotal,
        MetricKey::PayrollVariance,
        MetricKey::OvertimeCost,
    ] {
        certify(&world, key).await;
    }

    for key in [
        MetricKey::PayrollGrossTotal,
        MetricKey::PayrollVariance,
        MetricKey::OvertimeCost,
    ] {
        for sub in ["sub-cabang", "sub-timur", "sub-dewi", "sub-eko", "sub-tamu"] {
            assert_eq!(
                figure(&world, sub, key, december()).await.map(|one| one.reading),
                Err(AnalyticsRefusal::BeyondScope),
                "{sub} {key:?}"
            );
        }
        assert!(figure(&world, "sub-sari", key, december()).await.is_ok(), "{key:?}");
    }
    // The datasets say it too, so that a report cannot get round the metric.
    for spec in [&PAYROLL_PERIODS, &PAYROLL_PEOPLE] {
        assert_eq!(spec.floor, Audience::Company, "{}", spec.key);
    }
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn money_is_not_a_figure_until_it_is_certified(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_payroll(&world).await;

    for key in [
        MetricKey::PayrollGrossTotal,
        MetricKey::PayrollVariance,
        MetricKey::OvertimeCost,
    ] {
        assert_eq!(
            figure(&world, "sub-sari", key, december()).await.map(|one| one.reading),
            Err(AnalyticsRefusal::NotCertified),
            "{key:?}"
        );
    }
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn the_gross_of_a_month_is_that_of_the_locked_periods_that_end_in_it(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_payroll(&world).await;
    certify(&world, MetricKey::PayrollGrossTotal).await;

    let december_gross = figure(&world, "sub-sari", MetricKey::PayrollGrossTotal, december())
        .await
        .unwrap();
    let november_gross = figure(
        &world,
        "sub-sari",
        MetricKey::PayrollGrossTotal,
        Period {
            from: day("2026-11-01"),
            to: day("2026-11-30"),
        },
    )
    .await
    .unwrap();

    // Base pays less unpaid leave, and overtime; the deductions are not in it.
    assert_eq!(money(&december_gross), 10_000_000 + 7_800_000 + 6_150_000 + 5_300_000);
    assert_eq!(money(&november_gross), 24_000_000);
    assert_eq!(december_gross.lineage.dataset, "payroll.period_figures");
    // The figure says which snapshot it rests on, and which version of the period.
    let snapshot = december_gross.lineage.snapshot.as_deref().unwrap();
    assert!(snapshot.contains("2026-12") && snapshot.contains("v1"), "{snapshot}");
    assert_eq!(december_gross.version, 1);
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn payroll_variance_uses_locked_snapshots_only(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_payroll(&world).await;
    certify(&world, MetricKey::PayrollVariance).await;
    let scope = TenantScope::of(&world.tenant);

    let now = figure(&world, "sub-sari", MetricKey::PayrollVariance, december())
        .await
        .unwrap();
    let change = variance(&now).unwrap();
    assert_eq!(change.period, "2026-12");
    assert_eq!(change.previous_period.as_deref(), Some("2026-11"));
    assert_eq!((change.gross, change.previous_gross), (29_250_000, Some(24_000_000)));
    assert_eq!((change.change, change.percent), (Some(5_250_000), Some(21.9)));

    // January is a simulation, with a figure that would change everything; nothing of it is read.
    assert!(
        variance(
            &figure(&world, "sub-sari", MetricKey::PayrollVariance, january())
                .await
                .unwrap()
        )
        .is_none()
    );

    // Opened again, December is a simulation too: there is no December to compare.
    let finance = user("sub-budi").await;
    in_tenant("maju-jaya", async || {
        bridge_export::reopen(&payroll(), &world.tenant, &finance, "2026-12", "Salah hitung")
            .await
            .unwrap()
            .unwrap();
    })
    .await;
    assert!(
        variance(
            &figure(&world, "sub-sari", MetricKey::PayrollVariance, december())
                .await
                .unwrap()
        )
        .is_none()
    );

    // Locked again as the second version, the figure is the new one and says so.
    let corrected = vec![
        line(&world, world.dewi, Component::BasePay, 10_500_000),
        line(&world, world.eko, Component::BasePay, 8_000_000),
    ];
    in_tenant("maju-jaya", async || {
        fix(scope, "2026-12", day("2026-12-01"), day("2026-12-31"), 2, &corrected).await;
    })
    .await;
    let again = figure(&world, "sub-sari", MetricKey::PayrollVariance, december())
        .await
        .unwrap();
    assert_eq!(variance(&again).unwrap().gross, 18_500_000);
    let snapshot = again.lineage.snapshot.as_deref().unwrap();
    assert!(snapshot.contains("2026-12 v2"), "{snapshot}");
    assert!(snapshot.contains("2026-11 v1"), "{snapshot}");
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn payroll_variance_matches_report_payroll_period_figures(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_payroll(&world).await;
    let scope = TenantScope::of(&world.tenant);
    let user = user("sub-sari").await;

    let (rows, report) = in_tenant("maju-jaya", async || {
        let read = read_dataset::run(
            &ports(),
            &world.tenant,
            &user,
            &PAYROLL_PERIODS,
            &FeedQuery::new(december()),
        )
        .await
        .unwrap()
        .unwrap();
        let report = report_payroll::report(&payroll(), scope, day("2026-12-14"))
            .await
            .unwrap();

        (read.rows, report)
    })
    .await;

    // The report adds what each locked period paid; so does the dataset, and in the same snapshot.
    for one in &rows {
        let period = one.text("period").unwrap();
        let theirs = report
            .periods
            .iter()
            .find(|figures| figures.cutoff.period == period)
            .unwrap();
        assert_eq!(one.money("net"), Some(theirs.total), "{period}");
        assert_eq!(one.money("overtime"), Some(theirs.overtime), "{period}");
        assert_eq!(one.int("employees"), Some(theirs.employees as i64), "{period}");
    }
    assert_eq!(rows.len(), 2, "the two locked periods, not the one being composed");
    // So the change between the periods, which is the report's, is the dataset's.
    let net = |period: &str| {
        rows.iter()
            .find(|one| one.text("period") == Some(period))
            .and_then(|one| one.money("net"))
    };
    let reported = |period: &str| {
        report
            .periods
            .iter()
            .find(|one| one.cutoff.period == period)
            .map(|one| one.total)
    };
    assert_eq!(
        net("2026-12").zip(net("2026-11")).map(|(now, before)| now - before),
        reported("2026-12")
            .zip(reported("2026-11"))
            .map(|(now, before)| now - before)
    );
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn overtime_cost_comes_from_the_locked_payroll_and_is_of_the_second_version(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_payroll(&world).await;
    certify(&world, MetricKey::OvertimeCost).await;

    let one = definition(MetricKey::OvertimeCost);
    assert_eq!(one.version, 2, "its source and its formula changed");
    assert_eq!(one.dataset, "payroll.person_figures");
    assert!(one.freshness.is_locked());
    let cost = figure(&world, "sub-sari", MetricKey::OvertimeCost, december())
        .await
        .unwrap();

    assert_eq!(money(&cost), 450_000);
    assert_eq!(cost.version, 2);
    assert_eq!(cost.lineage.dataset, "payroll.person_figures");
    assert!(cost.lineage.snapshot.as_deref().unwrap().contains("2026-12 v1"));
    // A month with nothing locked in it costs nothing, and January's simulation is not read.
    assert_eq!(
        money(
            &figure(&world, "sub-sari", MetricKey::OvertimeCost, january())
                .await
                .unwrap()
        ),
        0
    );
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn a_request_that_is_limited_is_given_no_money(app: Application) {
    use std::collections::HashSet;
    use std::sync::Arc;

    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_payroll(&world).await;
    let user = user("sub-sari").await;

    // A company total cannot be narrowed to some of the people; a request that reaches some of them is refused.
    for spec in [&PAYROLL_PERIODS, &PAYROLL_PEOPLE] {
        let seen: HashSet<u64> = [world.dewi].into();
        let read = branch_access::within(Some(Arc::new(seen)), async {
            in_tenant("maju-jaya", async || {
                read_dataset::run(&ports(), &world.tenant, &user, spec, &FeedQuery::new(december())).await
            })
            .await
            .unwrap()
        })
        .await;

        assert_eq!(
            read.map(|one| one.rows.len()),
            Err(AnalyticsRefusal::BeyondScope),
            "{}",
            spec.key
        );
    }
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn payroll_datasets_hold_no_base_pay_or_identity_and_say_the_money_is_sensitive(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_payroll(&world).await;

    for spec in [&PAYROLL_PERIODS, &PAYROLL_PEOPLE] {
        for field in spec.fields {
            for banned in ["basic", "salary", "bank", "account", "nik", "npwp", "bpjs_number"] {
                assert!(!field.name.contains(banned), "{} offers {}", spec.key, field.name);
            }
        }
        assert_eq!(spec.class(), Sensitivity::Sensitive, "{}", spec.key);
    }
    assert_eq!(dataset("payroll.period_figures"), Some(&PAYROLL_PERIODS));
    assert_eq!(dataset("payroll.person_figures"), Some(&PAYROLL_PEOPLE));
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn another_tenants_payroll_is_not_read(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_payroll(&world).await;
    let other = create!(Tenant {
        sso_tenant_id: tenant_id("sentosa"),
        name: "sentosa",
    })
    .await
    .unwrap();
    // A period of their own, with the number of this tenant's first and a great deal of money.
    in_tenant("sentosa", async || {
        let huge = vec![line(&world, world.dewi, Component::BasePay, 77_000_000)];
        fix(
            TenantScope::of(&other),
            "2026-12",
            day("2026-12-01"),
            day("2026-12-31"),
            1,
            &huge,
        )
        .await;
    })
    .await;
    let user = user("sub-sari").await;

    let rows = in_tenant("maju-jaya", async || {
        read_dataset::run(
            &ports(),
            &world.tenant,
            &user,
            &PAYROLL_PERIODS,
            &FeedQuery::new(december()),
        )
        .await
        .unwrap()
        .unwrap()
        .rows
    })
    .await;

    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row.money("gross") != Some(77_000_000)));
}

fn period_row(period: &str, to: &str, gross: i64, overtime: i64) -> Row {
    Row::new([
        ("period", Value::Text(period.to_owned())),
        ("starts_on", Value::Date(day(&format!("{period}-01")))),
        ("ends_on", Value::Date(day(to))),
        ("state", Value::Text("locked".to_owned())),
        ("version", Value::Int(1)),
        ("snapshot_id", Value::Int(1)),
        ("rule_version", Value::Text("rules-1".to_owned())),
        ("employees", Value::Int(3)),
        ("gross", Value::Money(gross)),
        ("net", Value::Money(gross)),
        ("overtime", Value::Money(overtime)),
    ])
}

#[test]
fn gross_adds_the_periods_that_end_in_the_period_and_variance_compares_with_the_one_before() {
    let rows = [
        period_row("2026-10", "2026-10-31", 20_000_000, 0),
        period_row("2026-11", "2026-11-30", 24_000_000, 0),
        period_row("2026-12", "2026-12-31", 30_000_000, 0),
    ];
    let compute = |key: MetricKey, period: Period| compute_metrics::compute(definition(key), &rows, period, 5);

    assert_eq!(
        compute(MetricKey::PayrollGrossTotal, december()),
        Ok(Reading::Money(30_000_000))
    );
    // A period that ends in no month there is a nought, not an error.
    assert_eq!(
        compute(
            MetricKey::PayrollGrossTotal,
            Period {
                from: day("2026-09-01"),
                to: day("2026-09-30")
            }
        ),
        Ok(Reading::Money(0))
    );
    let Ok(Reading::Variance(Some(found))) = compute(MetricKey::PayrollVariance, december()) else {
        panic!("a variance");
    };
    assert_eq!(
        (found.change, found.percent, found.previous_period.as_deref()),
        (Some(6_000_000), Some(25.0), Some("2026-11"))
    );
    // The first period there is has no one before it, and a percent of nothing is none.
    let Ok(Reading::Variance(Some(first))) = compute(
        MetricKey::PayrollVariance,
        Period {
            from: day("2026-10-01"),
            to: day("2026-10-31"),
        },
    ) else {
        panic!("a variance");
    };
    assert_eq!((first.previous_gross, first.change, first.percent), (None, None, None));
    assert_eq!(
        compute(
            MetricKey::PayrollVariance,
            Period {
                from: day("2025-01-01"),
                to: day("2025-01-31")
            }
        ),
        Ok(Reading::Variance(None))
    );
}

#[test]
fn overtime_cost_adds_the_overtime_of_the_people_of_the_periods_in_the_period() {
    let person =
        |period: &str, to: &str, overtime: i64| period_row(period, to, 0, overtime).with("employee_id", Value::Int(1));
    let rows = [
        person("2026-12", "2026-12-31", 150_000),
        person("2026-12", "2026-12-31", 300_000),
    ];

    assert_eq!(
        compute_metrics::compute(definition(MetricKey::OvertimeCost), &rows, december(), 5),
        Ok(Reading::Money(450_000))
    );
}
