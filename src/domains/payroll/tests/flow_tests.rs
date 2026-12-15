//! A month simulated from salaries, approved leave without pay and overtime.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::shared::auth::access::permission;
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, punched, reports_to};
use crate::testing::fixtures::{create, platform};

const HR: [&str; 3] = [
    permission::PAYROLL_MANAGE,
    permission::LEAVE_MANAGE,
    permission::SELF_VIEW,
];

struct Office {
    hr: Person,
    budi: Person,
    andi: Person,
    budi_id: u64,
}

/// Monday 14 December 2026. Budi reports to Andi and has a salary; Andi has none.
async fn office(app: &Application, platform: &FakePlatform) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-andi", "Andi Pratama");
    let hr = Person::with(app, platform, "sub-sari", &HR).await;
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let andi = Person::with(app, platform, "sub-andi", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    reports_to(budi_id, andi_id).await;
    hr.post(
        app,
        "/payroll/salaries",
        json!({
            "employee_id": budi_id,
            "effective_from": "2026-01-01",
            "basic": 8_000_000,
            "fixed_allowance": 2_000_000,
            "variable_allowance": 0,
            "grade": "III/a",
        }),
    )
    .await
    .assert_redirect_back_without_errors();

    Office {
        hr,
        budi,
        andi,
        budi_id,
    }
}

async fn approve_all(app: &Application, andi: &Person) {
    for waiting in andi.list(app, "/approvals", "waiting").await {
        let decide = waiting["decide_url"].as_str().unwrap().to_owned();
        andi.put(app, &decide, json!({ "approved": true, "level": 1 }))
            .await
            .assert_redirect_back_without_errors();
    }
}

async fn row(app: &Application, hr: &Person) -> Value {
    hr.list(app, "/payroll?month=2026-12", "rows").await[0].clone()
}

#[laravel::test(app = create)]
async fn a_month_adds_overtime_and_takes_out_unpaid_leave(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    office
        .hr
        .post(&app, "/time-off/default-types", json!({}))
        .await
        .assert_redirect_back_without_errors();
    let unpaid = office
        .hr
        .list(&app, "/time-off/admin", "types")
        .await
        .into_iter()
        .find(|one| one["name"] == "Cuti tanpa upah")
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    // At work from 08:00 to 20:00.
    punched(
        office.budi_id,
        "2026-12-14",
        "2026-12-14T01:00:00Z",
        "2026-12-14T13:00:00Z",
    )
    .await;
    office
        .budi
        .post(
            &app,
            "/time-off/requests",
            json!({ "leave_type_id": unpaid, "starts_on": "2026-12-21", "ends_on": "2026-12-21", "reason": "Urusan" }),
        )
        .await
        .assert_redirect_back_without_errors();
    office
        .budi
        .post(
            &app,
            "/overtime/requests",
            json!({ "work_date": "2026-12-14", "starts": "17:00", "ends": "20:00", "reason": "Tutup buku" }),
        )
        .await
        .assert_redirect_back_without_errors();

    // Twenty-three working days in December 2026 on a five-day week.
    let before = row(&app, &office.hr).await;
    assert_eq!(before["working_days"], 23);
    assert_eq!(before["total"], 10_000_000);
    let warnings = office.hr.list(&app, "/payroll?month=2026-12", "warnings").await;
    assert!(
        warnings.len() >= 3,
        "pending leave, pending overtime and a missing salary: {warnings:?}"
    );

    approve_all(&app, &office.andi).await;
    let after = row(&app, &office.hr).await;
    assert_eq!(after["unpaid_days"], 1);
    assert_eq!(after["unpaid_deduction"], 434_783);
    // 5.5 multiplied hours of 10,000,000 / 173.
    assert_eq!(after["overtime_pay"], 317_919);
    assert_eq!(after["total"], 10_000_000 - 434_783 + 317_919);
    assert_eq!(after["grade"], "III/a");

    // Making the type paid from now on does not rewrite what was asked without pay.
    office
        .hr
        .put(
            &app,
            &format!("/time-off/types/{unpaid}"),
            json!({ "name": "Cuti tanpa upah", "paid": true }),
        )
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(row(&app, &office.hr).await["unpaid_days"], 1);

    let file = office.hr.get(&app, "/payroll/export?month=2026-12").await;
    file.assert_ok();
    assert!(file.text().contains("Budi Santoso"));
    assert!(file.text().contains("9883136"));
}

#[laravel::test(app = create)]
async fn only_payroll_may_see_or_change_salaries(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    office.budi.get(&app, "/payroll").await.assert_status(403);
    office
        .budi
        .get(&app, "/payroll/export?month=2026-12")
        .await
        .assert_status(403);
    office
        .budi
        .post(
            &app,
            "/payroll/salaries",
            json!({ "employee_id": office.budi_id, "effective_from": "2026-12-01", "basic": 1 }),
        )
        .await
        .assert_status(403);
    office
        .hr
        .post(
            &app,
            "/payroll/salaries",
            json!({ "employee_id": office.budi_id, "effective_from": "2026-12-01", "basic": 0 }),
        )
        .await
        .assert_redirect_back_with_errors(&["basic"]);
    office
        .hr
        .put(&app, "/payroll/settings", json!({ "cutoff_day": 31 }))
        .await
        .assert_redirect_back_with_errors(&["cutoff_day"]);
    office
        .hr
        .put(&app, "/payroll/settings", json!({ "cutoff_day": 25 }))
        .await
        .assert_redirect_back_without_errors();
    let props = office.hr.list(&app, "/payroll?month=2026-12", "rows").await;
    assert_eq!(props.len(), 1);
}
