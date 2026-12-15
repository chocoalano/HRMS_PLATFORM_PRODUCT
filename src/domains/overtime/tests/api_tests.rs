//! Overtime asked and answered from a phone.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::testing::fixtures::api::{body, delete, get, post, put};
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, reports_to};
use crate::testing::fixtures::{bearers, create, platform};

/// Monday 14 December 2026. Budi reports to Andi.
async fn office(app: &Application, platform: &FakePlatform) {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-andi", "Andi Pratama");
    Person::with(app, platform, "sub-sari", &SELF).await;
    Person::with(app, platform, "sub-budi", &SELF).await;
    Person::with(app, platform, "sub-andi", &SELF).await;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    reports_to(budi, andi).await;
}

async fn data(app: &Application, sub: &str, path: &str) -> Value {
    let answer = get(app, sub, path).await;
    answer.assert_ok();

    body(&answer)["data"].clone()
}

fn asking(starts: &str, ends: &str) -> Value {
    json!({ "work_date": "2026-12-14", "starts": starts, "ends": ends, "reason": "Tutup buku" })
}

#[laravel::test(app = create)]
async fn overtime_is_asked_rejected_and_listed_through_the_api(app: Application) {
    let platform = platform();
    let web = platform.serve();
    office(&app, &platform).await;
    drop(web);
    let _api = bearers();

    let long = post(
        &app,
        "sub-budi",
        "/overtime/requests",
        "overtime-1",
        asking("17:00", "22:00"),
    )
    .await;
    long.assert_status(422);
    assert!(body(&long)["error"]["fields"]["ends"].is_array(), "{}", long.text());

    let odd = post(
        &app,
        "sub-budi",
        "/overtime/requests",
        "overtime-1",
        asking("sore", "19:00"),
    )
    .await;
    odd.assert_status(422);
    assert!(body(&odd)["error"]["fields"]["starts"].is_array(), "{}", odd.text());

    let asked = post(
        &app,
        "sub-budi",
        "/overtime/requests",
        "overtime-1",
        asking("17:00", "19:00"),
    )
    .await;
    asked.assert_status(201);
    assert_eq!(body(&asked)["data"]["minutes"], 120);
    assert_eq!(body(&asked)["data"]["status"], "pending");
    let id = body(&asked)["data"]["id"].as_u64().unwrap();

    let waiting = data(&app, "sub-andi", "/approvals").await;
    assert_eq!(waiting[0]["subject"], "overtime");
    assert_eq!(waiting[0]["request_id"], id);

    let decide = format!("/overtime/requests/{id}/decision");
    let bare = put(
        &app,
        "sub-andi",
        &decide,
        "decide-ot-1",
        json!({ "approved": false, "level": 1 }),
    )
    .await;
    bare.assert_status(422);
    assert!(body(&bare)["error"]["fields"]["note"].is_array(), "{}", bare.text());
    put(
        &app,
        "sub-andi",
        &decide,
        "decide-ot-1",
        json!({ "approved": false, "level": 1, "note": "Tidak mendesak" }),
    )
    .await
    .assert_status(200);

    let mine = data(&app, "sub-budi", "/overtime/requests").await;
    assert_eq!(mine["linked"], true);
    assert_eq!(mine["exempt"], false);
    assert_eq!(mine["requests"][0]["status"], "rejected");
    assert_eq!(mine["requests"][0]["progress"]["note"], "Tidak mendesak");
    // Nothing of anyone else's.
    assert_eq!(
        data(&app, "sub-andi", "/overtime/requests").await["requests"],
        json!([])
    );

    let again = post(
        &app,
        "sub-budi",
        "/overtime/requests",
        "overtime-2",
        asking("19:00", "20:00"),
    )
    .await;
    again.assert_status(201);
    let id = body(&again)["data"]["id"].as_u64().unwrap();
    delete(&app, "sub-budi", &format!("/overtime/requests/{id}"), "cancel-ot-1")
        .await
        .assert_status(200);
    assert!(
        data(&app, "sub-andi", "/approvals")
            .await
            .as_array()
            .unwrap()
            .is_empty()
    );
}
