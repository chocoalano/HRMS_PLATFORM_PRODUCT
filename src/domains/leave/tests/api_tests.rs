//! Leave asked and answered from a phone.

use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::shared::auth::access::permission;
use crate::testing::fixtures::api::{body, delete, get, post, put};
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, reports_to};
use crate::testing::fixtures::{bearers, create, platform};

const HR: [&str; 3] = [
    permission::LEAVE_MANAGE,
    permission::ATTENDANCE_MANAGE,
    permission::SELF_VIEW,
];

/// Monday 14 December 2026. Budi reports to Andi and has twelve days.
async fn office(app: &Application, platform: &FakePlatform) {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-andi", "Andi Pratama");
    let hr = Person::with(app, platform, "sub-sari", &HR).await;
    Person::with(app, platform, "sub-budi", &SELF).await;
    Person::with(app, platform, "sub-andi", &SELF).await;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    reports_to(budi, andi).await;
    hr.post(app, "/time-off/default-types", json!({}))
        .await
        .assert_redirect_back_without_errors();
    let annual = hr
        .list(app, "/time-off/admin", "types")
        .await
        .iter()
        .find(|one| one["name"] == "Cuti tahunan")
        .and_then(|one| one["id"].as_u64())
        .expect("the type");
    hr.post(
        app,
        "/time-off/grants",
        json!({ "leave_type_id": annual, "employee_ids": [budi], "days": 12 }),
    )
    .await
    .assert_redirect_back_without_errors();
}

async fn list(app: &Application, sub: &str, path: &str) -> Vec<Value> {
    let answer = get(app, sub, path).await;
    answer.assert_ok();

    body(&answer)["data"].as_array().cloned().expect("a list")
}

fn named(items: &[Value], name: &str) -> Value {
    items.iter().find(|one| one["name"] == name).cloned().expect(name)
}

fn asking(leave_type_id: &Value) -> Value {
    json!({
        "leave_type_id": leave_type_id,
        "starts_on": "2026-12-21",
        "ends_on": "2026-12-22",
        "reason": "Acara keluarga",
    })
}

#[laravel::test(app = create)]
async fn leave_is_asked_and_approved_through_the_api(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    office(&app, &platform).await;
    drop(web);
    let _api = bearers();

    let annual = named(&list(&app, "sub-budi", "/time-off/types").await, "Cuti tahunan")["id"].clone();
    let balances = list(&app, "sub-budi", "/time-off/balances").await;
    assert_eq!(named(&balances, "Cuti tahunan")["available"], 12);

    let first = post(&app, "sub-budi", "/time-off/requests", "leave-1", asking(&annual)).await;
    first.assert_status(201);
    let again = post(&app, "sub-budi", "/time-off/requests", "leave-1", asking(&annual)).await;
    again.assert_status(201);
    assert_eq!(body(&first)["data"], body(&again)["data"]);
    let id = body(&first)["data"]["id"].as_u64().unwrap();
    assert_eq!(body(&first)["data"]["status"], "pending");
    assert_eq!(body(&first)["data"]["days"], 2);
    assert_eq!(body(&first)["data"]["progress"]["level"], 1);
    assert_eq!(list(&app, "sub-budi", "/time-off/requests").await.len(), 1);

    let waiting = list(&app, "sub-andi", "/approvals").await;
    assert_eq!(waiting[0]["subject"], "leave");
    assert_eq!(waiting[0]["request_id"], id);
    assert_eq!(waiting[0]["who"], "Budi Santoso");
    assert_eq!(waiting[0]["level"], 1);

    let decide = format!("/time-off/requests/{id}/decision");
    let yes = json!({ "approved": true, "level": 1 });
    put(&app, "sub-andi", &decide, "decide-1", yes.clone())
        .await
        .assert_status(200);
    put(&app, "sub-andi", &decide, "decide-1", yes).await.assert_status(200);

    assert!(list(&app, "sub-andi", "/approvals").await.is_empty());
    assert_eq!(
        list(&app, "sub-budi", "/time-off/requests").await[0]["status"],
        "approved"
    );
    let balances = list(&app, "sub-budi", "/time-off/balances").await;
    assert_eq!(named(&balances, "Cuti tahunan")["available"], 10);
}

#[laravel::test(app = create)]
async fn a_refusal_names_the_field_and_a_stranger_cannot_decide(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    office(&app, &platform).await;
    drop(web);
    let _api = bearers();
    let annual = named(&list(&app, "sub-budi", "/time-off/types").await, "Cuti tahunan")["id"].clone();

    let mut weekend = asking(&annual);
    weekend["starts_on"] = json!("2026-12-19");
    weekend["ends_on"] = json!("2026-12-20");
    let refused = post(&app, "sub-budi", "/time-off/requests", "leave-2", weekend).await;
    refused.assert_status(422);
    assert_eq!(body(&refused)["error"]["code"], "validation_failed");
    assert!(
        body(&refused)["error"]["fields"]["starts_on"].is_array(),
        "{}",
        refused.text()
    );

    // The key of a refused call is free for the corrected one.
    let asked = post(&app, "sub-budi", "/time-off/requests", "leave-2", asking(&annual)).await;
    asked.assert_status(201);
    let id = body(&asked)["data"]["id"].as_u64().unwrap();

    let decide = format!("/time-off/requests/{id}/decision");
    let own = put(
        &app,
        "sub-budi",
        &decide,
        "decide-2",
        json!({ "approved": true, "level": 1 }),
    )
    .await;
    own.assert_status(422);
    assert!(body(&own)["error"]["fields"]["decision"].is_array(), "{}", own.text());

    let unkeyed = app
        .delete(format!("/api/v1/hrms/time-off/requests/{id}"))
        .token(crate::testing::fixtures::token_of("sub-budi"))
        .header("accept", "application/json")
        .await;
    unkeyed.assert_status(422);
    assert_eq!(body(&unkeyed)["error"]["code"], "idempotency_key_required");

    delete(&app, "sub-budi", &format!("/time-off/requests/{id}"), "cancel-2")
        .await
        .assert_status(200);
    assert_eq!(
        list(&app, "sub-budi", "/time-off/requests").await[0]["status"],
        "cancelled"
    );

    let calendar = get(&app, "sub-budi", "/time-off/calendar?month=2026-12").await;
    calendar.assert_ok();
    assert_eq!(body(&calendar)["data"]["month"], "2026-12");
    assert!(list(&app, "sub-budi", "/time-off/collective-days").await.is_empty());
}
