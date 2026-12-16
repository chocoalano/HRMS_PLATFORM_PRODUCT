//! Wages drawn early are taken back by the period they were drawn in, as a negative line of the
//! snapshot, in the same room as kasbon; and what the pay cannot carry waits for finance.

use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::common::{Bridge, PERIOD, amounts, bridge, user};
use crate::domains::earned_wage::{
    EarnedWageRepository as _, Ports as _, Repayment, Withdrawal, WithdrawalStatus, ports as earned_ports,
    repay_by_payroll,
};
use crate::domains::payroll::{
    CutoffRepository as _, CutoffState, ExceptionKind, ExceptionStatus, Ports as _, RULE_VERSION, RULE_VERSION_EWA,
    Resolution, SnapshotState, bridge_export, ports, run_cutoff,
};
use crate::shared::auth::access::permission;
use crate::testing::fixtures::workforce::{Person, joins};
use crate::testing::fixtures::{create, platform};

/// Someone who may manage earned wage access, and nothing else.
async fn switched_on(app: &Application, platform: &FakePlatform, office: &Bridge, sandbox: &str) -> Person {
    joins(platform, "sub-dewi", "Dewi Anggraini");
    let dewi = Person::with(
        app,
        platform,
        "sub-dewi",
        &[permission::EARNED_WAGE_MANAGE, permission::SELF_VIEW],
    )
    .await;
    dewi.put(
        app,
        "/earned-wage/settings",
        json!({
            "enabled": true, "provider": "sandbox", "sandbox": sandbox, "percent_cap": 50, "min_amount": 100_000,
            "max_amount": 5_000_000, "max_per_period": 5, "min_service_months": 1, "fee_kind": "none",
            "fee_value": 0, "fee_bearer": "employee", "terms_text": "", "declared": true,
        }),
    )
    .await
    .assert_redirect_back_without_errors();
    office
        .budi
        .post(app, "/earned-wage/consents", json!({ "terms_version": 1 }))
        .await
        .assert_redirect_back_without_errors();

    dewi
}

async fn draws(app: &Application, office: &Bridge, amount: i64, key: &str) -> u64 {
    office
        .budi
        .post(
            app,
            "/earned-wage/withdrawals",
            json!({ "amount": amount, "client_key": key }),
        )
        .await
        .assert_redirect_back_without_errors();

    let position = office
        .budi
        .get(app, "/earned-wage")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("position")
        .cloned()
        .unwrap();

    position["history"][0]["id"].as_u64().unwrap()
}

async fn withdrawal(office: &Bridge, id: u64) -> Withdrawal {
    office
        .within(async || {
            earned_ports()
                .earned_wage()
                .find(office.scope(), id)
                .await
                .unwrap()
                .unwrap()
        })
        .await
}

async fn prepared(office: &Bridge) {
    office
        .within(async || {
            let sari = user("sub-sari").await;
            run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();
        })
        .await;
}

async fn locked(office: &Bridge) {
    prepared(office).await;
    office
        .within(async || {
            let fina = user("sub-fina").await;
            run_cutoff::lock(&ports(), &office.tenant, &fina, PERIOD)
                .await
                .unwrap()
                .unwrap();
        })
        .await;
}

async fn overview(office: &Bridge) -> run_cutoff::Overview {
    office
        .within(async || {
            run_cutoff::overview(&ports(), office.scope(), PERIOD)
                .await
                .unwrap()
                .unwrap()
        })
        .await
}

/// Lowers the share of pay that installments and withdrawals together may take.
async fn caps_deductions_at(app: &Application, office: &Bridge, percent: u8) {
    office
        .hr
        .put(
            app,
            "/cash-advances/policy",
            json!({
                "ceiling_months": 3, "max_tenor": 12, "max_open": 1, "min_service_months": 3,
                "deduction_percent": percent, "interest_bps_per_year": 0, "max_interest_bps": 2400,
            }),
        )
        .await
        .assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn a_withdrawal_is_taken_back_by_the_period_it_was_drawn_in_and_the_export_carries_it_in_its_own_contract(
    app: Application,
) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    switched_on(&app, &platform, &office, "paid").await;
    let id = draws(&app, &office, 500_000, "k-1").await;
    assert_eq!(withdrawal(&office, id).await.repayment, Repayment::Open);

    prepared(&office).await;
    let seen = overview(&office).await;
    let budi: Vec<_> = amounts(&seen.lines)
        .into_iter()
        .filter(|line| line.0 == "Budi Santoso")
        .collect();
    assert_eq!(
        budi,
        vec![
            ("Budi Santoso".to_owned(), "base_pay", 10_000_000),
            ("Budi Santoso".to_owned(), "cash_advance", -1_000_000),
            ("Budi Santoso".to_owned(), "ewa", -500_000),
            ("Budi Santoso".to_owned(), "reimbursement", 250_000),
        ]
    );
    let snapshot = seen.snapshot.as_ref().unwrap();
    assert_eq!(
        (snapshot.total, snapshot.rule_version.as_str()),
        (15_750_000, RULE_VERSION_EWA)
    );
    let line = seen.lines.iter().find(|line| line.component.as_str() == "ewa").unwrap();
    assert_eq!(
        (line.source_type.as_str(), line.source_id, line.taxable),
        ("earned_wage_withdrawal", Some(id), false)
    );
    // A preview takes nothing.
    assert_eq!(withdrawal(&office, id).await.repayment, Repayment::Open);

    // Locking ties it to the period; a later withdrawal is not in what was locked.
    locked(&office).await;
    let held = withdrawal(&office, id).await;
    assert_eq!(held.repayment, Repayment::Carried);
    let cutoff_id = held.cutoff_id.expect("tied to the period");
    let later = draws(&app, &office, 100_000, "k-2").await;
    assert_eq!(withdrawal(&office, later).await.repayment, Repayment::Open);
    assert!(
        overview(&office)
            .await
            .lines
            .iter()
            .filter(|line| line.component.as_str() == "ewa")
            .count()
            == 1
    );

    // Exported in the contract that knows the component, with where it came from.
    let (export, again) = office
        .within(async || {
            let fina = user("sub-fina").await;
            let first = bridge_export::export(&ports(), &office.tenant, &fina, PERIOD)
                .await
                .unwrap()
                .unwrap();
            let second = bridge_export::export(&ports(), &office.tenant, &fina, PERIOD)
                .await
                .unwrap()
                .unwrap();
            (first, second)
        })
        .await;
    assert_eq!(export.contract, "hrms.payroll.cutoff.v3");
    assert_eq!(export.payload["contract"], "hrms.payroll.cutoff.v3");
    assert_eq!(export.checksum, again.checksum);
    let lines: Vec<&Value> = export.payload["employees"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|employee| employee["lines"].as_array().unwrap())
        .filter(|line| line["component"] == "ewa")
        .collect();
    assert_eq!(lines.len(), 1);
    assert_eq!(
        (lines[0]["amount"].as_i64(), lines[0]["source_id"].as_u64()),
        (Some(-500_000), Some(id))
    );
    assert_eq!(lines[0]["basis"]["amount"], 500_000);
    assert!(lines[0].get("memo").is_some());
    assert_eq!(export.payload["total"], 15_750_000);

    // Acknowledged at the right total, it is taken, and what is owed falls by that.
    office
        .within(async || {
            let fina = user("sub-fina").await;
            let owed = repay_by_payroll::outstanding(&earned_ports(), office.scope())
                .await
                .unwrap();
            assert_eq!(owed, 600_000);
            bridge_export::acknowledge(&ports(), &office.tenant, &fina, PERIOD, "BANK-1", 15_750_000)
                .await
                .unwrap()
                .unwrap();
            let owed = repay_by_payroll::outstanding(&earned_ports(), office.scope())
                .await
                .unwrap();
            assert_eq!(owed, 100_000);
        })
        .await;
    assert_eq!(withdrawal(&office, id).await.repayment, Repayment::Deducted);

    // Opened again, it is put back and let go, and the superseded snapshot stays as it was.
    office
        .within(async || {
            let fina = user("sub-fina").await;
            bridge_export::reopen(&ports(), &office.tenant, &fina, PERIOD, "Salah hitung")
                .await
                .unwrap()
                .unwrap();
            let kept = ports().cutoffs().snapshots(office.scope(), cutoff_id).await.unwrap();
            assert_eq!((kept[0].state, kept[0].total), (SnapshotState::Superseded, 15_750_000));
            let lines = ports().cutoffs().lines(office.scope(), kept[0].id).await.unwrap();
            assert_eq!(lines.iter().filter(|line| line.component.as_str() == "ewa").count(), 1);
        })
        .await;
    let released = withdrawal(&office, id).await;
    assert_eq!((released.repayment, released.cutoff_id), (Repayment::Open, None));
    // A new preview carries both of Budi's withdrawals.
    prepared(&office).await;
    let both: i64 = overview(&office)
        .await
        .lines
        .iter()
        .filter(|line| line.component.as_str() == "ewa")
        .map(|line| line.amount)
        .sum();
    assert_eq!(both, -600_000);
}

#[laravel::test(app = create)]
async fn a_period_with_no_withdrawal_keeps_the_contract_it_always_had(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    switched_on(&app, &platform, &office, "paid").await;

    locked(&office).await;
    let export = office
        .within(async || {
            let fina = user("sub-fina").await;
            bridge_export::export(&ports(), &office.tenant, &fina, PERIOD)
                .await
                .unwrap()
                .unwrap()
        })
        .await;

    assert_eq!(export.contract, "hrms.payroll.cutoff.v1");
    assert_eq!(overview(&office).await.snapshot.unwrap().rule_version, RULE_VERSION);
}

#[laravel::test(app = create)]
async fn withdrawals_and_installments_share_one_room_and_what_does_not_fit_is_left_for_finance(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    switched_on(&app, &platform, &office, "paid").await;
    let id = draws(&app, &office, 500_000, "k-1").await;

    // 15% of 10 million is 1.5 million: the million of kasbon and the 500,000 fit exactly.
    caps_deductions_at(&app, &office, 15).await;
    prepared(&office).await;
    let seen = overview(&office).await;
    assert!(seen.lines.iter().any(|line| line.component.as_str() == "ewa"));
    assert!(seen.exceptions.is_empty());

    // At 14% the kasbon still goes first, and the withdrawal does not fit.
    caps_deductions_at(&app, &office, 14).await;
    prepared(&office).await;
    let seen = overview(&office).await;
    assert!(seen.lines.iter().any(|line| line.component.as_str() == "cash_advance"));
    assert!(seen.lines.iter().all(|line| line.component.as_str() != "ewa"));
    assert_eq!(seen.exceptions.len(), 1);
    let one = &seen.exceptions[0];
    assert_eq!(
        (one.kind, one.status, one.amount, one.subject_id),
        (
            ExceptionKind::EwaDeductionFailed,
            ExceptionStatus::Open,
            500_000,
            Some(id)
        )
    );
    assert_eq!(seen.snapshot.as_ref().unwrap().rule_version, RULE_VERSION);

    // Composing again does not pile them up.
    prepared(&office).await;
    assert_eq!(overview(&office).await.exceptions.len(), 1);

    // Locked, the repayment is marked failed; finance moves it to the next period.
    locked(&office).await;
    assert_eq!(withdrawal(&office, id).await.repayment, Repayment::Failed);
    let exception = overview(&office).await.exceptions[0].id;
    office
        .within(async || {
            let fina = user("sub-fina").await;
            bridge_export::resolve_exception(&ports(), &office.tenant, &fina, exception, Resolution::Postpone, "")
                .await
                .unwrap()
                .unwrap();
        })
        .await;
    let moved = withdrawal(&office, id).await;
    assert_eq!(
        (moved.repayment, moved.period.as_str(), moved.cutoff_id),
        (Repayment::Open, "2027-01", None)
    );
    // Decided once.
    office
        .within(async || {
            let fina = user("sub-fina").await;
            let again =
                bridge_export::resolve_exception(&ports(), &office.tenant, &fina, exception, Resolution::Postpone, "")
                    .await
                    .unwrap();
            assert!(again.is_err());
        })
        .await;
}

#[laravel::test(app = create)]
async fn a_repayment_that_cannot_be_carried_may_be_forgiven_only_with_a_reason(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    switched_on(&app, &platform, &office, "paid").await;
    let id = draws(&app, &office, 500_000, "k-1").await;
    caps_deductions_at(&app, &office, 14).await;
    locked(&office).await;
    let exception = overview(&office).await.exceptions[0].id;

    office
        .within(async || {
            let fina = user("sub-fina").await;
            let refused =
                bridge_export::resolve_exception(&ports(), &office.tenant, &fina, exception, Resolution::Waive, " ")
                    .await
                    .unwrap();
            assert!(refused.is_err());
            bridge_export::resolve_exception(
                &ports(),
                &office.tenant,
                &fina,
                exception,
                Resolution::Waive,
                "Karyawan berhenti, diputihkan",
            )
            .await
            .unwrap()
            .unwrap();
        })
        .await;

    assert_eq!(withdrawal(&office, id).await.repayment, Repayment::Waived);
    // What is forgiven is owed no more, and no later period asks for it.
    let owed = office
        .within(async || {
            repay_by_payroll::outstanding(&earned_ports(), office.scope())
                .await
                .unwrap()
        })
        .await;
    assert_eq!(owed, 0);
}

#[laravel::test(app = create)]
async fn what_is_not_known_is_not_taken_and_the_period_is_warned_of_it(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    switched_on(&app, &platform, &office, "unknown").await;
    let id = draws(&app, &office, 500_000, "k-1").await;
    assert_eq!(withdrawal(&office, id).await.status, WithdrawalStatus::Unknown);

    prepared(&office).await;
    let seen = overview(&office).await;

    assert!(
        seen.lines.iter().all(|line| line.component.as_str() != "ewa"),
        "nothing was paid, so nothing is taken"
    );
    assert!(seen.readiness.blockers.is_empty());
    assert!(
        seen.readiness
            .warnings
            .iter()
            .any(|warning| warning.contains("belum diketahui hasilnya")),
        "{:?}",
        seen.readiness.warnings
    );
    assert_eq!(seen.cutoff.unwrap().state, CutoffState::Preview);
}

#[laravel::test(app = create)]
async fn the_period_report_and_its_file_carry_what_was_taken_back_for_wages_drawn_early(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    switched_on(&app, &platform, &office, "paid").await;
    office
        .budi
        .get(&app, "/payroll/reports/export")
        .await
        .assert_status(403);
    // Before any period is made there is a report, and nothing taken back.
    let report = office.hr.get(&app, "/payroll/reports").await;
    let report = report.assert_ok().assert_inertia();
    assert!(report.prop("periods").unwrap().as_array().unwrap().is_empty());

    draws(&app, &office, 500_000, "k-1").await;
    draws(&app, &office, 200_000, "k-2").await;
    prepared(&office).await;

    // What the page says is what the snapshot holds: the sum of its negative earned wage lines.
    let seen = overview(&office).await;
    let in_snapshot: i64 = seen
        .lines
        .iter()
        .filter(|line| line.component.as_str() == "ewa")
        .map(|line| line.amount)
        .sum();
    assert_eq!(in_snapshot, -700_000);
    let periods = office
        .hr
        .get(&app, "/payroll/reports")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("periods")
        .cloned()
        .unwrap();
    assert_eq!(periods[0]["ewa"], in_snapshot);

    // The file has a line for each person, with what each had taken back, and the period's total.
    let file = office.hr.get(&app, "/payroll/reports/export").await;
    file.assert_ok().assert_download("laporan-payroll-per-periode.csv");
    let csv = file.text();
    let rows: Vec<Vec<&str>> = csv.lines().map(|line| line.split(',').collect()).collect();
    let head = &rows[0];
    let ewa = head
        .iter()
        .position(|cell| cell.contains("Penarikan upah"))
        .expect("a column for it");
    let budi = rows
        .iter()
        .find(|row| row.iter().any(|cell| cell.contains("Budi Santoso")))
        .unwrap();
    assert_eq!(budi[ewa], "-700000", "{csv}");
    let total = rows
        .iter()
        .find(|row| row.iter().any(|cell| cell.contains("Total periode")))
        .unwrap();
    assert_eq!(total[ewa], "-700000", "{csv}");
    let others: i64 = rows
        .iter()
        .skip(1)
        .filter(|row| !row.iter().any(|cell| cell.contains("Total periode")))
        .map(|row| row[ewa].parse::<i64>().unwrap())
        .sum();
    assert_eq!(others, in_snapshot, "the lines add up to the total");

    // Locked and handed over, the report still agrees with the snapshot that was fixed.
    locked(&office).await;
    let periods = office
        .hr
        .get(&app, "/payroll/reports")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("periods")
        .cloned()
        .unwrap();
    assert_eq!(periods[0]["ewa"], -700_000);
}

#[laravel::test(app = create)]
async fn a_period_without_wages_drawn_early_shows_nothing_taken_back(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    prepared(&office).await;

    let periods = office
        .hr
        .get(&app, "/payroll/reports")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("periods")
        .cloned()
        .unwrap();
    assert_eq!(periods[0]["ewa"], 0);
    let csv = office.hr.get(&app, "/payroll/reports/export").await.text();
    assert!(
        csv.lines()
            .any(|line| line.contains("Budi Santoso") && line.contains(",0,")),
        "{csv}"
    );
}
