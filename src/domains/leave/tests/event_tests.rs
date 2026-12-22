//! What leave tells the rest of the platform: one event for each thing that was decided, written in
//! the transaction that decided it, with identifiers and no reason or paper.

use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::shared::auth::access::permission;
use crate::shared::events::{OutboxEvent, catalog};
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, leaves, reports_to};
use crate::testing::fixtures::{create, in_tenant, platform};

const HR: [&str; 3] = [
    permission::LEAVE_MANAGE,
    permission::ATTENDANCE_MANAGE,
    permission::SELF_VIEW,
];

const REQUESTED: &str = "hrms.timeoff.requested.v1";
const APPROVED: &str = "hrms.timeoff.approved.v1";
const REJECTED: &str = "hrms.timeoff.rejected.v1";
const CANCELLED: &str = "hrms.timeoff.cancelled.v1";

struct Office {
    hr: Person,
    budi: Person,
    andi: Person,
    budi_id: u64,
    annual: u64,
}

/// Monday 14 December 2026. HR, and Budi who reports to Andi and has twelve days.
async fn office(app: &Application, platform: &FakePlatform) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-andi", "Andi Pratama");
    let hr = Person::with(app, platform, "sub-sari", &HR).await;
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let andi = Person::with(app, platform, "sub-andi", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    reports_to(budi_id, andi_id).await;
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
        json!({ "leave_type_id": annual, "employee_ids": [budi_id], "days": 12 }),
    )
    .await
    .assert_redirect_back_without_errors();

    Office {
        hr,
        budi,
        andi,
        budi_id,
        annual,
    }
}

fn asking(leave_type_id: u64, starts_on: &str, ends_on: &str) -> Value {
    json!({
        "leave_type_id": leave_type_id,
        "starts_on": starts_on,
        "ends_on": ends_on,
        "reason": "Acara keluarga besar",
    })
}

async fn ask(app: &Application, office: &Office, starts_on: &str, ends_on: &str) -> u64 {
    office
        .budi
        .post(app, "/time-off/requests", asking(office.annual, starts_on, ends_on))
        .await
        .assert_redirect_back_without_errors();

    office
        .budi
        .list(app, "/time-off", "requests")
        .await
        .iter()
        .filter_map(|one| one["id"].as_u64())
        .max()
        .expect("the request")
}

async fn decide_url(app: &Application, office: &Office) -> String {
    office.andi.list(app, "/approvals", "waiting").await[0]["decide_url"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn events(name: &str) -> Vec<OutboxEvent> {
    in_tenant("maju-jaya", async || {
        OutboxEvent::query()
            .filter(OutboxEvent::name.eq(name))
            .order_by(OutboxEvent::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

async fn counts() -> [usize; 4] {
    [
        events(REQUESTED).await.len(),
        events(APPROVED).await.len(),
        events(REJECTED).await.len(),
        events(CANCELLED).await.len(),
    ]
}

fn keys(payload: &Value) -> Vec<String> {
    let mut keys: Vec<String> = payload.as_object().unwrap().keys().cloned().collect();
    keys.sort();

    keys
}

#[laravel::test(app = create)]
async fn leave_request_publishes_one_event_with_identifiers_only(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    let id = ask(&app, &office, "2026-12-21", "2026-12-23").await;

    let published = events(REQUESTED).await;
    assert_eq!(published.len(), 1);
    let event = &published[0];
    let payload = &event.payload.0;
    assert_eq!(
        keys(payload),
        [
            "days",
            "employee_id",
            "ends_on",
            "leave_type_id",
            "request_id",
            "starts_on"
        ]
    );
    assert_eq!(payload["request_id"], id);
    assert_eq!(payload["employee_id"], office.budi_id);
    assert_eq!(payload["leave_type_id"], office.annual);
    assert_eq!(payload["starts_on"], "2026-12-21");
    assert_eq!(payload["ends_on"], "2026-12-23");
    assert_eq!(payload["days"].as_f64(), Some(3.0));
    assert!(
        !payload.to_string().contains("Acara keluarga"),
        "no reason in the event"
    );
    assert!(catalog::undeclared_keys(REQUESTED, payload).is_empty());
    assert_eq!(event.subject, format!("leave_request:{id}"));
    assert_eq!(event.actor_sub.as_deref(), Some("sub-budi"));
    assert_eq!(event.event_version, Some(1));
    assert!(event.causation_id.is_some(), "the request behind it is named");
}

#[laravel::test(app = create)]
async fn a_refused_leave_request_publishes_nothing(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    ask(&app, &office, "2026-12-21", "2026-12-23").await;

    office
        .budi
        .post(
            &app,
            "/time-off/requests",
            asking(office.annual, "2026-12-22", "2026-12-22"),
        )
        .await
        .assert_redirect_back_with_errors(&["starts_on"]);
    office
        .budi
        .post(
            &app,
            "/time-off/requests",
            asking(office.annual, "2027-01-04", "2027-01-22"),
        )
        .await
        .assert_redirect_back_with_errors(&["ends_on"]);

    assert_eq!(counts().await, [1, 0, 0, 0]);
}

#[laravel::test(app = create)]
async fn leave_decision_publishes_event_in_the_same_transaction(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = ask(&app, &office, "2026-12-21", "2026-12-23").await;
    let decide = decide_url(&app, &office).await;

    // Answers that are refused leave nothing behind.
    office
        .andi
        .put(&app, &decide, json!({ "approved": false, "level": 1 }))
        .await
        .assert_redirect_back_with_errors(&["note"]);
    office
        .budi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_with_errors(&["decision"]);
    assert_eq!(counts().await, [1, 0, 0, 0]);

    office
        .andi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(counts().await, [1, 1, 0, 0]);
    let approved = &events(APPROVED).await[0];
    assert_eq!(approved.payload.0["request_id"], id);
    assert_eq!(keys(&approved.payload.0), keys(&events(REQUESTED).await[0].payload.0));
    assert_eq!(approved.actor_sub.as_deref(), Some("sub-andi"));
    assert_eq!(approved.subject, format!("leave_request:{id}"));
    assert!(catalog::undeclared_keys(APPROVED, &approved.payload.0).is_empty());

    // The same answer again changes nothing, and tells nothing.
    let _ = office
        .andi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await;
    let _ = office
        .andi
        .put(
            &app,
            &decide,
            json!({ "approved": false, "level": 1, "note": "Berubah pikiran" }),
        )
        .await;
    assert_eq!(counts().await, [1, 1, 0, 0]);
}

#[laravel::test(app = create)]
async fn a_no_publishes_rejected_and_nothing_else(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = ask(&app, &office, "2026-12-21", "2026-12-21").await;
    let decide = decide_url(&app, &office).await;

    office
        .andi
        .put(
            &app,
            &decide,
            json!({ "approved": false, "level": 1, "note": "Tim sedang penuh" }),
        )
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(counts().await, [1, 0, 1, 0]);
    let rejected = &events(REJECTED).await[0];
    assert_eq!(rejected.payload.0["request_id"], id);
    assert!(
        !rejected.payload.0.to_string().contains("Tim sedang penuh"),
        "no note in the event"
    );
    assert!(catalog::undeclared_keys(REJECTED, &rejected.payload.0).is_empty());
}

#[laravel::test(app = create)]
async fn a_decision_the_balance_no_longer_allows_publishes_nothing(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    ask(&app, &office, "2026-12-21", "2026-12-23").await;
    let decide = decide_url(&app, &office).await;
    office
        .hr
        .post(
            &app,
            "/time-off/grants",
            json!({ "leave_type_id": office.annual, "employee_ids": [office.budi_id], "days": -10, "note": "Koreksi" }),
        )
        .await
        .assert_redirect_back_without_errors();

    office
        .andi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_with_errors(&["decision"]);

    assert_eq!(counts().await, [1, 0, 0, 0]);
}

#[laravel::test(app = create)]
async fn cancelling_publishes_cancelled_with_the_state_it_was_in_and_only_once(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    let waiting = ask(&app, &office, "2026-12-21", "2026-12-21").await;
    office
        .budi
        .delete(&app, &format!("/time-off/requests/{waiting}"))
        .await
        .assert_redirect_back_without_errors();
    let _ = office.budi.delete(&app, &format!("/time-off/requests/{waiting}")).await;
    assert_eq!(counts().await, [1, 0, 0, 1]);
    let first = &events(CANCELLED).await[0];
    assert_eq!(first.payload.0["request_id"], waiting);
    assert_eq!(first.payload.0["was"], "pending");

    let taken = ask(&app, &office, "2026-12-28", "2026-12-28").await;
    let decide = decide_url(&app, &office).await;
    office
        .andi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_without_errors();
    office
        .hr
        .delete(&app, &format!("/time-off/requests/{taken}"))
        .await
        .assert_redirect_back_without_errors();
    let _ = office.hr.delete(&app, &format!("/time-off/requests/{taken}")).await;

    assert_eq!(counts().await, [2, 1, 0, 2]);
    let second = &events(CANCELLED).await[1];
    assert_eq!(
        (second.payload.0["request_id"].clone(), second.payload.0["was"].clone()),
        (json!(taken), json!("approved"))
    );
    assert_eq!(second.actor_sub.as_deref(), Some("sub-sari"));
    assert!(catalog::undeclared_keys(CANCELLED, &second.payload.0).is_empty());
}

#[laravel::test(app = create)]
async fn a_request_closed_because_the_person_left_publishes_cancelled_without_an_actor(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = ask(&app, &office, "2026-12-21", "2026-12-21").await;
    app.command("leave:close-departed").await.assert_successful();
    assert_eq!(counts().await, [1, 0, 0, 0], "nobody has left");

    leaves(office.budi_id).await;
    app.command("leave:close-departed").await.assert_successful();
    app.command("leave:close-departed").await.assert_successful();

    assert_eq!(counts().await, [1, 0, 0, 1]);
    let event = &events(CANCELLED).await[0];
    assert_eq!(
        (event.payload.0["request_id"].clone(), event.payload.0["was"].clone()),
        (json!(id), json!("pending"))
    );
    assert_eq!(event.actor_sub, None);
}
