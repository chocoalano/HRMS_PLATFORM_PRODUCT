//! What overtime tells the rest of the platform: one event for each thing that was decided, written
//! in the transaction that decided it, with identifiers and the hours and never the reason.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::shared::auth::access::permission;
use crate::shared::events::{OutboxEvent, catalog};
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, reports_to, suspends};
use crate::testing::fixtures::{create, in_tenant, platform};

const HR: [&str; 3] = [
    permission::OVERTIME_MANAGE,
    permission::EMPLOYEES_UPDATE,
    permission::SELF_VIEW,
];

const REQUESTED: &str = "hrms.overtime.requested.v1";
const APPROVED: &str = "hrms.overtime.approved.v1";
const REJECTED: &str = "hrms.overtime.rejected.v1";
const CANCELLED: &str = "hrms.overtime.cancelled.v1";

struct Office {
    hr: Person,
    budi: Person,
    andi: Person,
    budi_id: u64,
}

/// Monday 14 December 2026. Budi reports to Andi.
async fn office(app: &Application, platform: &FakePlatform) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-andi", "Andi Pratama");
    let hr = Person::with(app, platform, "sub-sari", &HR).await;
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let andi = Person::with(app, platform, "sub-andi", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    reports_to(budi_id, andi_id).await;

    Office {
        hr,
        budi,
        andi,
        budi_id,
    }
}

async fn ask(app: &Application, office: &Office, work_date: &str, starts: &str, ends: &str) -> u64 {
    office
        .budi
        .post(
            app,
            "/overtime/requests",
            json!({ "work_date": work_date, "starts": starts, "ends": ends, "reason": "Tutup buku akhir tahun" }),
        )
        .await
        .assert_redirect_back_without_errors();

    office
        .budi
        .list(app, "/overtime", "requests")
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
async fn overtime_request_publishes_one_event_with_identifiers_and_hours_only(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    let id = ask(&app, &office, "2026-12-14", "17:00", "20:00").await;
    office
        .budi
        .post(
            &app,
            "/overtime/requests",
            json!({ "work_date": "2026-12-14", "starts": "18:00", "ends": "19:00", "reason": "Tumpang tindih" }),
        )
        .await
        .assert_redirect_back_with_errors(&["starts"]);

    let published = events(REQUESTED).await;
    assert_eq!(published.len(), 1, "the refused request told nothing");
    let event = &published[0];
    let payload = &event.payload.0;
    assert_eq!(
        keys(payload),
        ["employee_id", "end_minute", "request_id", "start_minute", "work_date"]
    );
    assert_eq!(payload["request_id"], id);
    assert_eq!(payload["employee_id"], office.budi_id);
    assert_eq!(payload["work_date"], "2026-12-14");
    assert_eq!(
        (payload["start_minute"].clone(), payload["end_minute"].clone()),
        (json!(1020), json!(1200))
    );
    assert!(!payload.to_string().contains("Tutup buku"), "no reason in the event");
    assert!(catalog::undeclared_keys(REQUESTED, payload).is_empty());
    assert_eq!(event.subject, format!("overtime_request:{id}"));
    assert_eq!(event.actor_sub.as_deref(), Some("sub-budi"));
    assert_eq!(event.event_version, Some(1));
    assert!(event.causation_id.is_some());
}

#[laravel::test(app = create)]
async fn overtime_decision_publishes_event_in_the_same_transaction(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = ask(&app, &office, "2026-12-14", "17:00", "20:00").await;
    let decide = decide_url(&app, &office).await;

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
    assert!(catalog::undeclared_keys(APPROVED, &approved.payload.0).is_empty());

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
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = ask(&app, &office, "2026-12-14", "17:00", "19:00").await;
    let decide = decide_url(&app, &office).await;

    office
        .andi
        .put(
            &app,
            &decide,
            json!({ "approved": false, "level": 1, "note": "Tidak perlu" }),
        )
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(counts().await, [1, 0, 1, 0]);
    let rejected = &events(REJECTED).await[0];
    assert_eq!(rejected.payload.0["request_id"], id);
    assert!(!rejected.payload.0.to_string().contains("Tidak perlu"));
    assert!(catalog::undeclared_keys(REJECTED, &rejected.payload.0).is_empty());
}

#[laravel::test(app = create)]
async fn cancelling_publishes_cancelled_with_the_state_it_was_in_and_only_once(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    let waiting = ask(&app, &office, "2026-12-14", "17:00", "18:00").await;
    office
        .budi
        .delete(&app, &format!("/overtime/requests/{waiting}"))
        .await
        .assert_redirect_back_without_errors();
    let _ = office.budi.delete(&app, &format!("/overtime/requests/{waiting}")).await;
    assert_eq!(counts().await, [1, 0, 0, 1]);
    let first = &events(CANCELLED).await[0];
    assert_eq!(
        (first.payload.0["request_id"].clone(), first.payload.0["was"].clone()),
        (json!(waiting), json!("pending"))
    );

    let taken = ask(&app, &office, "2026-12-15", "17:00", "19:00").await;
    let decide = decide_url(&app, &office).await;
    office
        .andi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_without_errors();
    office
        .hr
        .delete(&app, &format!("/overtime/requests/{taken}"))
        .await
        .assert_redirect_back_without_errors();
    let _ = office.hr.delete(&app, &format!("/overtime/requests/{taken}")).await;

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
async fn overtime_closed_because_the_account_stopped_publishes_cancelled_without_an_actor(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let coming = ask(&app, &office, "2026-12-16", "17:00", "19:00").await;
    app.travel_to("2026-12-15T02:00:00Z".parse::<Timestamp>().unwrap());
    suspends(office.budi.sub).await;

    app.command("overtime:close-departed").await.assert_successful();
    app.command("overtime:close-departed").await.assert_successful();

    assert_eq!(counts().await, [1, 0, 0, 1]);
    let event = &events(CANCELLED).await[0];
    assert_eq!(
        (event.payload.0["request_id"].clone(), event.payload.0["was"].clone()),
        (json!(coming), json!("pending"))
    );
    assert_eq!(event.actor_sub, None);
}
