//! The bridge through the pages: who may do what, a period from preview to acknowledgement, and what
//! an employee sees of it.

use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::common::{PERIOD, bridge};
use crate::domains::payroll::infrastructure::records::PayrollSlipView;
use crate::shared::audit::AuditEvent;
use crate::shared::events::OutboxEvent;
use crate::testing::fixtures::workforce::Person;
use crate::testing::fixtures::{break_outbox, create, in_tenant, platform};

const PAGE: &str = "/payroll/cutoffs/2026-12";

async fn prop(app: &Application, who: &Person, path: &str, name: &str) -> Value {
    who.get(app, path)
        .await
        .assert_ok()
        .assert_inertia()
        .prop(name)
        .cloned()
        .unwrap_or(Value::Null)
}

async fn audited(action: &str) -> usize {
    in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq(action))
            .get()
            .await
            .unwrap()
            .len()
    })
    .await
}

async fn published(name: &str) -> Vec<Value> {
    in_tenant("maju-jaya", async || {
        OutboxEvent::query()
            .filter(OutboxEvent::name.eq(name))
            .order_by(OutboxEvent::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|one| one.payload.0)
            .collect()
    })
    .await
}

#[laravel::test(app = create)]
async fn every_step_asks_for_its_own_permission(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;

    // Someone who only sees their own pay can neither look at a period nor compose one.
    office.budi.get(&app, PAGE).await.assert_status(403);
    office
        .budi
        .post(&app, "/payroll/cutoffs", json!({ "month": PERIOD }))
        .await
        .assert_status(403);
    office
        .hr
        .post(&app, "/payroll/cutoffs", json!({ "month": PERIOD }))
        .await
        .assert_redirect_to(PAGE);

    // HR composes but does not hold the lock, nor the key that opens a period again.
    office
        .hr
        .post(&app, &format!("{PAGE}/lock"), json!({}))
        .await
        .assert_status(403);
    office
        .hr
        .post(&app, &format!("{PAGE}/reopening"), json!({ "reason": "x" }))
        .await
        .assert_status(403);
    office
        .finance
        .post(&app, &format!("{PAGE}/lock"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    office
        .budi
        .get(&app, &format!("{PAGE}/export"))
        .await
        .assert_status(403);
    office
        .budi
        .put(&app, "/payroll/exceptions/1", json!({ "decision": "dismiss" }))
        .await
        .assert_status(403);
}

#[laravel::test(app = create)]
async fn a_period_goes_from_preview_to_acknowledged_by_two_people(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;

    office
        .hr
        .post(&app, "/payroll/cutoffs", json!({ "month": PERIOD }))
        .await
        .assert_redirect_to(PAGE);
    let cutoff = prop(&app, &office.hr, PAGE, "cutoff").await;
    assert_eq!(
        (cutoff["state"].as_str(), cutoff["total"].as_i64()),
        (Some("preview"), Some(16_250_000))
    );
    assert_eq!(prop(&app, &office.hr, PAGE, "readiness").await["blockers"], json!([]));
    let employees = prop(&app, &office.hr, PAGE, "employees").await;
    assert_eq!(employees.as_array().unwrap().len(), 2);
    assert_eq!(prop(&app, &office.hr, PAGE, "prepared_by_me").await, json!(true));

    // The one who composed it may not lock it, even holding the key; someone else does.
    office
        .finance
        .post(&app, "/payroll/cutoffs", json!({ "month": PERIOD }))
        .await
        .assert_redirect_to(PAGE);
    office
        .finance
        .post(&app, &format!("{PAGE}/lock"), json!({}))
        .await
        .assert_redirect_back_with_errors(&["period"]);
    office
        .hr
        .post(&app, "/payroll/cutoffs", json!({ "month": PERIOD }))
        .await
        .assert_redirect_to(PAGE);
    office
        .finance
        .post(&app, &format!("{PAGE}/lock"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(prop(&app, &office.finance, PAGE, "cutoff").await["state"], "locked");
    // A locked period is composed no more.
    office
        .hr
        .post(&app, "/payroll/cutoffs", json!({ "month": PERIOD }))
        .await
        .assert_redirect_back_with_errors(&["period"]);

    office
        .hr
        .post(&app, &format!("{PAGE}/export"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    office
        .hr
        .post(&app, &format!("{PAGE}/export"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(published("hrms.payroll.cutoff_exported.v1").await.len(), 1);
    let export = prop(&app, &office.hr, PAGE, "export").await;
    assert_eq!(export["contract"], "hrms.payroll.cutoff.v1");
    let download = office.hr.get(&app, &format!("{PAGE}/export")).await;
    download.assert_ok().assert_download("payroll-2026-12-v1.csv");
    let csv = download.text();
    assert!(csv.contains("Budi Santoso") && csv.contains("reimbursement") && csv.contains("cash_advance"));
    office
        .hr
        .get(&app, &format!("{PAGE}/export?format=json"))
        .await
        .assert_ok()
        .assert_download("payroll-2026-12-v1.json");

    office
        .hr
        .post(
            &app,
            &format!("{PAGE}/acknowledgement"),
            json!({ "reference": "BANK-1", "received_total": 16_000_000 }),
        )
        .await
        .assert_redirect_back_with_errors(&["received_total"]);
    let open = prop(&app, &office.hr, PAGE, "exceptions").await;
    assert_eq!(open[0]["kind"], "export_mismatch");
    office
        .hr
        .post(
            &app,
            &format!("{PAGE}/acknowledgement"),
            json!({ "reference": "BANK-1", "received_total": 16_250_000 }),
        )
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(prop(&app, &office.hr, PAGE, "cutoff").await["state"], "acknowledged");

    for action in [
        "payroll.cutoff_prepared",
        "payroll.cutoff_locked",
        "payroll.cutoff_exported",
        "payroll.cutoff_acknowledged",
    ] {
        assert!(audited(action).await >= 1, "{action}");
    }
    assert_eq!(published("hrms.payroll.cutoff_locked.v1").await[0]["total"], 16_250_000);
    assert_eq!(
        published("hrms.payroll.cutoff_acknowledged.v1").await[0]["reference"],
        "BANK-1"
    );
    assert_eq!(published("hrms.payroll.deduction_reconciled.v1").await.len(), 1);
}

#[laravel::test(app = create)]
async fn opening_a_period_again_asks_for_the_reason_and_leaves_a_trail(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    office
        .hr
        .post(&app, "/payroll/cutoffs", json!({ "month": PERIOD }))
        .await
        .assert_redirect_to(PAGE);
    office
        .finance
        .post(&app, &format!("{PAGE}/lock"), json!({}))
        .await
        .assert_redirect_back_without_errors();

    office
        .finance
        .post(&app, &format!("{PAGE}/reopening"), json!({ "reason": "" }))
        .await
        .assert_redirect_back_with_errors(&["reason"]);
    office
        .finance
        .post(&app, &format!("{PAGE}/reopening"), json!({ "reason": "Salah hitung" }))
        .await
        .assert_redirect_back_without_errors();
    let cutoff = prop(&app, &office.finance, PAGE, "cutoff").await;
    assert_eq!(
        (cutoff["state"].as_str(), cutoff["version"].as_u64()),
        (Some("preview"), Some(2))
    );
    assert_eq!(cutoff["reopen_reason"], "Salah hitung");
    assert_eq!(audited("payroll.cutoff_reopened").await, 1);
    assert_eq!(
        published("hrms.payroll.cutoff_reopened.v1").await[0]["reason"],
        "Salah hitung"
    );
}

#[laravel::test(app = create)]
async fn the_old_and_the_new_version_of_the_reopening_are_published_together_or_not_at_all(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    office
        .hr
        .post(&app, "/payroll/cutoffs", json!({ "month": PERIOD }))
        .await
        .assert_redirect_to(PAGE);
    office
        .finance
        .post(&app, &format!("{PAGE}/lock"), json!({}))
        .await
        .assert_redirect_back_without_errors();

    // The events cannot be written: the period stays as it was, and neither version is left.
    break_outbox("maju-jaya", true);
    office
        .finance
        .post(&app, &format!("{PAGE}/reopening"), json!({ "reason": "Salah hitung" }))
        .await
        .assert_status(500);
    break_outbox("maju-jaya", false);
    assert_eq!(published("hrms.payroll.cutoff_reopened.v1").await.len(), 0);
    assert_eq!(published("hrms.payroll.cutoff_reopened.v2").await.len(), 0);
    let cutoff = prop(&app, &office.finance, PAGE, "cutoff").await;
    assert_eq!(cutoff["state"], "locked");

    office
        .finance
        .post(&app, &format!("{PAGE}/reopening"), json!({ "reason": "Salah hitung" }))
        .await
        .assert_redirect_back_without_errors();
    let old = published("hrms.payroll.cutoff_reopened.v1").await;
    let new = published("hrms.payroll.cutoff_reopened.v2").await;
    assert_eq!((old.len(), new.len()), (1, 1));
    assert_eq!(old[0]["reason"], "Salah hitung");
    // The new one says where and when, and nothing a person wrote.
    let mut keys: Vec<&str> = new[0].as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["from_state", "from_version", "period", "to_version"]);
    assert!(!new[0].to_string().contains("Salah hitung"));
    for key in ["period", "from_state", "from_version", "to_version"] {
        assert_eq!(new[0][key], old[0][key], "{key}");
    }
}

#[laravel::test(app = create)]
async fn an_employee_sees_only_their_own_breakdown_and_only_once_it_is_given_to_finance(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    office
        .hr
        .post(&app, "/payroll/cutoffs", json!({ "month": PERIOD }))
        .await
        .assert_redirect_to(PAGE);
    office
        .finance
        .post(&app, &format!("{PAGE}/lock"), json!({}))
        .await
        .assert_redirect_back_without_errors();

    // Locked is not yet given: nothing to see, and nothing to open.
    assert_eq!(prop(&app, &office.budi, "/payslips", "periods").await, json!([]));
    office.budi.get(&app, "/payslips/2026-12").await.assert_status(404);

    office
        .hr
        .post(&app, &format!("{PAGE}/export"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    let periods = prop(&app, &office.budi, "/payslips", "periods").await;
    assert_eq!(
        (periods[0]["period"].as_str(), periods[0]["net"].as_i64()),
        (Some("2026-12"), Some(9_250_000))
    );

    let mine = prop(&app, &office.budi, "/payslips/2026-12", "period").await;
    assert_eq!(mine["lines"].as_array().unwrap().len(), 3);
    assert_eq!(mine["net"], 9_250_000);
    let his = prop(&app, &office.andi, "/payslips/2026-12", "period").await;
    assert_eq!(
        (his["lines"].as_array().unwrap().len(), his["net"].as_i64()),
        (1, Some(7_000_000))
    );
    // Whoever has no pay in it finds nothing, and HR is no exception for its own account.
    office.hr.get(&app, "/payslips/2026-12").await.assert_status(404);
    office.budi.get(&app, "/payslips/2026-11").await.assert_status(404);

    assert_eq!(audited("payroll.payslip_viewed").await, 2);
    let views = in_tenant("maju-jaya", async || {
        PayrollSlipView::query().get().await.unwrap().len()
    })
    .await;
    assert_eq!(views, 2);
}

#[laravel::test(app = create)]
async fn the_reports_show_the_periods_and_what_is_waiting(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    office.budi.get(&app, "/payroll/reports").await.assert_status(403);
    office
        .hr
        .post(&app, "/payroll/cutoffs", json!({ "month": PERIOD }))
        .await
        .assert_redirect_to(PAGE);

    let periods = prop(&app, &office.hr, "/payroll/reports", "periods").await;
    assert_eq!(
        (
            periods[0]["period"].as_str(),
            periods[0]["state"].as_str(),
            periods[0]["reimbursement"].as_i64()
        ),
        (Some("2026-12"), Some("preview"), Some(250_000))
    );
    assert_eq!(periods[0]["cash_advance"], -1_000_000);
    let aging = prop(&app, &office.hr, "/payroll/reports", "aging").await;
    assert_eq!(
        (aging[0]["count"].as_u64(), aging[0]["amount"].as_i64()),
        (Some(1), Some(250_000))
    );
    assert_eq!(
        prop(&app, &office.hr, "/payroll/reports", "outstanding_advances").await,
        3_000_000
    );
}
