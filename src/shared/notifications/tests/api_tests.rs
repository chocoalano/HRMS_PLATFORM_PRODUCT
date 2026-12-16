//! The bell as a phone reads it.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::shared::notifications::{self, Notice, opens};
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::api::{body, get, put};
use crate::testing::fixtures::workforce::{Person, SELF};
use crate::testing::fixtures::{self as common, bearers, create, platform, tenant_id};

async fn office(app: &Application, platform: &FakePlatform) {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    Person::with(app, platform, "sub-sari", &SELF).await;
    Person::with(app, platform, "sub-budi", &SELF).await;
}

async fn told(sub: &str, key: &str, title: &str) {
    common::in_tenant("maju-jaya", async || {
        let tenant = Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")))
            .await
            .unwrap()
            .unwrap();
        let notice = Notice {
            key,
            title,
            link: Some("/approvals"),
        };
        notifications::deliver(&tenant, sub, &notice).await.unwrap();
    })
    .await;
}

async fn inbox(app: &Application, sub: &str, path: &str) -> Value {
    let answer = get(app, sub, path).await;
    answer.assert_ok();

    body(&answer)["data"].clone()
}

#[test]
fn a_notice_opens_the_screen_that_acts_on_it() {
    for (key, link, screen) in [
        ("approval:1:1", "/approvals", Some("approvals")),
        ("approval:1:done", "/approvals", None),
        ("attendance:correction:2", "/attendance/approvals", Some("approvals")),
        ("attendance:correction:2:done", "/attendance", None),
        ("attendance:swap:3:asked", "/attendance/swaps", Some("attendance")),
        ("attendance:swap:3:agreed", "/attendance/swaps", Some("approvals")),
        ("attendance:swap:3:declined", "/attendance/swaps", None),
        ("contract:4", "/employees/4", None),
        ("announcement:5:v1", "/announcements", Some("announcements")),
        // The result is worth opening too: the reason for a refusal is there.
        ("profile-change:6:done", "/profile", Some("profile")),
        ("profile-change:6", "/profile-changes", None),
        // The person's own withdrawal opens the phone's screen; finance's queue is for the web.
        (
            "earned_wage:7:paid:self",
            "/earned-wage/withdrawals/7",
            Some("earned_wage"),
        ),
        (
            "earned_wage:7:failed:self",
            "/earned-wage/withdrawals/7",
            Some("earned_wage"),
        ),
        ("earned_wage:7:failed", "/earned-wage/exceptions", None),
    ] {
        assert_eq!(opens(key, Some(link)), screen, "{key}");
    }
}

#[laravel::test(app = create)]
async fn a_phone_reads_its_own_bell_and_marks_it(app: Application) {
    let platform = platform();
    let web = platform.serve();
    office(&app, &platform).await;
    drop(web);
    let _api = bearers();
    told("sub-budi", "approval:7:1", "Menunggu persetujuan Anda: Cuti").await;
    told("sub-budi", "approval:3:done", "Lembur disetujui.").await;
    told("sub-sari", "approval:9:1", "Milik orang lain").await;

    let bell = inbox(&app, "sub-budi", "/notifications").await;
    assert_eq!(bell["unread"], 2);
    assert_eq!(bell["next_page"], Value::Null);
    let rows = bell["notifications"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["title"], "Lembur disetujui.");
    assert_eq!(rows[0]["opens"], Value::Null);
    assert_eq!(rows[1]["opens"], "approvals");
    assert_eq!(rows[1]["read"], false);
    let id = rows[1]["id"].as_u64().unwrap();

    let theirs = inbox(&app, "sub-sari", "/notifications").await["notifications"][0]["id"]
        .as_u64()
        .unwrap();
    put(
        &app,
        "sub-budi",
        &format!("/notifications/{theirs}/read"),
        "n-1",
        json!({}),
    )
    .await
    .assert_status(404);

    put(&app, "sub-budi", &format!("/notifications/{id}/read"), "n-2", json!({}))
        .await
        .assert_ok();
    assert_eq!(inbox(&app, "sub-budi", "/notifications").await["unread"], 1);

    put(&app, "sub-budi", "/notification-reads", "n-3", json!({}))
        .await
        .assert_ok();
    assert_eq!(inbox(&app, "sub-budi", "/notifications").await["unread"], 0);
    assert_eq!(inbox(&app, "sub-sari", "/notifications").await["unread"], 1);
}

#[laravel::test(app = create)]
async fn the_bell_is_read_a_page_at_a_time(app: Application) {
    let platform = platform();
    let web = platform.serve();
    office(&app, &platform).await;
    drop(web);
    let _api = bearers();
    for number in 1..=21 {
        told(
            "sub-budi",
            &format!("approval:{number}:done"),
            &format!("Kabar {number}"),
        )
        .await;
    }

    let first = inbox(&app, "sub-budi", "/notifications").await;
    assert_eq!(first["notifications"].as_array().unwrap().len(), 20);
    assert_eq!(first["next_page"], 2);
    let second = inbox(&app, "sub-budi", "/notifications?page=2").await;
    assert_eq!(second["notifications"].as_array().unwrap().len(), 1);
    assert_eq!(second["notifications"][0]["title"], "Kabar 1");
    assert_eq!(second["next_page"], Value::Null);
}
