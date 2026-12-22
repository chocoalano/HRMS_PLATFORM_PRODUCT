//! What attendance lets go of: evidence after 90 days, and old punches once HR has said so.

use laravel::http::client::Attachment;
use laravel::storage::{self, FakeDisk};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::json;

use super::clock_tests::{office, punches};
use super::common::{MONDAY, at, entries};
use crate::domains::attendance::records::AttendanceCorrection;
use crate::testing::fixtures::workforce::punched;
use crate::testing::fixtures::{self as common, create, platform};

fn files() -> FakeDisk {
    storage::fake("local").unwrap()
}

#[laravel::test(app = create)]
async fn old_punches_stay_until_hr_says_how_long(app: Application) {
    app.travel_to(at(MONDAY, "09:00"));
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    punched(
        office.andi_id,
        "2023-06-01",
        "2023-06-01T01:00:00Z",
        "2023-06-01T10:00:00Z",
    )
    .await;
    punched(
        office.andi_id,
        "2026-12-01",
        "2026-12-01T01:00:00Z",
        "2026-12-01T10:00:00Z",
    )
    .await;

    app.command("attendance:retention").await.assert_successful();
    assert_eq!(punches().await.len(), 4, "nothing goes while it is off");

    let url = "/attendance/setup/retention";
    office
        .hr
        .put(&app, url, json!({ "years": 1 }))
        .await
        .assert_redirect_back_with_errors(&["years"]);
    office
        .andi
        .put(&app, url, json!({ "years": 2 }))
        .await
        .assert_forbidden();
    office
        .hr
        .put(&app, url, json!({ "years": 2 }))
        .await
        .assert_redirect()
        .assert_session_missing("errors");
    app.command("attendance:retention").await.assert_successful();

    let kept = punches().await;
    assert_eq!(kept.len(), 2);
    assert!(kept.iter().all(|punch| punch.work_date.to_string() == "2026-12-01"));
    assert_eq!(entries("attendance.punches_purged").await.len(), 1);
    assert_eq!(entries("attendance.retention_changed").await.len(), 1);
}

#[laravel::test(app = create)]
async fn how_old_a_punch_is_goes_by_the_companys_day(app: Application) {
    // 03:00 on the 15th in Jakarta, while UTC still says the 14th.
    app.travel_to("2026-12-14T20:00:00Z".parse::<Timestamp>().unwrap());
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    for day in ["2024-12-14", "2024-12-15"] {
        punched(
            office.andi_id,
            day,
            &format!("{day}T01:00:00Z"),
            &format!("{day}T10:00:00Z"),
        )
        .await;
    }
    office
        .hr
        .put(&app, "/attendance/setup/retention", json!({ "years": 2 }))
        .await
        .assert_redirect()
        .assert_session_missing("errors");

    app.command("attendance:retention").await.assert_successful();

    let days: Vec<String> = punches().await.iter().map(|one| one.work_date.to_string()).collect();
    assert_eq!(days, ["2024-12-15", "2024-12-15"]);
}

#[laravel::test(app = create)]
async fn the_evidence_of_a_correction_goes_after_90_days(app: Application) {
    app.travel_to(at(MONDAY, "18:00"));
    let disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let mut office = office(&app, &platform, false).await;
    office
        .andi
        .upload(
            &app,
            "/attendance/corrections",
            json!({ "work_date": MONDAY, "clock_in": "08:00", "clock_out": "17:00", "reason": "Lupa absen" }),
            "evidence",
            Attachment::from_data(b"%PDF-1.4\n%%EOF\n".to_vec(), "surat.pdf"),
        )
        .await
        .assert_redirect_back_without_errors();
    let id = office
        .hr
        .get(&app, "/attendance/approvals")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("corrections")
        .unwrap()[0]["id"]
        .as_u64()
        .unwrap();
    let url = format!("/attendance/corrections/{id}/evidence");
    let path = common::in_tenant("maju-jaya", async || {
        AttendanceCorrection::query()
            .first()
            .await
            .unwrap()
            .unwrap()
            .evidence_path
    })
    .await
    .unwrap();

    // Still waiting: whoever decides needs it, however old.
    app.travel_to(at("2027-04-01", "01:00"));
    app.command("attendance:retention").await.assert_successful();
    // The session of before has long expired.
    office.hr.again(&app, &platform).await;
    office.hr.get(&app, &url).await.assert_ok();

    office
        .hr
        .put(
            &app,
            &format!("/attendance/corrections/{id}"),
            json!({ "approved": true }),
        )
        .await
        .assert_redirect_back_without_errors();
    app.command("attendance:retention").await.assert_successful();

    office.hr.get(&app, &url).await.assert_not_found();
    disk.assert_missing(&path).await;
    assert_eq!(entries("attendance.evidence_purged").await.len(), 1);
}

#[laravel::test(app = create)]
async fn the_purge_is_on_the_schedule(app: Application) {
    app.command("schedule:list")
        .await
        .assert_successful()
        .assert_output_contains("attendance:retention");
}
