//! Clocking in and out from the browser.

use laravel::http::client::Attachment;
use laravel::storage::{self, FakeDisk};
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::common::{HR, MONDAY, Person, SELF, at, employee, entries, events, link};
use super::roster_tests::shift;
use crate::domains::attendance::Review;
use crate::domains::attendance::infrastructure::records::Punch;
use crate::testing::fixtures::{self as common, create, platform};

pub const OFFICE: (f64, f64) = (-6.175392, 106.827153);
/// About 2.2 km from the office.
pub const ELSEWHERE: (f64, f64) = (-6.194957, 106.823030);
pub const PHOTO: &[u8] = b"\xFF\xD8\xFF\xE0\x00\x10JFIF\x00\x01\x01\x00\x00\x01\x00\x01\x00\x00\xFF\xD9";

/// An office, a morning shift, and Andi linked to an account, assigned and rostered this week.
pub struct Office {
    pub hr: Person,
    pub andi: Person,
    pub andi_id: u64,
    pub site: u64,
}

pub async fn office(app: &Application, platform: &sso_sas::testing::FakePlatform, flexible: bool) -> Office {
    let hr = Person::with(app, platform, "sub-sari", &HR).await;
    let andi = Person::with(app, platform, "sub-budi", &SELF).await;
    let record = employee("E-1", "Andi").await;
    link(record.id, "sub-budi").await;
    let site = site(app, &hr).await;
    let assignment = json!({ "employee_ids": [record.id], "site_id": site, "flexible": flexible,
        "starts_on": "2026-12-01" });
    hr.post(app, "/attendance/site-assignments", assignment)
        .await
        .assert_redirect();

    Office {
        hr,
        andi,
        andi_id: record.id,
        site,
    }
}

async fn site(app: &Application, hr: &Person) -> u64 {
    let body = json!({ "name": "Kantor Pusat", "latitude": OFFICE.0, "longitude": OFFICE.1,
        "radius_m": 100, "zone": "wib" });
    hr.post(app, "/attendance/sites", body).await.assert_redirect();

    let page = hr.get(app, "/attendance/setup").await;
    page.assert_ok()
        .assert_inertia()
        .prop("sites")
        .and_then(Value::as_array)
        .and_then(|sites| sites[0]["id"].as_u64())
        .unwrap()
}

pub async fn roster_today(app: &Application, office: &Office, body: Value) -> u64 {
    let id = shift(app, &office.hr, body).await;
    let day = json!({ "employee_ids": [office.andi_id], "from": MONDAY, "to": MONDAY, "weekdays": [1],
        "shift": id.to_string() });
    office.hr.post(app, "/attendance/roster", day).await.assert_redirect();

    id
}

pub fn morning() -> Value {
    json!({ "code": "PAGI", "name": "Pagi", "starts": "08:00", "ends": "17:00",
        "break_minutes": 60, "tolerance_minutes": 10 })
}

pub fn here(point: (f64, f64), key: &str) -> Value {
    json!({ "latitude": point.0, "longitude": point.1, "accuracy": 12, "client_key": key })
}

pub fn send(app: &Application, who: &Person, direction: &str, body: Value) -> TestRequest {
    who.upload(
        app,
        &format!("/attendance/clock-{direction}"),
        body,
        "selfie",
        Attachment::from_data(PHOTO.to_vec(), "selfie.jpg"),
    )
}

pub async fn punches() -> Vec<Punch> {
    common::in_tenant("maju-jaya", async || {
        Punch::query().order_by(Punch::id.asc()).get().await.unwrap()
    })
    .await
}

pub async fn prop(app: &Application, who: &Person, name: &str) -> Value {
    who.get(app, "/attendance")
        .await
        .assert_ok()
        .assert_inertia()
        .prop(name)
        .cloned()
        .unwrap_or_default()
}

pub async fn today(app: &Application, who: &Person) -> Vec<Value> {
    prop(app, who, "today").await.as_array().cloned().unwrap()
}

fn selfies() -> FakeDisk {
    storage::fake("local").unwrap()
}

#[laravel::test(app = create)]
async fn clocking_in_on_time_at_the_site_is_present(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = selfies();
    let platform = platform();
    let _fake = platform.serve();
    let mut office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    assert_eq!(prop(&app, &office.andi, "next").await, "in");

    send(&app, &office.andi, "in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_without_errors();

    let sessions = today(&app, &office.andi).await;
    assert_eq!(sessions[0]["clock_in"], "07:55");
    assert_eq!(sessions[0]["status"], "working");
    assert_eq!(prop(&app, &office.andi, "next").await, "out");

    app.travel_to(at(MONDAY, "17:05"));
    office.andi.again(&app, &platform).await;
    send(&app, &office.andi, "out", here(OFFICE, "k2"))
        .await
        .assert_redirect_back_without_errors();

    let sessions = today(&app, &office.andi).await;
    assert_eq!(sessions[0]["clock_out"], "17:05");
    assert_eq!(sessions[0]["status"], "present");
    assert_eq!(sessions[0]["late_minutes"], 0);
    assert_eq!(events("hrms.attendance.clocked_in.v1").await.len(), 1);
    assert_eq!(events("hrms.attendance.clocked_out.v1").await.len(), 1);
    assert_eq!(entries("attendance.clocked_in").await.len(), 1);
}

#[laravel::test(app = create)]
async fn late_minutes_count_from_the_start_once_past_tolerance(app: Application) {
    app.travel_to(at(MONDAY, "08:11"));
    let _disk = selfies();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;

    send(&app, &office.andi, "in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(today(&app, &office.andi).await[0]["late_minutes"], 11);
}

#[laravel::test(app = create)]
async fn outside_the_radius_is_refused_with_the_distance(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = selfies();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;

    send(&app, &office.andi, "in", here(ELSEWHERE, "k1"))
        .await
        .assert_redirect_back_with_errors(&["reason"]);

    let message = prop(&app, &office.andi, "errors").await["reason"].to_string();
    assert!(message.contains("Kantor Pusat"), "{message}");
    assert!(message.contains("radius 100 m"), "{message}");
    assert!(punches().await.is_empty());
}

#[laravel::test(app = create)]
async fn outside_the_radius_with_a_reason_waits_for_review(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = selfies();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    let mut body = here(ELSEWHERE, "k1");
    body["reason"] = json!("Menemui pelanggan");

    send(&app, &office.andi, "in", body)
        .await
        .assert_redirect_back_without_errors();

    let punch = &punches().await[0];
    assert!(punch.outside);
    assert!((2_000..2_400).contains(&punch.distance_m));
    assert_eq!(punch.reason.as_deref(), Some("Menemui pelanggan"));
    assert_eq!(today(&app, &office.andi).await[0]["status"], "in_review");
    assert_eq!(events("hrms.attendance.exception.v1").await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_flexible_assignment_accepts_anywhere(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = selfies();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, true).await;
    roster_today(&app, &office, morning()).await;

    send(&app, &office.andi, "in", here(ELSEWHERE, "k1"))
        .await
        .assert_redirect_back_without_errors();

    let punch = &punches().await[0];
    assert!(!punch.outside);
    assert_eq!(punch.site_id, office.site);
    assert_eq!(today(&app, &office.andi).await[0]["status"], "working");
}

#[laravel::test(app = create)]
async fn the_same_send_twice_is_one_punch(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = selfies();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;

    for _ in 0..2 {
        send(&app, &office.andi, "in", here(OFFICE, "k1"))
            .await
            .assert_redirect_back_without_errors();
    }

    assert_eq!(punches().await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_second_clock_in_before_leaving_is_refused(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = selfies();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    send(&app, &office.andi, "out", here(OFFICE, "k0"))
        .await
        .assert_redirect_back_with_errors(&["punch"]);
    send(&app, &office.andi, "in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_without_errors();

    send(&app, &office.andi, "in", here(OFFICE, "k2"))
        .await
        .assert_redirect_back_with_errors(&["punch"]);

    assert_eq!(punches().await.len(), 1);
}

#[laravel::test(app = create)]
async fn clocking_in_long_before_the_shift_is_refused(app: Application) {
    app.travel_to(at(MONDAY, "05:00"));
    let _disk = selfies();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;

    send(&app, &office.andi, "in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_with_errors(&["punch"]);

    assert!(punches().await.is_empty());
}

#[laravel::test(app = create)]
async fn a_night_shift_is_one_session(app: Application) {
    app.travel_to(at(MONDAY, "21:55"));
    let _disk = selfies();
    let platform = platform();
    let _fake = platform.serve();
    let mut office = office(&app, &platform, false).await;
    let night = json!({ "code": "MALAM", "name": "Malam", "starts": "22:00", "ends": "06:00",
        "break_minutes": 60, "tolerance_minutes": 10 });
    roster_today(&app, &office, night).await;
    send(&app, &office.andi, "in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_without_errors();

    app.travel_to(at("2026-12-15", "06:05"));
    office.andi.again(&app, &platform).await;
    send(&app, &office.andi, "out", here(OFFICE, "k2"))
        .await
        .assert_redirect_back_without_errors();

    let history = prop(&app, &office.andi, "history").await;
    let sessions = history.as_array().unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0]["date"], MONDAY);
    assert_eq!(sessions[0]["clock_in"], "21:55");
    assert_eq!(sessions[0]["clock_out"], "06:05");
    assert_eq!(sessions[0]["status"], "present");
}

#[laravel::test(app = create)]
async fn without_a_shift_it_is_kept_and_flagged(app: Application) {
    // 06:30 in Jakarta is still the day before in UTC.
    app.travel_to(at(MONDAY, "06:30"));
    let _disk = selfies();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    let mut body = here(OFFICE, "k1");
    body["accuracy"] = json!(250);

    send(&app, &office.andi, "in", body)
        .await
        .assert_redirect_back_without_errors();

    let punch = &punches().await[0];
    assert!(punch.unscheduled);
    assert!(punch.low_accuracy);
    assert_eq!(punch.work_date.to_string(), MONDAY);
    let sessions = today(&app, &office.andi).await;
    assert_eq!(sessions[0]["status"], "in_review");
    assert_eq!(sessions[0]["shift"], Value::Null);
}

#[laravel::test(app = create)]
async fn without_a_linked_record_or_a_site_it_is_refused_plainly(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = selfies();
    let platform = platform();
    let _fake = platform.serve();
    let andi = Person::with(&app, &platform, "sub-budi", &SELF).await;

    send(&app, &andi, "in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_with_errors(&["punch"]);
    assert_eq!(prop(&app, &andi, "linked").await, false);

    link(employee("E-1", "Andi").await.id, "sub-budi").await;
    send(&app, &andi, "in", here(OFFICE, "k2"))
        .await
        .assert_redirect_back_with_errors(&["punch"]);
    let message = prop(&app, &andi, "errors").await["punch"].to_string();
    assert!(message.contains("lokasi"), "{message}");
    assert!(punches().await.is_empty());
}

#[laravel::test(app = create)]
async fn clocking_out_early_says_how_early(app: Application) {
    app.travel_to(at(MONDAY, "08:00"));
    let _disk = selfies();
    let platform = platform();
    let _fake = platform.serve();
    let mut office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    send(&app, &office.andi, "in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_without_errors();

    app.travel_to(at(MONDAY, "16:00"));
    office.andi.again(&app, &platform).await;
    send(&app, &office.andi, "out", here(OFFICE, "k2"))
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(today(&app, &office.andi).await[0]["early_minutes"], 60);
}

#[laravel::test(app = create)]
async fn a_selfie_is_required_and_kept_sealed(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let disk = selfies();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;

    office
        .andi
        .post(&app, "/attendance/clock-in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_with_errors(&["selfie"]);
    send(&app, &office.andi, "in", here(OFFICE, "k2"))
        .await
        .assert_redirect_back_without_errors();

    let path = punches().await[0].selfie_path.clone().unwrap();
    disk.assert_exists(&path).await;
    let stored = storage::disk("local").unwrap().get(&path).await.unwrap();
    assert!(!stored.windows(4).any(|window| window == b"JFIF"));
}

#[laravel::test(app = create)]
async fn someone_taken_off_their_site_during_the_day_can_still_clock_out(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = selfies();
    let platform = platform();
    let _fake = platform.serve();
    let mut office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    send(&app, &office.andi, "in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_without_errors();
    let assignment = office
        .hr
        .get(&app, "/attendance/setup")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("assignments")
        .and_then(|all| all[0]["id"].as_u64())
        .unwrap();
    office
        .hr
        .delete(&app, &format!("/attendance/site-assignments/{assignment}"))
        .await
        .assert_redirect();
    app.travel_to(at(MONDAY, "17:05"));
    office.andi.again(&app, &platform).await;

    assert_eq!(prop(&app, &office.andi, "places").await[0]["name"], "Kantor Pusat");
    send(&app, &office.andi, "out", here(OFFICE, "k2"))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(punches().await.len(), 2);

    // Coming in again there is what the assignment no longer allows.
    send(&app, &office.andi, "in", here(OFFICE, "k3"))
        .await
        .assert_redirect_back_with_errors(&["punch"]);
}

#[laravel::test(app = create)]
async fn a_doubtful_place_waits_for_review(app: Application) {
    app.travel_to(at(MONDAY, "08:00"));
    let _disk = selfies();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    let mut body = here(OFFICE, "k1");
    body["accuracy"] = json!(250);

    send(&app, &office.andi, "in", body)
        .await
        .assert_redirect_back_without_errors();

    let punch = &punches().await[0];
    assert!(!punch.unscheduled && !punch.outside);
    assert_eq!(punch.review, Review::Pending);
    assert_eq!(today(&app, &office.andi).await[0]["status"], "in_review");
}
