//! A tablet shared by a site's people: the device and its token, who taps and how it is told, and
//! what a face adds to the punch.

use laravel::http::client::Attachment;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::ToSpan;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::api_tests::{TOKEN, token_of};
use super::clock_tests::{OFFICE, Office, PHOTO, here, morning, office, punches, roster_today, send};
use super::common::{HR, MONDAY, at, employee, entries};
use crate::domains::attendance::{Direction, FaceStatus, Review, Source};
use crate::shared::auth::User;
use crate::shared::auth::access;
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{self as common, create, platform, sign_in, tenant_id};

const KIOSKS: &str = "/attendance/kiosks";
const TAP: &str = "/api/v1/hrms/kiosk/punches";
const SELF: &str = "/api/v1/hrms/kiosk";
const CODE: &str = "/api/v1/hrms/attendance/kiosk-code";
const OFFICE_IP: [u8; 4] = [203, 0, 113, 10];
const HOME_IP: [u8; 4] = [192, 0, 2, 99];

pub fn stubbed() -> Application {
    common::configure(&FakePlatform::new())
        .with_env("BIOMETRIC_PROVIDER", "stub")
        .create()
}

/// What the camera sees, with a marker the stand-in reads as something else about the picture.
pub fn face(marker: &str) -> Vec<u8> {
    let mut bytes = PHOTO.to_vec();
    bytes.extend_from_slice(marker.as_bytes());

    bytes
}

pub struct Tablet {
    pub id: u64,
    pub token: String,
}

/// A kiosk at the office, with Andi's PIN set.
pub async fn tablet(app: &Application, office: &Office, policy: &str) -> Tablet {
    let page = office
        .hr
        .post(
            app,
            KIOSKS,
            json!({ "name": "Tablet lobi", "site_id": office.site, "face_policy": policy }),
        )
        .follow_redirects()
        .await;
    let flash = page.assert_ok().assert_inertia().page().flash["kiosk_token"].clone();

    Tablet {
        id: flash["id"].as_u64().expect("the kiosk's id"),
        token: flash["token"].as_str().expect("its token").to_owned(),
    }
}

pub async fn pin(app: &Application, office: &Office, employee: u64, pin: &str) {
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

pub fn tap(app: &Application, token: &str, key: &str, who: &[(&str, &str)], photo: Vec<u8>) -> TestRequest {
    let fields: Vec<(String, String)> = who.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();

    app.post(TAP)
        .token(token)
        .header("accept", "application/json")
        .header("idempotency-key", key)
        .attach("photo", Attachment::from_data(photo, "face.jpg"))
        .form(fields)
        .with_ip(OFFICE_IP)
}

pub fn json_of(response: &TestResponse) -> Value {
    serde_json::from_str(&response.text()).expect("a JSON answer")
}

/// An office with a rostered morning, Andi's PIN, and a kiosk that only keeps photos.
async fn lobby(app: &Application, platform: &FakePlatform, policy: &str) -> (Office, Tablet) {
    app.travel_to(at(MONDAY, "07:55"));
    let office = office(app, platform, false).await;
    roster_today(app, &office, morning()).await;
    pin(app, &office, office.andi_id, "4321").await;
    let tablet = tablet(app, &office, policy).await;

    (office, tablet)
}

#[laravel::test(app = create)]
async fn a_new_kiosk_shows_its_token_once_and_keeps_only_a_hash(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let (office, tablet) = lobby(&app, &platform, "photo").await;

    assert!(tablet.token.starts_with("hkd_"), "{}", tablet.token);
    let page = office.hr.get(&app, "/attendance/setup").await;
    let page = page.assert_ok().assert_inertia();
    let kiosks = page.prop("kiosks").cloned().unwrap();
    assert_eq!(kiosks[0]["name"], "Tablet lobi");
    assert_eq!(kiosks[0]["face_policy"], "photo");
    assert!(!kiosks.to_string().contains(&tablet.token));
    assert!(page.page().flash.get("kiosk_token").is_none());
    let audit = entries("attendance.kiosk_added").await;
    assert_eq!(audit.len(), 1);
    assert!(!audit[0].meta.0.to_string().contains(&tablet.token));

    app.get(SELF)
        .token(&tablet.token)
        .header("accept", "application/json")
        .await
        .assert_ok();
}

#[laravel::test(app = create)]
async fn only_whoever_keeps_attendance_sets_up_a_kiosk(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let (office, _) = lobby(&app, &platform, "photo").await;
    let body = json!({ "name": "Tablet kedua", "site_id": office.site });

    office.andi.post(&app, KIOSKS, body).await.assert_forbidden();
}

#[laravel::test(app = create)]
async fn a_token_that_is_wrong_missing_renewed_or_retired_gets_the_same_answer(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let (office, tablet) = lobby(&app, &platform, "photo").await;
    let call = |token: Option<&str>| {
        let request = app.get(SELF).header("accept", "application/json");
        match token {
            Some(token) => request.token(token),
            None => request,
        }
    };

    for token in [None, Some("hkd_nothing"), Some("an-access-token")] {
        let answer = call(token).await;
        answer.assert_status(401);
        assert_eq!(json_of(&answer)["error"]["code"], "unauthenticated");
    }

    // A new token replaces the old one at once.
    let page = office
        .hr
        .post(&app, &format!("{KIOSKS}/{}/token", tablet.id), json!({}))
        .follow_redirects()
        .await;
    let renewed = page.assert_inertia().page().flash["kiosk_token"]["token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(renewed, tablet.token);
    call(Some(&tablet.token)).await.assert_status(401);
    call(Some(&renewed)).await.assert_ok();

    office
        .hr
        .delete(&app, &format!("{KIOSKS}/{}", tablet.id))
        .from("/attendance/setup")
        .await
        .assert_redirect_back_without_errors();
    call(Some(&renewed)).await.assert_status(401);
    assert_eq!(entries("attendance.kiosk_token_renewed").await.len(), 1);
    assert_eq!(entries("attendance.kiosk_archived").await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_pin_taps_in_then_out_and_the_server_picks_the_direction(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (_, tablet) = lobby(&app, &platform, "photo").await;

    let first = tap(&app, &tablet.token, "tap-0000000000001", &[("pin", "4321")], face("")).await;
    first.assert_status(201);
    let data = &json_of(&first)["data"];
    assert_eq!(data["direction"], "in");
    assert_eq!(data["employee"]["name"], "Andi");
    assert_eq!(data["face"]["status"], "not_checked");

    app.travel_to(at(MONDAY, "17:05"));
    let second = tap(&app, &tablet.token, "tap-0000000000002", &[("pin", "4321")], face("")).await;
    second.assert_status(201);
    assert_eq!(json_of(&second)["data"]["direction"], "out");

    let kept = punches().await;
    assert_eq!(kept.len(), 2);
    assert!(kept.iter().all(|punch| punch.source == Source::Kiosk));
    assert!(kept.iter().all(|punch| punch.kiosk_id == Some(tablet.id)));
    assert_eq!(kept[0].direction, Direction::In);
    assert_eq!(kept[0].review, Review::None);
}

/// Someone unsure it registered taps again, or holds their code up past the answer.
#[laravel::test(app = create)]
async fn a_second_tap_moments_later_is_the_same_tap_not_the_way_back(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (_, tablet) = lobby(&app, &platform, "photo").await;
    let mut taps = 0;
    let mut tapped = async |day: &str, time: &str, later: i64| {
        app.travel_to(at(day, time).checked_add(later.seconds()).unwrap());
        taps += 1;
        let key = format!("tap-twice-{taps:08}");
        let answer = tap(&app, &tablet.token, &key, &[("pin", "4321")], face("")).await;
        answer.assert_status(201);
        let data = json_of(&answer)["data"].clone();

        (
            data["id"].as_u64().unwrap(),
            data["direction"].as_str().unwrap().to_owned(),
        )
    };

    let arrived = tapped(MONDAY, "07:55", 0).await;
    assert_eq!(tapped(MONDAY, "07:55", 10).await, arrived);
    let left = tapped(MONDAY, "17:05", 0).await;
    assert_eq!(left.1, "out");
    // The same at the door on the way home, which would otherwise open a session for tomorrow to close.
    assert_eq!(tapped(MONDAY, "17:05", 10).await, left);
    assert_eq!(tapped("2026-12-15", "07:55", 0).await.1, "in");

    assert_eq!(punches().await.len(), 3);
}

/// Which way the kiosk takes a tap made then, leaving it to the server unless one is said.
async fn way_at(app: &Application, tablet: &Tablet, day: &str, time: &str, said: Option<&str>) -> String {
    app.travel_to(at(day, time));
    let key = format!("tap-way-{day}-{time}");
    let mut who = vec![("pin", "4321")];
    who.extend(said.map(|direction| ("direction", direction)));
    let answer = tap(app, &tablet.token, &key, &who, face("")).await;
    answer.assert_status(201);

    json_of(&answer)["data"]["direction"].as_str().unwrap().to_owned()
}

/// The day's work is done, and another tap opens a session nobody rostered. The next day does not
/// close it, and it waits for HR.
#[laravel::test(app = create)]
async fn a_session_opened_after_the_days_work_is_not_closed_the_next_day(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (_, tablet) = lobby(&app, &platform, "photo").await;
    let mut ways = Vec::new();
    for (day, time) in [
        (MONDAY, "07:55"),
        (MONDAY, "17:05"),
        (MONDAY, "23:30"),
        ("2026-12-15", "00:30"),
        ("2026-12-15", "09:00"),
    ] {
        ways.push(way_at(&app, &tablet, day, time, None).await);
    }

    assert_eq!(ways, ["in", "out", "in", "in", "out"]);
    let kept = punches().await;
    assert_eq!(kept[2].direction, Direction::In);
    assert_eq!(kept[2].work_date.to_string(), MONDAY);
    assert_eq!(kept[2].review, Review::Pending);
    assert_eq!(kept[3].work_date.to_string(), "2026-12-15");
}

#[laravel::test(app = create)]
async fn the_same_day_a_first_night_session_and_a_stated_way_still_close(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (_, tablet) = lobby(&app, &platform, "photo").await;

    way_at(&app, &tablet, MONDAY, "07:55", None).await;
    way_at(&app, &tablet, MONDAY, "17:05", None).await;
    assert_eq!(way_at(&app, &tablet, MONDAY, "23:30", None).await, "in");
    assert_eq!(way_at(&app, &tablet, MONDAY, "23:45", None).await, "out");
    // Tuesday's only session, without a shift: a night worker leaves on Wednesday.
    assert_eq!(way_at(&app, &tablet, "2026-12-15", "22:00", None).await, "in");
    assert_eq!(way_at(&app, &tablet, "2026-12-16", "06:00", None).await, "out");

    // Whoever says which way it is, is taken at their word.
    way_at(&app, &tablet, "2026-12-16", "09:00", Some("in")).await;
    way_at(&app, &tablet, "2026-12-16", "12:00", Some("out")).await;
    way_at(&app, &tablet, "2026-12-16", "23:00", Some("in")).await;
    assert_eq!(way_at(&app, &tablet, "2026-12-17", "00:30", Some("out")).await, "out");
}

#[laravel::test(app = create)]
async fn a_tap_just_after_clocking_in_on_a_phone_does_not_clock_out(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (office, tablet) = lobby(&app, &platform, "photo").await;
    send(&app, &office.andi, "in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_without_errors();

    let answer = tap(&app, &tablet.token, "tap-0000000000001", &[("pin", "4321")], face("")).await;

    answer.assert_status(201);
    assert_eq!(json_of(&answer)["data"]["direction"], "in");
    assert_eq!(punches().await.len(), 1);
}

#[laravel::test(app = create)]
async fn the_kiosk_may_say_which_way_it_is(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (_, tablet) = lobby(&app, &platform, "photo").await;

    tap(
        &app,
        &tablet.token,
        "tap-0000000000001",
        &[("pin", "4321"), ("direction", "out")],
        face(""),
    )
    .await
    .assert_status(422);
    tap(
        &app,
        &tablet.token,
        "tap-0000000000002",
        &[("pin", "4321"), ("direction", "in")],
        face(""),
    )
    .await
    .assert_status(201);

    assert_eq!(punches().await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_code_from_the_phone_works_for_a_minute(app: Application) {
    let platform = platform();
    let web = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (_, tablet) = lobby(&app, &platform, "photo").await;
    drop(web);
    let _api = token_of("sub-budi");

    let shown = app.get(CODE).token(TOKEN).header("accept", "application/json").await;
    shown.assert_ok();
    let code = json_of(&shown)["data"]["code"].as_str().unwrap().to_owned();
    assert!(code.starts_with("hrk1."), "{code}");

    app.travel_to(at(MONDAY, "07:58"));
    let late = tap(&app, &tablet.token, "tap-0000000000001", &[("code", &code)], face("")).await;
    late.assert_status(422);
    assert!(json_of(&late)["error"]["fields"]["identifier"].is_array());

    // A fresh one, from the phone, is good again.
    let shown = app.get(CODE).token(TOKEN).header("accept", "application/json").await;
    let code = json_of(&shown)["data"]["code"].as_str().unwrap().to_owned();
    let answer = tap(&app, &tablet.token, "tap-0000000000002", &[("code", &code)], face("")).await;
    answer.assert_status(201);
    assert_eq!(json_of(&answer)["data"]["employee"]["name"], "Andi");

    for broken in ["hrk1.nonsense", "not a code", &code[..20]] {
        tap(&app, &tablet.token, "tap-0000000000003", &[("code", broken)], face(""))
            .await
            .assert_status(422);
    }
}

#[laravel::test(app = create)]
async fn a_pin_nobody_has_is_not_told_apart_from_a_wrong_code(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (_, tablet) = lobby(&app, &platform, "photo").await;

    let wrong = tap(&app, &tablet.token, "tap-0000000000001", &[("pin", "0000")], face("")).await;
    wrong.assert_status(422);
    let message = json_of(&wrong)["error"]["fields"]["identifier"][0].clone();
    assert_eq!(message, "PIN atau kode tidak dikenal.");
    for who in [vec![], vec![("pin", "4321"), ("code", "hrk1.x")], vec![("pin", " ")]] {
        tap(&app, &tablet.token, "tap-0000000000002", &who, face(""))
            .await
            .assert_status(422);
    }
    assert!(punches().await.is_empty());
}

#[laravel::test(app = create)]
async fn a_call_needs_its_key_and_a_photo(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (_, tablet) = lobby(&app, &platform, "photo").await;

    let no_key = app
        .post(TAP)
        .token(&tablet.token)
        .header("accept", "application/json")
        .attach("photo", Attachment::from_data(face(""), "face.jpg"))
        .form(vec![("pin".to_owned(), "4321".to_owned())])
        .await;
    no_key.assert_status(422);
    assert_eq!(json_of(&no_key)["error"]["code"], "idempotency_key_required");

    let no_photo = app
        .post(TAP)
        .token(&tablet.token)
        .header("accept", "application/json")
        .header("idempotency-key", "tap-0000000000001")
        .form(vec![("pin".to_owned(), "4321".to_owned())])
        .await;
    no_photo.assert_status(422);
    let not_a_photo = tap(
        &app,
        &tablet.token,
        "tap-0000000000002",
        &[("pin", "4321")],
        b"plain text".to_vec(),
    )
    .await;
    not_a_photo.assert_status(422);
    assert!(punches().await.is_empty());
}

#[laravel::test(app = create)]
async fn a_tap_sent_again_is_one_punch_and_a_reused_key_for_another_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (_, tablet) = lobby(&app, &platform, "photo").await;

    let first = tap(&app, &tablet.token, "tap-0000000000001", &[("pin", "4321")], face("")).await;
    first.assert_status(201);
    let again = tap(&app, &tablet.token, "tap-0000000000001", &[("pin", "4321")], face("")).await;
    again.assert_status(201);
    assert_eq!(json_of(&first)["data"]["id"], json_of(&again)["data"]["id"]);
    assert_eq!(punches().await.len(), 1);

    let other = tap(&app, &tablet.token, "tap-0000000000001", &[("pin", "9999")], face("")).await;
    other.assert_status(409);
}

#[laravel::test(app = create)]
async fn a_kiosk_takes_only_the_people_of_its_site(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (office, tablet) = lobby(&app, &platform, "photo").await;
    let stranger = employee("E-2", "Citra").await;
    pin(&app, &office, stranger.id, "5555").await;

    let refused = tap(&app, &tablet.token, "tap-0000000000001", &[("pin", "5555")], face("")).await;

    refused.assert_status(422);
    assert!(json_of(&refused)["error"]["fields"]["punch"].is_array());
    assert!(punches().await.is_empty());
}

#[laravel::test(app = create)]
async fn the_office_network_rules_judge_the_kiosk_address(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (office, tablet) = lobby(&app, &platform, "photo").await;
    let site = |rule: &str| {
        office
            .hr
            .put_json(
                &app,
                &format!("/attendance/sites/{}", office.site),
                json!({ "name": "Kantor Pusat", "latitude": -6.2, "longitude": 106.8, "radius_m": 100,
                "zone": "wib", "allowed_networks": "203.0.113.0/24", "network_rule": rule }),
            )
            .from("/attendance/setup")
    };
    site("review").await.assert_redirect_back_without_errors();

    // Not asked for a reason: the tablet has no one to ask. It is looked at instead.
    let away = tap(&app, &tablet.token, "tap-0000000000001", &[("pin", "4321")], face(""))
        .with_ip(HOME_IP)
        .await;
    away.assert_status(201);
    assert_eq!(json_of(&away)["data"]["review"], "pending");
    assert_eq!(punches().await[0].on_network, Some(false));

    site("block").await.assert_redirect_back_without_errors();
    app.travel_to(at(MONDAY, "17:05"));
    let blocked = tap(&app, &tablet.token, "tap-0000000000002", &[("pin", "4321")], face(""))
        .with_ip(HOME_IP)
        .await;
    blocked.assert_status(422);
    tap(&app, &tablet.token, "tap-0000000000003", &[("pin", "4321")], face(""))
        .await
        .assert_status(201);
}

#[laravel::test(app = create)]
async fn a_kiosk_that_compares_needs_a_provider(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let (office, _) = lobby(&app, &platform, "photo").await;

    office
        .hr
        .post(
            &app,
            KIOSKS,
            json!({ "name": "Tablet pintar", "site_id": office.site, "face_policy": "verify" }),
        )
        .await
        .assert_redirect_back_with_errors(&["face_policy"]);
}

#[laravel::test(app = stubbed)]
async fn a_kiosk_that_compares_lets_a_matching_face_through(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (office, tablet) = lobby(&app, &platform, "verify").await;
    super::biometric_tests::enroll(&app, &office, office.andi_id, face("")).await;

    let answer = tap(&app, &tablet.token, "tap-0000000000001", &[("pin", "4321")], face("")).await;

    answer.assert_status(201);
    let data = &json_of(&answer)["data"];
    assert_eq!(data["face"]["status"], "matched");
    assert_eq!(data["review"], "none");
    let punch = &punches().await[0];
    assert_eq!(punch.face_status, Some(FaceStatus::Matched));
    assert_eq!(punch.face_similarity, Some(1.0));
}

#[laravel::test(app = stubbed)]
async fn another_face_a_picture_or_no_reference_is_taken_but_looked_at(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (office, tablet) = lobby(&app, &platform, "verify").await;
    super::biometric_tests::enroll(&app, &office, office.andi_id, face("")).await;
    let mut seen = Vec::new();

    for (index, (photo, expected)) in [
        (face("OTHER"), FaceStatus::Mismatch),
        (face("SPOOF"), FaceStatus::Spoof),
    ]
    .into_iter()
    .enumerate()
    {
        let key = format!("tap-00000000000{index}1");
        let answer = tap(&app, &tablet.token, &key, &[("pin", "4321")], photo).await;
        answer.assert_status(201);
        assert_eq!(json_of(&answer)["data"]["review"], "pending");
        seen.push(expected);
        // Out again, so that the next tap is another punch.
        app.travel_to(at(MONDAY, &format!("08:{}0", index + 1)));
    }
    let kept = punches().await;
    assert_eq!(
        kept.iter().map(|punch| punch.face_status.unwrap()).collect::<Vec<_>>(),
        seen
    );
    assert!(kept.iter().all(|punch| punch.review == Review::Pending));

    let flagged = office
        .hr
        .get(&app, "/attendance/approvals")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("punches")
        .cloned()
        .unwrap();
    assert_eq!(flagged.as_array().unwrap().len(), 2);
    assert!(flagged.as_array().unwrap().iter().all(|one| one["at_kiosk"] == true));
    assert!(flagged.to_string().contains("Wajah tidak cocok"));
}

#[laravel::test(app = stubbed)]
async fn nobody_enrolled_is_a_punch_to_look_at(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (_, tablet) = lobby(&app, &platform, "verify").await;

    let answer = tap(&app, &tablet.token, "tap-0000000000001", &[("pin", "4321")], face("")).await;

    answer.assert_status(201);
    assert_eq!(json_of(&answer)["data"]["face"]["status"], "no_reference");
    assert_eq!(punches().await[0].review, Review::Pending);
}

#[laravel::test(app = stubbed)]
async fn a_photo_without_a_face_is_sent_back_and_nothing_is_kept(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (office, tablet) = lobby(&app, &platform, "verify").await;
    super::biometric_tests::enroll(&app, &office, office.andi_id, face("")).await;

    let answer = tap(
        &app,
        &tablet.token,
        "tap-0000000000001",
        &[("pin", "4321")],
        face("NOFACE"),
    )
    .await;

    answer.assert_status(422);
    assert!(json_of(&answer)["error"]["fields"]["photo"].is_array());
    assert!(punches().await.is_empty());
    // The same key may carry the photo taken again.
    tap(&app, &tablet.token, "tap-0000000000001", &[("pin", "4321")], face(""))
        .await
        .assert_status(201);
}

#[laravel::test(app = create)]
async fn a_kiosk_that_only_keeps_photos_ignores_what_is_in_them(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (_, tablet) = lobby(&app, &platform, "photo").await;

    let answer = tap(
        &app,
        &tablet.token,
        "tap-0000000000001",
        &[("pin", "4321")],
        face("SPOOF"),
    )
    .await;

    answer.assert_status(201);
    assert_eq!(punches().await[0].face_status, Some(FaceStatus::NotChecked));
}

#[laravel::test(app = create)]
async fn the_kiosk_calls_are_counted_by_who_is_claimed(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (_, tablet) = lobby(&app, &platform, "photo").await;

    let mut last = 0u16;
    for turn in 0..12 {
        let key = format!("tap-guess-{turn:08}");
        last = tap(&app, &tablet.token, &key, &[("pin", "0000")], face(""))
            .await
            .status()
            .as_u16();
    }

    assert_eq!(last, 429);
    // Another PIN is another count.
    tap(&app, &tablet.token, "tap-0000000000099", &[("pin", "4321")], face(""))
        .await
        .assert_status(201);
}

/// Another company's own tablet. Each database numbers from 1, and the limiter is central.
async fn tablet_at_sentosa(app: &Application, platform: &FakePlatform) -> Tablet {
    let cookies = sign_in(app, platform, "sub-sari").await;
    app.post("/workspace")
        .with_cookies_from(&cookies)
        .form([("tenant", tenant_id("sentosa"))])
        .await
        .assert_redirect();
    app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
    common::in_tenant("sentosa", async || {
        let user = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        let tenant = Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("sentosa")))
            .await
            .unwrap()
            .unwrap();
        let permissions = HR.map(str::to_owned);
        access::sync_access(&user, &tenant, &[], &permissions).await.unwrap();
    })
    .await;
    let post = async |path: &str, mut body: Value| {
        body["tenant"] = json!(tenant_id("sentosa"));
        let fields: Vec<(String, String)> = body
            .as_object()
            .unwrap()
            .iter()
            .map(|(name, value)| {
                let text = value.as_str().map_or_else(|| value.to_string(), str::to_owned);

                (name.clone(), text)
            })
            .collect();

        app.post(path)
            .with_cookies_from(&cookies)
            .from("/attendance/setup")
            .form(fields)
            .follow_redirects()
            .await
    };
    let site = json!({ "name": "Kantor Sentosa", "latitude": OFFICE.0, "longitude": OFFICE.1,
        "radius_m": 100, "zone": "wib" });
    let page = post("/attendance/sites", site).await;
    let site = page.assert_ok().assert_inertia().prop("sites").cloned().unwrap()[0]["id"].clone();
    let page = post(KIOSKS, json!({ "name": "Tablet lobi", "site_id": site })).await;
    let flash = page.assert_ok().assert_inertia().page().flash["kiosk_token"].clone();

    Tablet {
        id: flash["id"].as_u64().expect("the kiosk's id"),
        token: flash["token"].as_str().expect("its token").to_owned(),
    }
}

#[laravel::test(app = create)]
async fn one_companys_wrong_pins_do_not_count_against_another(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let (_, ours) = lobby(&app, &platform, "photo").await;
    let theirs = tablet_at_sentosa(&app, &platform).await;
    assert_eq!(ours.id, theirs.id, "both are their company's first kiosk");

    let mut last = 0u16;
    for turn in 0..11 {
        let key = format!("tap-ours-{turn:08}");
        last = tap(&app, &ours.token, &key, &[("pin", "7777")], face(""))
            .await
            .status()
            .as_u16();
    }
    assert_eq!(last, 429);

    tap(&app, &theirs.token, "tap-theirs-000001", &[("pin", "7777")], face(""))
        .await
        .assert_status(422);
}
