//! Bringing in machine logs: spreadsheets, a company's own columns, and taps that do not say
//! whether someone arrived or left.

use laravel::http::client::Attachment;
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use rust_xlsxwriter::{Format, Workbook};
use serde_json::{Value, json};

use super::clock_tests::{Office, morning, office, punches, roster_today, today};
use super::common::{MONDAY, at};
use crate::domains::attendance::{Direction, Review};
use crate::shared::events::hmac_hex;
use crate::shared::notifications::InAppNotification;
use crate::testing::fixtures::{create, in_tenant, platform, tenant_id};

const SETUP: &str = "/attendance/setup";
const LOGS: &str = "/attendance/machine-logs";

async fn pin(app: &Application, office: &Office, pin: &str) {
    office
        .hr
        .put(
            app,
            &format!("/attendance/machine-pins/{}", office.andi_id),
            json!({ "pin": pin }),
        )
        .await
        .assert_redirect_back_without_errors();
}

async fn upload(app: &Application, office: &Office, name: &str, bytes: Vec<u8>, mut fields: Value) -> Value {
    fields["site_id"] = json!(office.site);
    let page = office
        .hr
        .upload(app, LOGS, fields, "file", Attachment::from_data(bytes, name))
        .follow_redirects()
        .await;

    page.assert_ok().assert_inertia().page().flash["machine_import"].clone()
}

async fn text(app: &Application, office: &Office, log: &str) -> Value {
    upload(app, office, "log.csv", log.as_bytes().to_vec(), json!({})).await
}

fn counts(answer: &Value) -> (u64, u64, u64, usize) {
    let number = |name: &str| answer[name].as_u64().unwrap();

    (
        number("accepted"),
        number("duplicate"),
        number("ignored"),
        answer["rejected"].as_array().unwrap().len(),
    )
}

/// Arriving or leaving, and whether it waits, in the order of the clock.
async fn kept() -> Vec<(Direction, Review)> {
    let mut rows = punches().await;
    rows.sort_by_key(|one| one.received_at);

    rows.into_iter().map(|one| (one.direction, one.review)).collect()
}

async fn set_up(app: &Application, machine_pin: &str) -> (Office, sso_sas::testing::FakePlatform) {
    let platform = platform();
    let office = {
        let _fake = platform.serve();
        let office = office(app, &platform, false).await;
        pin(app, &office, machine_pin).await;
        office
    };

    (office, platform)
}

#[laravel::test(app = create)]
async fn shuffled_taps_that_all_say_masuk_become_one_day_worked(app: Application) {
    app.travel_to(at(MONDAY, "17:30"));
    let (office, platform) = set_up(&app, "12").await;
    let _fake = platform.serve();
    roster_today(&app, &office, morning()).await;

    let answer = text(
        &app,
        &office,
        "12;2026-12-14 17:05;masuk\n12;2026-12-14 07:56;masuk\n12;2026-12-14 12:00;masuk\n12;2026-12-14 07:55;masuk\n",
    )
    .await;

    assert_eq!(counts(&answer), (3, 0, 1, 0));
    assert_eq!(
        kept().await,
        [
            (Direction::In, Review::None),
            (Direction::Out, Review::None),
            (Direction::Out, Review::None)
        ]
    );
    let session = &today(&app, &office.andi).await[0];
    assert_eq!(
        (&session["clock_in"], &session["clock_out"], &session["status"]),
        (&json!("07:55"), &json!("17:05"), &json!("present"))
    );
}

#[laravel::test(app = create)]
async fn a_night_shift_is_paired_across_midnight(app: Application) {
    app.travel_to(at("2026-12-15", "07:00"));
    let (office, platform) = set_up(&app, "12").await;
    let _fake = platform.serve();
    let night = json!({ "code": "MALAM", "name": "Malam", "starts": "22:00", "ends": "06:00",
        "break_minutes": 60, "tolerance_minutes": 10 });
    roster_today(&app, &office, night).await;

    let answer = text(&app, &office, "12;2026-12-15 06:05\n12;2026-12-14 21:55\n").await;

    assert_eq!(counts(&answer), (2, 0, 0, 0));
    assert_eq!(
        kept().await,
        [(Direction::In, Review::None), (Direction::Out, Review::None)]
    );
    assert!(punches().await.iter().all(|one| one.work_date == date(2026, 12, 14)));
}

#[laravel::test(app = create)]
async fn without_a_roster_only_a_tap_on_its_own_waits_to_be_looked_at(app: Application) {
    app.travel_to(at("2026-12-15", "18:00"));
    let (office, platform) = set_up(&app, "12").await;
    let _fake = platform.serve();

    let first = text(
        &app,
        &office,
        "12;2026-12-14 08:00\n12;2026-12-14 17:00\n12;2026-12-15 08:00\n",
    )
    .await;

    assert_eq!(counts(&first), (3, 0, 0, 0));
    assert_eq!(
        kept().await,
        [
            (Direction::In, Review::None),
            (Direction::Out, Review::None),
            (Direction::In, Review::Pending)
        ]
    );

    let second = text(&app, &office, "12;2026-12-15 17:00\n12;2026-12-15 08:00\n").await;

    assert_eq!(counts(&second), (1, 1, 0, 0));
    assert!(kept().await.iter().all(|(_, review)| *review == Review::None));
}

#[laravel::test(app = create)]
async fn a_companys_own_columns_are_mapped_once_and_used_again(app: Application) {
    app.travel_to(at(MONDAY, "17:30"));
    let (office, platform) = set_up(&app, "0012").await;
    let _fake = platform.serve();
    roster_today(&app, &office, morning()).await;
    let log = "Nama;No. ID;Tanggal;Jam;Status\nAndi;0012;14/12/2026;07.55;C/In\nAndi;0012;14/12/2026;17.05;C/Out\n";
    let mapping = json!({
        "header_row": true,
        "pin": "No. ID",
        "time": { "date": "Tanggal", "clock": "Jam", "order": "dmy" },
        "status": { "column": "Status", "in": ["C/In"], "out": ["C/Out"] },
    });

    let first = upload(
        &app,
        &office,
        "log.csv",
        log.as_bytes().to_vec(),
        json!({ "mapping": mapping.to_string(), "save_as": "Solution X100" }),
    )
    .await;

    assert_eq!(counts(&first), (2, 0, 0, 0));
    let page = office.hr.get(&app, SETUP).await;
    let profiles = page.assert_ok().assert_inertia().prop("log_profiles").cloned().unwrap();
    assert_eq!(profiles[0]["name"], "Solution X100");

    let again = upload(
        &app,
        &office,
        "log.csv",
        log.as_bytes().to_vec(),
        json!({ "profile_id": profiles[0]["id"] }),
    )
    .await;

    assert_eq!(counts(&again), (0, 2, 0, 0));
    office
        .hr
        .delete(&app, &format!("/attendance/machine-log-profiles/{}", profiles[0]["id"]))
        .await
        .assert_redirect();
    let page = office.hr.get(&app, SETUP).await;
    assert_eq!(
        page.assert_ok().assert_inertia().prop("log_profiles").cloned().unwrap(),
        json!([])
    );
}

#[laravel::test(app = create)]
async fn an_xlsx_log_keeps_its_times_and_finds_a_pin_excel_shortened(app: Application) {
    app.travel_to(at(MONDAY, "17:30"));
    let (office, platform) = set_up(&app, "0012").await;
    let _fake = platform.serve();
    roster_today(&app, &office, morning()).await;
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    let format = Format::new().set_num_format("dd/mm/yyyy hh:mm:ss");
    sheet.write_string(0, 0, "PIN").unwrap();
    sheet.write_string(0, 1, "Waktu").unwrap();
    for (row, (hour, minute)) in [(7, 55), (17, 5)].into_iter().enumerate() {
        let row = row as u32 + 1;
        let when = rust_xlsxwriter::ExcelDateTime::from_ymd(2026, 12, 14)
            .unwrap()
            .and_hms(hour, minute, 0)
            .unwrap();
        sheet.write_number(row, 0, 12).unwrap();
        sheet.write_datetime_with_format(row, 1, &when, &format).unwrap();
    }

    let answer = upload(&app, &office, "log.xlsx", book.save_to_buffer().unwrap(), json!({})).await;

    assert_eq!(counts(&answer), (2, 0, 0, 0));
    let session = &today(&app, &office.andi).await[0];
    assert_eq!(
        (&session["clock_in"], &session["clock_out"]),
        (&json!("07:55"), &json!("17:05"))
    );
}

#[laravel::test(app = create)]
async fn an_old_xls_log_is_read_too(app: Application) {
    app.travel_to(at(MONDAY, "17:30"));
    let (office, platform) = set_up(&app, "12").await;
    let _fake = platform.serve();
    roster_today(&app, &office, morning()).await;
    let bytes = include_bytes!("machine_log.xls").to_vec();

    let answer = upload(&app, &office, "log.xls", bytes, json!({})).await;

    assert_eq!(counts(&answer), (2, 0, 0, 0));
    assert_eq!(
        kept().await,
        [(Direction::In, Review::None), (Direction::Out, Review::None)]
    );
}

#[laravel::test(app = create)]
async fn a_file_is_previewed_and_a_mapping_that_does_not_fit_is_refused(app: Application) {
    app.travel_to(at(MONDAY, "17:30"));
    let (office, platform) = set_up(&app, "12").await;
    let _fake = platform.serve();
    let log = b"No. ID,Waktu\n12,2026-12-14 07:55\n".to_vec();

    let page = office
        .hr
        .upload(
            &app,
            "/attendance/machine-log-previews",
            json!({}),
            "file",
            Attachment::from_data(log.clone(), "log.csv"),
        )
        .follow_redirects()
        .await;

    let preview = page.assert_ok().assert_inertia().page().flash["machine_preview"].clone();
    assert_eq!(
        preview["rows"],
        json!([["No. ID", "Waktu"], ["12", "2026-12-14 07:55"]])
    );

    let mapping = json!({ "header_row": true, "pin": "NIK", "time": { "date": "Waktu", "order": "ymd" } });
    office
        .hr
        .upload(
            &app,
            LOGS,
            json!({ "site_id": office.site, "mapping": mapping.to_string() }),
            "file",
            Attachment::from_data(log, "log.csv"),
        )
        .await
        .assert_redirect_back_with_errors(&["mapping"]);
    assert!(punches().await.is_empty());
}

/// The notices about one punch that nobody has dealt with.
async fn unread(punch: u64) -> usize {
    in_tenant("maju-jaya", async || {
        InAppNotification::query()
            .filter(InAppNotification::key.eq(format!("attendance:punch:{punch}")))
            .get()
            .await
            .unwrap()
            .into_iter()
            .filter(|one| one.read_at.is_none())
            .count()
    })
    .await
}

#[laravel::test(app = create)]
async fn an_adapter_that_says_no_direction_releases_the_morning_tap_in_the_evening(app: Application) {
    app.travel_to(at(MONDAY, "08:00"));
    let (office, platform) = set_up(&app, "12").await;
    let _fake = platform.serve();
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
    let send = async |time: &str| {
        let body = json!({ "tenant": tenant_id("maju-jaya"),
            "punches": [{ "pin": "12", "at": format!("{MONDAY}T{time}:00+07:00") }] })
        .to_string();
        let now = laravel::now().timestamp().as_second();
        let answer = app
            .post(format!("/api/v1/hrms/attendance/machines/{id}/punches"))
            .header("content-type", "application/json")
            .header("x-hrms-timestamp", now.to_string())
            .header(
                "x-hrms-signature",
                hmac_hex(&secret, format!("{now}.{body}").as_bytes()),
            )
            .body(body.clone())
            .await;
        answer.assert_ok();
        assert_eq!(answer.json()["accepted"], 1);
    };

    send("07:55").await;
    let morning = punches().await;
    assert_eq!(morning[0].review, Review::Pending);
    // Its departure may still come, so nobody is asked yet.
    assert_eq!(unread(morning[0].id).await, 0);

    app.travel_to(at("2026-12-15", "09:00"));
    app.command("attendance:chase").await.assert_successful();
    assert!(unread(morning[0].id).await > 0);
    // The adapter was cut off, and delivers yesterday's departure late.
    send("17:04").await;

    assert_eq!(
        kept().await,
        [(Direction::In, Review::None), (Direction::Out, Review::None)]
    );
    assert_eq!(unread(morning[0].id).await, 0);
}
