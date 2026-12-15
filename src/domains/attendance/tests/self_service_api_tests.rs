//! What someone does about their own attendance, and decides about their team's, from a phone.

use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::clock_tests::{OFFICE, PHOTO, morning, office, punches, roster_today};
use super::common::{MONDAY, Person, SELF, at, employee, joins, link, reports_to};
use super::swap_tests::floor;
use crate::domains::attendance::domain::{Review, Source};
use crate::testing::fixtures::api::{body, delete, get, post, put};
use crate::testing::fixtures::{bearers, create, platform, token_of};

/// Andi (`sub-budi`) works the morning shift and reports to `sub-andi`.
async fn team(app: &Application, platform: &FakePlatform) {
    joins(platform, "sub-andi", "Andi Pratama");
    let office = office(app, platform, false).await;
    roster_today(app, &office, morning()).await;
    Person::with(app, platform, "sub-andi", &SELF).await;
    let manager = employee("E-2", "Pratama").await.id;
    link(manager, "sub-andi").await;
    reports_to(office.andi_id, manager, "2026-01-01").await;
}

async fn data(app: &Application, sub: &str, path: &str) -> Value {
    let answer = get(app, sub, path).await;
    answer.assert_ok();

    body(&answer)["data"].clone()
}

async fn clock_in(app: &Application, key: &str, extra: &[(&str, &str)]) -> TestResponse {
    let mut fields = vec![
        ("latitude".to_owned(), OFFICE.0.to_string()),
        ("longitude".to_owned(), OFFICE.1.to_string()),
        ("accuracy".to_owned(), "12".to_owned()),
    ];
    fields.extend(
        extra
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
    );

    app.post("/api/v1/hrms/attendance/clock-in")
        .token(token_of("sub-budi"))
        .header("accept", "application/json")
        .header("idempotency-key", key)
        .attach("selfie", Attachment::from_data(PHOTO.to_vec(), "selfie.jpg"))
        .form(fields)
        .await
}

#[laravel::test(app = create)]
async fn a_punch_kept_offline_waits_for_the_manager(app: Application) {
    app.travel_to(at(MONDAY, "07:30"));
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    team(&app, &platform).await;
    drop(web);
    let _api = bearers();

    let day = data(&app, "sub-budi", "/attendance").await;
    assert_eq!(day["linked"], true);
    assert_eq!(day["date"], MONDAY);
    assert_eq!(day["next"], "in");
    assert_eq!(day["today"][0]["shift"], "Pagi 08:00–17:00");
    assert!(day["places"][0]["latitude"].is_f64(), "{day}");
    assert!(day["places"][0]["radius_m"].is_u64(), "{day}");

    app.travel_to(at(MONDAY, "11:00"));
    // Taken at 07:50 in Jakarta, when there was no signal.
    clock_in(
        &app,
        "key-offline-00001",
        &[("offline", "true"), ("device_at", "2026-12-14T00:50:00Z")],
    )
    .await
    .assert_status(201);

    let kept = punches().await;
    assert_eq!(kept[0].source, Source::Offline);
    assert_eq!(kept[0].review, Review::Pending);
    let day = data(&app, "sub-budi", "/attendance").await;
    assert_eq!(day["next"], "out");
    assert_eq!(day["today"][0]["clock_in"], "07:50");

    let waiting = data(&app, "sub-andi", "/attendance/approvals").await;
    assert_eq!(waiting["punches"][0]["employee"], "Andi");
    let id = waiting["punches"][0]["id"].as_u64().unwrap();
    let selfie = get(&app, "sub-andi", &format!("/attendance/punches/{id}/selfie")).await;
    selfie.assert_ok();

    put(
        &app,
        "sub-andi",
        &format!("/attendance/punches/{id}/review"),
        "review-1",
        json!({ "approved": true }),
    )
    .await
    .assert_status(200);
    assert_eq!(punches().await[0].review, Review::Approved);
    let waiting = data(&app, "sub-andi", "/attendance/approvals").await;
    assert_eq!(waiting["punches"], json!([]));
}

#[laravel::test(app = create)]
async fn a_correction_is_listed_decided_and_withdrawn(app: Application) {
    app.travel_to(at(MONDAY, "07:30"));
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    team(&app, &platform).await;
    drop(web);
    let _api = bearers();
    app.travel_to(at(MONDAY, "18:00"));
    let fix = json!({ "work_date": MONDAY, "clock_in": "08:00", "clock_out": "17:00", "reason": "Lupa absen" });

    post(&app, "sub-budi", "/attendance/corrections", "fix-1", fix.clone())
        .await
        .assert_status(201);
    let mine = data(&app, "sub-budi", "/attendance").await["corrections"].clone();
    assert_eq!(mine[0]["status"], "pending");
    let id = mine[0]["id"].as_u64().unwrap();

    // Somebody else's cannot be taken back.
    delete(&app, "sub-andi", &format!("/attendance/corrections/{id}"), "withdraw-0")
        .await
        .assert_status(404);
    delete(&app, "sub-budi", &format!("/attendance/corrections/{id}"), "withdraw-1")
        .await
        .assert_status(200);

    post(&app, "sub-budi", "/attendance/corrections", "fix-2", fix)
        .await
        .assert_status(201);
    let waiting = data(&app, "sub-andi", "/attendance/approvals").await;
    let id = waiting["corrections"][0]["id"].as_u64().unwrap();
    let decide = format!("/attendance/corrections/{id}/decision");

    let own = put(&app, "sub-budi", &decide, "decide-fix-0", json!({ "approved": true })).await;
    own.assert_status(403);
    let bare = put(&app, "sub-andi", &decide, "decide-fix-1", json!({ "approved": false })).await;
    bare.assert_status(422);
    assert!(body(&bare)["error"]["fields"]["note"].is_array(), "{}", bare.text());
    put(&app, "sub-andi", &decide, "decide-fix-1", json!({ "approved": true }))
        .await
        .assert_status(200);

    let day = data(&app, "sub-budi", "/attendance").await;
    assert_eq!(day["today"][0]["clock_in"], "08:00");
    assert_eq!(day["today"][0]["clock_out"], "17:00");
}

#[laravel::test(app = create)]
async fn colleagues_change_shifts_from_their_phones(app: Application) {
    let platform = platform();
    let web = platform.serve();
    floor(&app, &platform).await;
    drop(web);
    let _api = bearers();

    let board = data(&app, "sub-budi", "/attendance/shift-swaps").await;
    assert_eq!(board["can_ask"], true);
    let asking = json!({
        "entry_id": board["mine"][0]["id"],
        "colleague_entry_id": board["theirs"][0]["id"],
        "reason": "Antar orang tua",
    });
    post(&app, "sub-budi", "/attendance/shift-swaps", "swap-1", asking.clone())
        .await
        .assert_status(201);
    let id = data(&app, "sub-budi", "/attendance/shift-swaps").await["swaps"][0]["id"]
        .as_u64()
        .unwrap();
    delete(&app, "sub-budi", &format!("/attendance/shift-swaps/{id}"), "unswap-1")
        .await
        .assert_status(200);

    post(&app, "sub-budi", "/attendance/shift-swaps", "swap-2", asking)
        .await
        .assert_status(201);
    let offered = data(&app, "sub-citra", "/attendance/shift-swaps").await;
    assert_eq!(offered["swaps"][0]["can_answer"], true);
    let id = offered["swaps"][0]["id"].as_u64().unwrap();
    put(
        &app,
        "sub-citra",
        &format!("/attendance/shift-swaps/{id}/answer"),
        "answer-1",
        json!({ "agree": true }),
    )
    .await
    .assert_status(200);

    let waiting = data(&app, "sub-andi", "/attendance/approvals").await;
    assert_eq!(waiting["shift_swaps"][0]["id"], id);
    put(
        &app,
        "sub-andi",
        &format!("/attendance/shift-swaps/{id}/decision"),
        "decide-swap-1",
        json!({ "approved": true }),
    )
    .await
    .assert_status(200);

    let after = data(&app, "sub-budi", "/attendance/shift-swaps").await;
    assert_eq!(after["swaps"][0]["status"], "approved");
}
