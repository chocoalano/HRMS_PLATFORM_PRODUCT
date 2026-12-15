//! What waits of someone who left, or whose account was stopped, does not stay open.

use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::shared::auth::access::permission;
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, leaves, reports_to, suspends};
use crate::testing::fixtures::{create, platform};

const HR: [&str; 2] = [permission::LEAVE_MANAGE, permission::SELF_VIEW];

struct Office {
    hr: Person,
    budi: Person,
    andi: Person,
    budi_id: u64,
}

/// Monday 14 December 2026. Budi, who reports to Andi, has asked to be away on the 21st.
async fn asked(app: &Application, platform: &FakePlatform) -> Office {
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
    budi.post(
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

    Office {
        hr,
        budi,
        andi,
        budi_id,
    }
}

async fn waiting(app: &Application, who: &Person) -> Vec<Value> {
    who.list(app, "/approvals", "waiting").await
}

async fn statuses(app: &Application, hr: &Person) -> Vec<String> {
    hr.list(app, "/time-off/admin", "requests")
        .await
        .iter()
        .map(|one| one["status"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[laravel::test(app = create)]
async fn a_stopped_account_cannot_be_approved_and_its_request_is_closed(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = asked(&app, &platform).await;
    let decide = waiting(&app, &office.andi).await[0]["decide_url"]
        .as_str()
        .unwrap()
        .to_owned();
    suspends(office.budi.sub).await;

    office
        .andi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_with_errors(&["decision"]);
    app.command("leave:close-departed").await.assert_successful();
    app.command("leave:close-departed").await.assert_successful();

    assert!(waiting(&app, &office.andi).await.is_empty());
    assert_eq!(statuses(&app, &office.hr).await, ["cancelled"]);
}

#[laravel::test(app = create)]
async fn leave_after_someone_left_is_closed_and_leave_before_it_stays(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = asked(&app, &platform).await;
    app.command("leave:close-departed").await.assert_successful();
    assert_eq!(statuses(&app, &office.hr).await, ["pending"], "nobody has left");

    leaves(office.budi_id).await;
    app.command("leave:close-departed").await.assert_successful();

    assert_eq!(statuses(&app, &office.hr).await, ["cancelled"]);
}
