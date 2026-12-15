//! Attendance machines: who a PIN is, their exported logs, and what an adapter sends.

use laravel::http::client::Attachment;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::clock_tests::{Office, morning, office, punches, roster_today, today};
use super::common::{MONDAY, at};
use crate::domains::attendance::{Review, Source};
use crate::shared::events::hmac_hex;
use crate::testing::fixtures::{create, platform, tenant_id};

const SETUP: &str = "/attendance/setup";

async fn prop(app: &Application, office: &Office, name: &str) -> Value {
    office
        .hr
        .get(app, SETUP)
        .await
        .assert_ok()
        .assert_inertia()
        .prop(name)
        .cloned()
        .unwrap_or_default()
}

async fn pin(app: &Application, office: &Office, employee: u64, pin: &str) {
    office
        .hr
        .put(
            app,
            &format!("/attendance/machine-pins/{employee}"),
            json!({ "pin": pin }),
        )
        .await
        .assert_redirect_back_without_errors();
}

async fn import(app: &Application, office: &Office, log: &str) -> Value {
    let file = Attachment::from_data(log.as_bytes().to_vec(), "log.csv");
    let page = office
        .hr
        .upload(
            app,
            "/attendance/machine-logs",
            json!({ "site_id": office.site }),
            "file",
            file,
        )
        .follow_redirects()
        .await;

    page.assert_ok().assert_inertia().page().flash["machine_import"].clone()
}

#[laravel::test(app = create)]
async fn a_machine_log_becomes_punches_once(app: Application) {
    app.travel_to(at(MONDAY, "17:30"));
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    pin(&app, &office, office.andi_id, "0012").await;
    let log = "PIN;Waktu;Status\n0012;2026-12-14 17:05;pulang\n0012;2026-12-14 07:55:10;masuk\n\
        9999;2026-12-14 08:00;masuk\n0012;besok;masuk\n";

    let first = import(&app, &office, log).await;

    assert_eq!((&first["accepted"], &first["duplicate"]), (&json!(2), &json!(0)));
    let lines: Vec<&Value> = first["rejected"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| &one["line"])
        .collect();
    assert_eq!(lines, [&json!(4), &json!(5)]);
    let again = import(&app, &office, log).await;
    assert_eq!((&again["accepted"], &again["duplicate"]), (&json!(0), &json!(2)));
    let kept = punches().await;
    assert_eq!(kept.len(), 2);
    assert!(
        kept.iter()
            .all(|one| one.source == Source::Machine && one.review == Review::None)
    );
    let session = &today(&app, &office.andi).await[0];
    assert_eq!(
        (&session["clock_in"], &session["clock_out"]),
        (&json!("07:55"), &json!("17:05"))
    );
    assert_eq!(session["status"], "present");
}

#[laravel::test(app = create)]
async fn a_pin_is_one_persons_and_only_those_who_set_up_attendance_touch_it(app: Application) {
    app.travel_to(at(MONDAY, "07:00"));
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    let dewi = super::common::employee("E-2", "Dewi").await.id;
    pin(&app, &office, office.andi_id, "12").await;

    office
        .hr
        .put(
            &app,
            &format!("/attendance/machine-pins/{dewi}"),
            json!({ "pin": "12" }),
        )
        .await
        .assert_redirect_back_with_errors(&["pin"]);
    office
        .andi
        .put(
            &app,
            &format!("/attendance/machine-pins/{dewi}"),
            json!({ "pin": "13" }),
        )
        .await
        .assert_forbidden();
    pin(&app, &office, office.andi_id, "").await;
    pin(&app, &office, dewi, "12").await;

    let pins = prop(&app, &office, "machine_pins").await;
    assert_eq!(pins.as_array().unwrap().len(), 1);
    assert_eq!((&pins[0]["employee_id"], &pins[0]["pin"]), (&json!(dewi), &json!("12")));
}

#[laravel::test(app = create)]
async fn an_adapter_is_believed_only_when_it_signs_with_the_machines_secret(app: Application) {
    app.travel_to(at(MONDAY, "07:58"));
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    pin(&app, &office, office.andi_id, "12").await;
    let registered = office
        .hr
        .post(
            &app,
            "/attendance/machines",
            json!({ "name": "Pintu depan", "site_id": office.site }),
        )
        .follow_redirects()
        .await;
    let secret = registered.assert_ok().assert_inertia().page().flash["machine_secret"].clone();
    let (id, secret) = (
        secret["id"].as_u64().unwrap(),
        secret["secret"].as_str().unwrap().to_owned(),
    );

    let tenant = tenant_id("maju-jaya");
    let body = json!({ "tenant": tenant, "punches": [{ "pin": "12", "at": "2026-12-14T07:55:00+07:00",
        "direction": "in" }] })
    .to_string();
    let now = laravel::now().timestamp().as_second();
    let send = async |secret: &str, time: i64| {
        app.post(format!("/api/v1/hrms/attendance/machines/{id}/punches"))
            .header("content-type", "application/json")
            .header("x-hrms-timestamp", time.to_string())
            .header(
                "x-hrms-signature",
                hmac_hex(secret, format!("{time}.{body}").as_bytes()),
            )
            .body(body.clone())
            .await
    };

    send("salah", now).await.assert_status(401);
    send(&secret, now - 600).await.assert_status(401);
    assert!(punches().await.is_empty());
    let answer = send(&secret, now).await;
    answer.assert_ok();
    assert_eq!(answer.json()["accepted"], 1);
    assert_eq!(punches().await.len(), 1);
    assert!(prop(&app, &office, "machines").await[0]["last_seen"].is_string());
    assert!(prop(&app, &office, "machines").await[0].get("secret").is_none());
}
