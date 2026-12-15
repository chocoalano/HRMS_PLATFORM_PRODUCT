//! What HR reads about the requests that wait and the ones that were answered.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::shared::auth::access::permission;
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, reports_to};
use crate::testing::fixtures::{create, platform};

const HR: [&str; 3] = [
    permission::OVERTIME_MANAGE,
    permission::EMPLOYEES_UPDATE,
    permission::SELF_VIEW,
];

struct Office {
    hr: Person,
    budi: Person,
    andi: Person,
    citra: Person,
    andi_id: u64,
    citra_id: u64,
}

/// Monday 14 December 2026, 09:00 in Jakarta. Budi reports to Andi, and Citra to nobody.
async fn office(app: &Application, platform: &FakePlatform) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-andi", "Andi Pratama");
    joins(platform, "sub-citra", "Citra Dewi");
    let hr = Person::with(app, platform, "sub-sari", &HR).await;
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let andi = Person::with(app, platform, "sub-andi", &SELF).await;
    let citra = Person::with(app, platform, "sub-citra", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    let citra_id = employee("E-3", "Citra Dewi", "2022-01-03", Some("sub-citra")).await;
    reports_to(budi_id, andi_id).await;

    Office {
        hr,
        budi,
        andi,
        citra,
        andi_id,
        citra_id,
    }
}

async fn ask(app: &Application, who: &Person, work_date: &str) {
    let asking = json!({ "work_date": work_date, "starts": "17:00", "ends": "20:00", "reason": "Tutup buku" });
    who.post(app, "/overtime/requests", asking)
        .await
        .assert_redirect_back_without_errors();
}

async fn waiting(app: &Application, who: &Person) -> Vec<Value> {
    who.list(app, "/approvals", "waiting").await
}

async fn answer(app: &Application, who: &Person, approved: bool, note: &str) {
    let url = waiting(app, who).await[0]["decide_url"].as_str().unwrap().to_owned();
    who.put(app, &url, json!({ "approved": approved, "level": 1, "note": note }))
        .await
        .assert_redirect_back_without_errors();
}

async fn report(app: &Application, who: &Person) -> Value {
    who.get(app, "/approval-reports")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("report")
        .cloned()
        .expect("the report")
}

#[laravel::test(app = create)]
async fn the_report_tells_who_holds_what_and_how_long_answers_took(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let rule = json!({ "subject": "overtime", "levels": 1, "hours": 1, "on_overdue": "escalate" });
    office
        .hr
        .put(&app, "/approval-rules", rule)
        .await
        .assert_redirect_back_without_errors();

    // Refused after half an hour.
    ask(&app, &office.budi, "2026-12-14").await;
    app.travel_to("2026-12-14T02:30:00Z".parse::<Timestamp>().unwrap());
    answer(&app, &office.andi, false, "Tidak perlu lembur").await;

    ask(&app, &office.budi, "2026-12-15").await;
    app.travel_to("2026-12-14T03:00:00Z".parse::<Timestamp>().unwrap());
    ask(&app, &office.budi, "2026-12-16").await;
    app.travel_to("2026-12-14T03:30:00Z".parse::<Timestamp>().unwrap());

    let before = report(&app, &office.hr).await;
    assert_eq!(before["pending"], 2);
    assert_eq!(before["ages"], json!([2, 0, 0, 0]));
    assert_eq!(before["queues"][0]["approver"], "Andi Pratama");
    assert_eq!(before["queues"][0]["waiting"], 2);
    assert_eq!(before["queues"][0]["overdue"], 1);

    // Citra has no manager, so hers waits for HR.
    ask(&app, &office.citra, "2026-12-17").await;
    let after = report(&app, &office.hr).await;
    assert_eq!(after["pending"], 3);
    let unowned = after["unowned"].as_array().unwrap();
    assert_eq!(unowned.len(), 1);
    assert_eq!(unowned[0]["who"], "Citra Dewi");

    let rejected = &after["rejections"][0];
    assert_eq!(rejected["who"], "Budi Santoso");
    assert_eq!(rejected["note"], "Tidak perlu lembur");

    assert_eq!(after["speed"][0]["subject"], "overtime");
    assert_eq!(after["speed"][0]["version"], 1);
    assert_eq!(after["speed"][0]["decided"], 1);
    assert_eq!(after["speed"][0]["average_hours"], 0.5);
}

#[laravel::test(app = create)]
async fn a_turn_held_by_a_delegate_is_listed(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    office
        .hr
        .post(
            &app,
            "/organization/delegations",
            json!({
                "manager_id": office.andi_id,
                "delegate_id": office.citra_id,
                "starts_on": "2026-12-14",
                "ends_on": "2026-12-18",
                "reason": "Dinas luar",
            }),
        )
        .await
        .assert_redirect_back_without_errors();
    ask(&app, &office.budi, "2026-12-15").await;
    answer(&app, &office.citra, true, "").await;

    let report = report(&app, &office.hr).await;

    let held = &report["delegated"][0];
    assert_eq!(held["approver"], "Citra Dewi");
    assert_eq!(held["standing_in_for"], "Andi Pratama");
    assert_eq!(held["who"], "Budi Santoso");
}

#[laravel::test(app = create)]
async fn the_report_is_only_for_who_keeps_the_requests(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    office.budi.get(&app, "/approval-reports").await.assert_status(403);
    office.andi.get(&app, "/approval-reports").await.assert_status(403);
}
