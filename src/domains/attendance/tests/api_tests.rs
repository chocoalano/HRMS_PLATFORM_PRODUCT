//! Clocking in and asking for a correction from another system, with the person's own token.

use laravel::http::client::{self, Attachment, HttpFake, Request};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::clock_tests::{ELSEWHERE, OFFICE, PHOTO, morning, office, punches, roster_today};
use super::common::{MONDAY, Person, at, joins};
use crate::domains::attendance::domain::{Direction, Review, Source};
use crate::domains::attendance::infrastructure::records::AttendanceCorrection;
use crate::testing::fixtures::{self as fixtures, create, platform, sso_tenant};

pub const TOKEN: &str = "an-access-token";
pub const CLOCK_IN: &str = "/api/v1/hrms/attendance/clock-in";
const CLOCK_OUT: &str = "/api/v1/hrms/attendance/clock-out";
const CORRECTIONS: &str = "/api/v1/hrms/attendance/corrections";

/// The platform, answering userinfo for `TOKEN` as the account given.
pub fn token_of(sub: &str) -> HttpFake {
    let claims = json!({
        "sub": sub,
        "aud": FakePlatform::CLIENT_ID,
        "name": "Andi",
        "email": format!("{sub}@example.test"),
        "email_verified": true,
        "tenants": vec![sso_tenant("maju-jaya", "user")],
    });

    client::fake().with("sso.example.test/api/oauth/userinfo", move |request: &Request| {
        if request.has_header("authorization", &format!("Bearer {TOKEN}")) {
            client::response().json(claims.clone())
        } else {
            client::response().status(401).json(json!({ "error": "invalid_token" }))
        }
    })
}

async fn send(app: &Application, path: &str, key: &str, point: (f64, f64), extra: &[(&str, &str)]) -> TestResponse {
    let mut fields = vec![
        ("latitude".to_owned(), point.0.to_string()),
        ("longitude".to_owned(), point.1.to_string()),
        ("accuracy".to_owned(), "12".to_owned()),
    ];
    fields.extend(
        extra
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
    );

    app.post(path)
        .token(TOKEN)
        .header("accept", "application/json")
        .header("idempotency-key", key)
        .attach("selfie", Attachment::from_data(PHOTO.to_vec(), "selfie.jpg"))
        .form(fields)
        .await
}

fn body(response: &TestResponse) -> Value {
    serde_json::from_str(&response.text()).expect("a JSON answer")
}

#[laravel::test(app = create)]
async fn the_token_owner_clocks_in_and_a_repeat_answers_the_same(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    drop(web);
    let _api = token_of("sub-budi");

    let first = send(&app, CLOCK_IN, "key-clock-in-0001", OFFICE, &[]).await;
    first.assert_status(201);
    let again = send(&app, CLOCK_IN, "key-clock-in-0001", OFFICE, &[]).await;
    again.assert_status(201);

    assert_eq!(body(&first)["data"], body(&again)["data"]);
    assert_eq!(body(&first)["data"]["direction"], "in");
    assert_eq!(body(&first)["data"]["work_date"], MONDAY);
    let kept = punches().await;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].source, Source::Api);
    assert!(!kept[0].mocked);

    app.travel_to(at(MONDAY, "17:05"));
    send(&app, CLOCK_OUT, "key-clock-out-001", OFFICE, &[("mocked", "true")])
        .await
        .assert_status(201);

    let kept = punches().await;
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[1].direction, Direction::Out);
    assert!(
        kept[1].mocked,
        "the client's own word that the place was made up is kept"
    );
}

#[laravel::test(app = create)]
async fn a_call_without_a_key_is_refused(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    drop(web);
    let _api = token_of("sub-budi");

    let refused = send(&app, CLOCK_IN, "short", OFFICE, &[]).await;

    refused.assert_status(422);
    assert_eq!(body(&refused)["error"]["code"], "idempotency_key_required");
    assert!(punches().await.is_empty());
}

#[laravel::test(app = create)]
async fn a_refusal_names_the_distance(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    drop(web);
    let _api = token_of("sub-budi");

    let refused = send(&app, CLOCK_IN, "key-far-away-0001", ELSEWHERE, &[]).await;

    refused.assert_status(422);
    let message = body(&refused)["error"]["fields"]["reason"][0].clone();
    let message = message.as_str().expect("a message about the reason");
    assert!(message.contains(" m dari Kantor Pusat"), "{message}");
    assert!(punches().await.is_empty());

    // The refusal left the key free for the corrected call.
    send(
        &app,
        CLOCK_IN,
        "key-far-away-0001",
        ELSEWHERE,
        &[("reason", "Rapat di klien")],
    )
    .await
    .assert_status(201);
    assert_eq!(punches().await[0].review, Review::Pending);
}

#[laravel::test(app = create)]
async fn the_token_owner_asks_for_a_correction_once(app: Application) {
    app.travel_to(at(MONDAY, "18:00"));
    let platform = platform();
    let web = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    drop(web);
    let _api = token_of("sub-budi");
    let asked = json!({ "work_date": MONDAY, "clock_in": "08:00", "reason": "Lupa absen" });
    let ask = async || {
        app.post(CORRECTIONS)
            .token(TOKEN)
            .header("idempotency-key", "key-correction-01")
            .json(&asked)
            .await
    };

    let first = ask().await;
    first.assert_status(201);
    let again = ask().await;
    again.assert_status(201);

    assert_eq!(body(&first)["data"], body(&again)["data"]);
    assert_eq!(body(&first)["data"]["status"], "pending");
    let kept = fixtures::in_tenant("maju-jaya", async || {
        AttendanceCorrection::query().count().await.unwrap()
    })
    .await;
    assert_eq!(kept, 1);
}

#[laravel::test(app = create)]
async fn a_token_without_the_permission_is_refused(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    joins(&platform, "sub-cici", "Cici");
    let web = platform.serve();
    Person::with(&app, &platform, "sub-cici", &[]).await;
    drop(web);
    let _api = token_of("sub-cici");

    send(&app, CLOCK_IN, "key-nobody-000001", OFFICE, &[])
        .await
        .assert_status(403);
}
