//! Machines that send on their own: who is heard, what is taken, and what they are told.

use attendance_connector::Tap;
use attendance_connector::config::Config;
use attendance_connector::send::{self, Answer};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::clock_tests::{Office, morning, office, punches, roster_today};
use super::common::{MONDAY, at};
use crate::domains::attendance::{Direction, Review};
use crate::shared::notifications::InAppNotification;
use crate::testing::fixtures::{create, in_tenant, platform, tenant_id};

const SETUP: &str = "/attendance/setup";
const SN: &str = "CQZ7224460242";

async fn machines(app: &Application, office: &Office) -> Value {
    office
        .hr
        .get(app, SETUP)
        .await
        .assert_ok()
        .assert_inertia()
        .prop("machines")
        .cloned()
        .unwrap_or_default()
}

/// Andi with PIN 12, and a machine at the site that sends on its own.
async fn set_up(app: &Application, extra: Value) -> (Office, sso_sas::testing::FakePlatform, u64) {
    let platform = platform();
    let fake = platform.serve();
    let office = office(app, &platform, false).await;
    office
        .hr
        .put(
            app,
            &format!("/attendance/machine-pins/{}", office.andi_id),
            json!({ "pin": "12" }),
        )
        .await
        .assert_redirect_back_without_errors();
    let mut body = json!({ "name": "Pintu depan", "site_id": office.site, "serial_number": SN });
    for (name, value) in extra.as_object().into_iter().flatten() {
        body[name] = value.clone();
    }
    office
        .hr
        .post(app, "/attendance/machines", body)
        .await
        .assert_redirect_to(SETUP)
        .assert_valid(&[]);
    let id = machines(app, &office).await[0]["id"].as_u64().unwrap();
    drop(fake);

    (office, platform, id)
}

async fn greet(app: &Application) -> String {
    let answer = app
        .get(format!("/iclock/cdata?SN={SN}&options=all&pushver=2.4.1"))
        .await;
    answer.assert_ok();

    answer.text()
}

async fn send(app: &Application, table: &str, stamp: u64, log: &str) -> String {
    let answer = app
        .post(format!("/iclock/cdata?SN={SN}&table={table}&Stamp={stamp}"))
        .header("content-type", "text/plain")
        .body(log.to_owned())
        .await;
    answer.assert_ok();

    answer.text()
}

async fn poll(app: &Application) -> String {
    let answer = app.get(format!("/iclock/getrequest?SN={SN}")).await;
    answer.assert_ok();

    answer.text()
}

async fn kept() -> Vec<(Direction, Review)> {
    let mut all = punches().await;
    all.sort_by_key(|one| one.received_at);

    all.into_iter().map(|one| (one.direction, one.review)).collect()
}

async fn notices() -> usize {
    in_tenant("maju-jaya", async || {
        InAppNotification::query()
            .get()
            .await
            .unwrap()
            .into_iter()
            .filter(|one| one.key.starts_with("attendance:punch:") && one.read_at.is_none())
            .count()
    })
    .await
}

#[laravel::test(app = create)]
async fn a_machine_that_pushes_its_log_makes_a_day_once(app: Application) {
    app.travel_to(at(MONDAY, "17:30"));
    let (office, platform, _) = set_up(&app, json!({})).await;
    let _fake = platform.serve();
    roster_today(&app, &office, morning()).await;

    let greeting = greet(&app).await;

    assert!(greeting.starts_with(&format!("GET OPTION FROM: {SN}\n")), "{greeting}");
    for line in [
        "ATTLOGStamp=None",
        "TimeZone=7",
        "Realtime=1",
        "TransFlag=TransData AttLog",
    ] {
        assert!(greeting.lines().any(|one| one == line), "{line} in {greeting}");
    }

    // Nobody pressed a status key, so every tap says 0: the direction comes from the time.
    let log = "12\t2026-12-14 07:55:10\t0\t1\t0\t0\n12\t2026-12-14 17:05:00\t0\t1\t0\t0\n";
    assert_eq!(send(&app, "ATTLOG", 4711, log).await, "OK: 2");
    assert_eq!(send(&app, "ATTLOG", 4711, log).await, "OK: 2");

    assert_eq!(
        kept().await,
        [(Direction::In, Review::None), (Direction::Out, Review::None)]
    );
    assert!(greet(&app).await.contains("\nATTLOGStamp=4711\n"));
    assert!(machines(&app, &office).await[0]["last_seen"].is_string());
}

#[laravel::test(app = create)]
async fn the_status_keys_are_believed_only_where_they_are_used(app: Application) {
    app.travel_to(at(MONDAY, "17:30"));
    let (office, platform, _) = set_up(&app, json!({ "reads_status": true })).await;
    let _fake = platform.serve();
    roster_today(&app, &office, morning()).await;
    // Out and back for lunch are no departure.
    let log = "12\t2026-12-14 07:55:00\t0\t1\n12\t2026-12-14 12:00:00\t2\t1\n\
        12\t2026-12-14 13:00:00\t3\t1\n12\t2026-12-14 17:05:00\t1\t1\n";

    assert_eq!(send(&app, "ATTLOG", 1, log).await, "OK: 4");

    assert_eq!(
        kept().await,
        [(Direction::In, Review::None), (Direction::Out, Review::None)]
    );
}

#[laravel::test(app = create)]
async fn only_a_registered_machine_calling_from_its_network_is_heard(app: Application) {
    app.travel_to(at(MONDAY, "17:30"));
    let (office, platform, id) = set_up(&app, json!({ "allowed_networks": "203.0.113.0/24, 198.51.100.7" })).await;
    let _fake = platform.serve();
    let log = "12\t2026-12-14 07:55:00\t0\t1\n";
    let from = async |ip: [u8; 4], serial: &str| {
        app.post(format!("/iclock/cdata?SN={serial}&table=ATTLOG"))
            .with_ip(ip)
            .header("content-type", "text/plain")
            .body(log.to_owned())
            .await
    };

    from([192, 0, 2, 1], SN).await.assert_forbidden();
    from([203, 0, 113, 9], "SOMEONE-ELSES").await.assert_forbidden();
    from([203, 0, 113, 9], "../etc").await.assert_forbidden();
    assert!(punches().await.is_empty());
    from([198, 51, 100, 7], SN).await.assert_ok();
    assert_eq!(punches().await.len(), 1);

    office
        .hr
        .delete(&app, &format!("/attendance/machines/{id}"))
        .await
        .assert_redirect_to(SETUP)
        .assert_valid(&[]);
    from([198, 51, 100, 7], SN).await.assert_forbidden();
}

#[laravel::test(app = create)]
async fn a_serial_number_belongs_to_one_machine(app: Application) {
    app.travel_to(at(MONDAY, "07:00"));
    let (office, platform, id) = set_up(&app, json!({})).await;
    let _fake = platform.serve();
    let add = async |body: Value| office.hr.post(&app, "/attendance/machines", body).await;

    add(json!({ "name": "Belakang", "site_id": office.site, "serial_number": SN }))
        .await
        .assert_redirect_back_with_errors(&["serial_number"]);
    add(json!({ "name": "Belakang", "site_id": office.site, "serial_number": "ada spasi" }))
        .await
        .assert_redirect_back_with_errors(&["serial_number"]);
    add(
        json!({ "name": "Belakang", "site_id": office.site, "serial_number": "AB1234",
        "allowed_networks": "10.0.0.0/8, kantor" }),
    )
    .await
    .assert_redirect_back_with_errors(&["allowed_networks"]);
    assert_eq!(machines(&app, &office).await.as_array().unwrap().len(), 1);

    // Retired, its serial is free again.
    office
        .hr
        .delete(&app, &format!("/attendance/machines/{id}"))
        .await
        .assert_redirect_to(SETUP)
        .assert_valid(&[]);
    add(json!({ "name": "Belakang", "site_id": office.site, "serial_number": SN }))
        .await
        .assert_redirect_to(SETUP)
        .assert_valid(&[]);
    assert!(greet(&app).await.starts_with("GET OPTION FROM"));
}

#[laravel::test(app = create)]
async fn a_machines_settings_can_be_changed(app: Application) {
    app.travel_to(at(MONDAY, "07:00"));
    let (office, platform, id) = set_up(&app, json!({})).await;
    let _fake = platform.serve();

    office
        .hr
        .put(
            &app,
            &format!("/attendance/machines/{id}"),
            json!({ "serial_number": "BARU-0001", "allowed_networks": "10.0.0.0/8", "reads_status": true }),
        )
        .await
        .assert_redirect_to(SETUP)
        .assert_valid(&[]);

    let now = &machines(&app, &office).await[0];
    assert_eq!(
        (&now["serial_number"], &now["allowed_networks"], &now["reads_status"]),
        (&json!("BARU-0001"), &json!("10.0.0.0/8"), &json!(true))
    );
    app.get(format!("/iclock/getrequest?SN={SN}"))
        .with_ip([10, 1, 1, 1])
        .await
        .assert_forbidden();
    app.get("/iclock/getrequest?SN=BARU-0001")
        .with_ip([10, 1, 1, 1])
        .await
        .assert_ok();
    office
        .andi
        .put(
            &app,
            &format!("/attendance/machines/{id}"),
            json!({ "serial_number": SN }),
        )
        .await
        .assert_forbidden();
}

#[laravel::test(app = create)]
async fn what_is_not_a_punch_is_thrown_away(app: Application) {
    app.travel_to(at(MONDAY, "17:30"));
    let (_, platform, _) = set_up(&app, json!({})).await;
    let _fake = platform.serve();

    assert_eq!(
        send(&app, "OPERLOG", 9, "USER PIN=12\tName=Andi\nFP PIN=12\tTMP=abc\n").await,
        "OK"
    );
    assert_eq!(send(&app, "BIODATA", 9, "\u{1}\u{2}").await, "OK");

    assert!(punches().await.is_empty());
    app.post(format!("/iclock/devicecmd?SN={SN}"))
        .header("content-type", "text/plain")
        .body("ID=2&Return=0&CMD=SET OPTIONS\n".to_owned())
        .await
        .assert_ok();
}

#[laravel::test(app = create)]
async fn a_pin_nobody_has_is_shown_and_its_log_can_be_asked_for_again(app: Application) {
    app.travel_to(at(MONDAY, "17:30"));
    let (office, platform, id) = set_up(&app, json!({})).await;
    let _fake = platform.serve();
    roster_today(&app, &office, morning()).await;

    assert_eq!(
        send(
            &app,
            "ATTLOG",
            55,
            "77\t2026-12-14 07:55:00\t0\t1\n77\t2026-12-14 17:00:00\t0\t1\n"
        )
        .await,
        "OK: 2"
    );
    assert_eq!(machines(&app, &office).await[0]["unknown_pins"], json!(["77"]));

    office
        .hr
        .put(
            &app,
            &format!("/attendance/machine-pins/{}", office.andi_id),
            json!({ "pin": "77" }),
        )
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(machines(&app, &office).await[0]["unknown_pins"], json!([]));
    office
        .hr
        .post(&app, &format!("/attendance/machines/{id}/resend"), json!({}))
        .await
        .assert_redirect_to(SETUP)
        .assert_valid(&[]);

    assert!(poll(&app).await.contains("C:1:CHECK\n"));
    assert!(greet(&app).await.contains("\nATTLOGStamp=None\n"));
    assert!(!poll(&app).await.contains("CHECK"));
}

#[laravel::test(app = create)]
async fn the_machines_clock_is_set_once_a_day(app: Application) {
    app.travel_to(at(MONDAY, "08:00"));
    let (_, platform, _) = set_up(&app, json!({})).await;
    let _fake = platform.serve();

    // 2026-12-14 08:00:00 in the machine's own counting.
    let seconds = ((26 * 12 * 31 + 11 * 31 + 13) * 24 * 60 * 60) + 8 * 3600;
    assert_eq!(poll(&app).await, format!("C:2:SET OPTIONS DateTime={seconds}\n"));
    assert_eq!(poll(&app).await, "OK");

    app.travel_to(at("2026-12-15", "08:01"));
    assert!(poll(&app).await.starts_with("C:2:SET OPTIONS DateTime="));
}

#[laravel::test(app = create)]
async fn nobody_is_asked_about_an_arrival_while_its_departure_may_still_come(app: Application) {
    app.travel_to(at(MONDAY, "08:00"));
    let (_, platform, _) = set_up(&app, json!({})).await;
    let _fake = platform.serve();

    send(&app, "ATTLOG", 1, "12\t2026-12-14 07:55:00\t0\t1\n").await;
    app.command("attendance:chase").await.assert_successful();

    assert_eq!(kept().await, [(Direction::In, Review::Pending)]);
    assert_eq!(notices().await, 0);

    app.travel_to(at("2026-12-15", "09:00"));
    app.command("attendance:chase").await.assert_successful();
    assert_eq!(notices().await, 1);
}

#[laravel::test(app = create)]
async fn a_machine_that_calls_too_often_is_told_to_wait(app: Application) {
    app.travel_to(at(MONDAY, "08:00"));

    for _ in 0..240 {
        app.get("/iclock/getrequest?SN=UNKNOWN1").await.assert_forbidden();
    }

    app.get("/iclock/getrequest?SN=UNKNOWN1").await.assert_status(429);
    app.get("/iclock/getrequest?SN=UNKNOWN2").await.assert_forbidden();
}

#[laravel::test(app = create)]
async fn what_the_connector_signs_is_what_the_application_takes(app: Application) {
    app.travel_to(at(MONDAY, "17:30"));
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    office
        .hr
        .put(
            &app,
            &format!("/attendance/machine-pins/{}", office.andi_id),
            json!({ "pin": "12" }),
        )
        .await
        .assert_redirect_back_without_errors();
    let registered = office
        .hr
        .post(
            &app,
            "/attendance/machines",
            json!({ "name": "Program penghubung", "site_id": office.site }),
        )
        .follow_redirects()
        .await;
    let secret = registered.assert_ok().assert_inertia().page().flash["machine_secret"].clone();
    let config = Config::parse(&format!(
        "server = \"https://hrms.example\"\ntenant = \"{}\"\nmachine_id = {}\nsecret = \"{}\"\n\
         [source]\ntype = \"folder\"\npath = \"/nowhere\"\n",
        tenant_id("maju-jaya"),
        secret["id"],
        secret["secret"].as_str().unwrap()
    ))
    .unwrap();
    let tap = |time: &str, direction: &str| Tap {
        pin: "12".to_owned(),
        at: format!("{MONDAY}T{time}:00+07:00"),
        direction: direction.to_owned(),
    };
    let now = laravel::now().timestamp().as_second();
    let signed = send::sign(&config, &[tap("07:55", ""), tap("17:05", "out")], now).unwrap();

    let answer = app
        .post(signed.path)
        .header("content-type", "application/json")
        .header("x-hrms-timestamp", signed.timestamp)
        .header("x-hrms-signature", signed.signature)
        .body(signed.body)
        .await;

    answer.assert_ok();
    let read: Answer = serde_json::from_value(answer.json()).unwrap();
    assert_eq!((read.accepted, read.rejected.len()), (2, 0));
    assert_eq!(
        kept().await,
        [(Direction::In, Review::None), (Direction::Out, Review::None)]
    );
}
