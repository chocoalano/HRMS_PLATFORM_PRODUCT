//! What an approver is told before answering: how the request stood against the rules when it was
//! made, and what was said of it so far.

use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::shared::auth::access::permission;
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, reports_to};
use crate::testing::fixtures::{create, platform};

const HR: [&str; 2] = [permission::LEAVE_MANAGE, permission::SELF_VIEW];

async fn annual_leave(app: &Application, who: &Person) {
    let annual = who
        .list(app, "/time-off", "types")
        .await
        .iter()
        .find(|one| one["name"] == "Cuti tahunan")
        .and_then(|one| one["id"].as_u64())
        .expect("the type");
    who.post(
        app,
        "/time-off/requests",
        json!({
            "leave_type_id": annual,
            "starts_on": "2026-12-21",
            "ends_on": "2026-12-21",
            "reason": "Acara keluarga",
        }),
    )
    .await
    .assert_redirect_back_without_errors();
}

fn check(label: &str, value: &str, ok: bool) -> Value {
    json!({ "label": label, "value": value, "ok": ok })
}

/// Monday 14 December 2026. Budi and Dewi both report to Andi, and Dewi asked for the 21st first.
#[laravel::test(app = create)]
async fn an_approver_sees_the_checks_and_what_was_said_before_them(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    joins(&platform, "sub-andi", "Andi Pratama");
    joins(&platform, "sub-dewi", "Dewi Anggraini");
    let _fake = platform.serve();
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    let budi = Person::with(&app, &platform, "sub-budi", &SELF).await;
    let andi = Person::with(&app, &platform, "sub-andi", &SELF).await;
    let dewi = Person::with(&app, &platform, "sub-dewi", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    let dewi_id = employee("E-3", "Dewi Anggraini", "2020-05-02", Some("sub-dewi")).await;
    reports_to(budi_id, andi_id).await;
    reports_to(dewi_id, andi_id).await;
    hr.post(&app, "/time-off/default-types", json!({}))
        .await
        .assert_redirect_back_without_errors();
    let annual = hr
        .list(&app, "/time-off/admin", "types")
        .await
        .iter()
        .find(|one| one["name"] == "Cuti tahunan")
        .and_then(|one| one["id"].as_u64())
        .expect("the type");
    hr.post(
        &app,
        "/time-off/grants",
        json!({ "leave_type_id": annual, "employee_ids": [budi_id, dewi_id], "days": 12 }),
    )
    .await
    .assert_redirect_back_without_errors();
    hr.put(
        &app,
        "/approval-rules",
        json!({ "subject": "leave", "levels": 1, "hr": true }),
    )
    .await
    .assert_redirect_back_without_errors();
    annual_leave(&app, &dewi).await;
    annual_leave(&app, &budi).await;

    let turn = andi
        .list(&app, "/approvals", "waiting")
        .await
        .into_iter()
        .find(|one| one["who"] == "Budi Santoso")
        .expect("Budi's request");
    assert_eq!(
        turn["checks"],
        json!([
            check("Saldo Cuti tahunan", "12 hari tersedia, diajukan 1", true),
            check("Lampiran", "Tidak diwajibkan", true),
            check("Diajukan", "7 hari sebelum mulai", true),
            check("Rekan satu atasan yang cuti", "Dewi Anggraini", false),
        ])
    );
    assert_eq!(turn["rule_version"], 1);
    assert_eq!(
        turn["history"],
        json!([
            { "level": 1, "who": "Andi Pratama", "approved": null, "at": null, "note": null },
            { "level": 2, "who": "HR", "approved": null, "at": null, "note": null },
        ])
    );

    let decide = turn["decide_url"].as_str().unwrap();
    andi.put(&app, decide, json!({ "approved": true, "level": 1, "note": "Silakan" }))
        .await
        .assert_redirect_back_without_errors();
    let seen = hr
        .list(&app, "/approvals", "waiting")
        .await
        .into_iter()
        .find(|one| one["who"] == "Budi Santoso")
        .expect("Budi's request");
    let first = &seen["history"][0];
    assert_eq!(
        (&first["who"], &first["approved"], &first["note"]),
        (&json!("Andi Pratama"), &json!(true), &json!("Silakan"))
    );
    assert!(first["at"].as_str().is_some_and(|at| at.starts_with("2026-12-14")));
}
