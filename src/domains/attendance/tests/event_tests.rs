//! What attendance tells the rest of the platform about a correction: one event for the answer,
//! written in the transaction that gave it, whatever the answer was, and no note.

use laravel::storage::{self, FakeDisk};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::clock_tests::{ELSEWHERE, here, morning, office, roster_today, send};
use super::common::{MONDAY, Person, at};
use crate::shared::events::{OutboxEvent, catalog};
use crate::testing::fixtures::{create, in_tenant, platform};

const DECIDED: &str = "hrms.attendance.correction_decided.v1";
const APPROVED: &str = "hrms.attendance.correction_approved.v1";

fn files() -> FakeDisk {
    storage::fake("local").unwrap()
}

async fn rows(name: &str) -> Vec<OutboxEvent> {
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

async fn asked(app: &Application, who: &Person) {
    who.post(
        app,
        "/attendance/corrections",
        json!({ "work_date": MONDAY, "clock_in": "08:00", "clock_out": "17:00", "reason": "Lupa absen karena rapat" }),
    )
    .await
    .assert_redirect_back_without_errors();
}

async fn waiting_id(app: &Application, who: &Person) -> u64 {
    who.get(app, "/attendance/approvals")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("corrections")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .and_then(|one| one["id"].as_u64())
        .expect("a correction waits")
}

#[laravel::test(app = create)]
async fn an_approved_correction_publishes_decided_once_beside_the_old_event(app: Application) {
    app.travel_to(at(MONDAY, "18:00"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    asked(&app, &office.andi).await;
    let id = waiting_id(&app, &office.hr).await;
    let path = format!("/attendance/corrections/{id}");

    // Refused answers leave nothing behind.
    office
        .hr
        .put(&app, &path, json!({ "approved": false }))
        .await
        .assert_redirect_back_with_errors(&["note"]);
    office
        .andi
        .put(&app, &path, json!({ "approved": true }))
        .await
        .assert_forbidden();
    assert!(rows(DECIDED).await.is_empty());

    office
        .hr
        .put(&app, &path, json!({ "approved": true }))
        .await
        .assert_redirect_back_without_errors();
    let _ = office.hr.put(&app, &path, json!({ "approved": true })).await;
    let _ = office
        .hr
        .put(&app, &path, json!({ "approved": false, "note": "Berubah pikiran" }))
        .await;

    let decided = rows(DECIDED).await;
    assert_eq!(decided.len(), 1, "the answer is told once");
    assert_eq!(rows(APPROVED).await.len(), 1, "the event that was already there stays");
    let event = &decided[0];
    let payload = &event.payload.0;
    let mut keys: Vec<_> = payload.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["correction", "decision", "employee_id", "work_date"]);
    assert_eq!(payload["correction"], id);
    assert_eq!(payload["employee_id"], office.andi_id);
    assert_eq!(payload["work_date"], MONDAY);
    assert_eq!(payload["decision"], "approved");
    assert!(!payload.to_string().contains("Lupa absen"), "no reason in the event");
    assert!(catalog::undeclared_keys(DECIDED, payload).is_empty());
    assert_eq!(event.subject, format!("employee:{}", office.andi_id));
    assert_eq!(event.actor_sub.as_deref(), Some("sub-sari"));
    assert_eq!(event.event_version, Some(1));
    assert!(event.causation_id.is_some());
}

#[laravel::test(app = create)]
async fn a_rejected_correction_publishes_decided_and_not_approved(app: Application) {
    app.travel_to(at(MONDAY, "18:00"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    asked(&app, &office.andi).await;
    let id = waiting_id(&app, &office.hr).await;

    office
        .hr
        .put(
            &app,
            &format!("/attendance/corrections/{id}"),
            json!({ "approved": false, "note": "Jam tidak sesuai bukti" }),
        )
        .await
        .assert_redirect_back_without_errors();

    let decided = rows(DECIDED).await;
    assert_eq!(decided.len(), 1);
    assert_eq!(decided[0].payload.0["decision"], "rejected");
    assert!(
        !decided[0].payload.0.to_string().contains("Jam tidak sesuai"),
        "no note in the event"
    );
    assert!(rows(APPROVED).await.is_empty());
}

#[laravel::test(app = create)]
async fn punch_events_keep_to_the_keys_the_catalog_promises(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    let mut body = here(ELSEWHERE, "k1");
    body["reason"] = json!("Menemui pelanggan");

    send(&app, &office.andi, "in", body)
        .await
        .assert_redirect_back_without_errors();

    for name in ["hrms.attendance.clocked_in.v1", "hrms.attendance.exception.v1"] {
        let told = rows(name).await;
        assert_eq!(told.len(), 1, "{name}");
        assert!(catalog::undeclared_keys(name, &told[0].payload.0).is_empty(), "{name}");
        assert!(!told[0].payload.0.to_string().contains("Menemui pelanggan"), "{name}");
    }
}
