//! What tells faces apart: what a score comes to, the stand-in, the service reached over HTTP, and
//! whose face is kept.

use laravel::config::app::Environment;
use laravel::http::client::{self, Attachment};
use laravel::testing::prelude::*;
use serde_json::json;
use sso_sas::testing::FakePlatform;

use super::clock_tests::{Office, morning, office, roster_today};
use super::common::{MONDAY, at, entries};
use super::kiosk_tests::{face, json_of, pin, stubbed, tablet, tap};
use crate::domains::attendance::{
    BiometricVerificationProvider, BiometricsConfig, BiometricsError, FaceCheck, FaceFault, FaceReference, FaceStatus,
    Liveness, MATCH_AT, assess,
};
use crate::testing::fixtures::{self as common, create, platform};

const FACES: &str = "/attendance/faces";

/// HR enrolls someone's face, with their consent.
pub async fn enroll(app: &Application, office: &Office, employee: u64, photo: Vec<u8>) {
    office
        .hr
        .upload(
            app,
            FACES,
            json!({ "employee_id": employee, "consent": true }),
            "photo",
            Attachment::from_data(photo, "face.jpg"),
        )
        .from("/attendance/setup")
        .await
        .assert_redirect_back_without_errors();
}

fn check(similarity: f64, liveness: Liveness) -> Result<FaceCheck, FaceFault> {
    Ok(FaceCheck { similarity, liveness })
}

#[test]
fn a_score_comes_to_matched_or_mismatch_at_the_threshold() {
    let status = |similarity| assess(check(similarity, Liveness::Live)).unwrap().status;

    assert_eq!(status(MATCH_AT), FaceStatus::Matched);
    assert_eq!(status(1.0), FaceStatus::Matched);
    assert_eq!(status(MATCH_AT - 0.01), FaceStatus::Mismatch);
    assert_eq!(status(0.0), FaceStatus::Mismatch);
    assert_eq!(assess(check(0.95, Liveness::Live)).unwrap().similarity, Some(0.95));
}

#[test]
fn a_picture_of_a_face_is_not_the_face_however_alike_it_is() {
    let evidence = assess(check(1.0, Liveness::Spoof)).unwrap();

    assert_eq!(evidence.status, FaceStatus::Spoof);
    // A provider that does not check liveness does not block.
    assert_eq!(
        assess(check(0.9, Liveness::Unknown)).unwrap().status,
        FaceStatus::Matched
    );
}

#[test]
fn no_face_stops_the_punch_and_no_provider_only_flags_it() {
    assert_eq!(assess(Err(FaceFault::NoFace)), Err(FaceFault::NoFace));
    assert_eq!(
        assess(Err(FaceFault::Unavailable)).unwrap().status,
        FaceStatus::Unavailable
    );
    assert!(FaceStatus::Mismatch.needs_review());
    assert!(FaceStatus::Spoof.needs_review());
    assert!(FaceStatus::NoReference.needs_review());
    assert!(FaceStatus::Unavailable.needs_review());
    assert!(!FaceStatus::Matched.needs_review());
    assert!(!FaceStatus::NotChecked.needs_review());
}

fn configured(provider: &str, url: &str) -> BiometricsConfig {
    BiometricsConfig {
        provider: provider.to_owned(),
        url: url.to_owned(),
        key: String::new(),
    }
}

#[test]
fn the_stand_in_does_not_start_in_production() {
    assert!(matches!(
        configured("stub", "").check_for(&Environment::Production),
        Err(BiometricsError::StubInProduction)
    ));
    assert!(configured("stub", "").check_for(&Environment::Local).is_ok());
    assert!(configured("none", "").check_for(&Environment::Production).is_ok());
    assert!(matches!(
        configured("onnx", "").check_for(&Environment::Local),
        Err(BiometricsError::Unknown)
    ));
}

#[test]
fn the_service_needs_an_address_and_in_production_a_secure_one() {
    assert!(matches!(
        configured("http", "").check_for(&Environment::Local),
        Err(BiometricsError::NoAddress)
    ));
    assert!(matches!(
        configured("http", "http://faces.internal").check_for(&Environment::Production),
        Err(BiometricsError::NoAddress)
    ));
    assert!(
        configured("http", "http://faces.internal")
            .check_for(&Environment::Local)
            .is_ok()
    );
    assert!(
        configured("http", "https://faces.internal")
            .check_for(&Environment::Production)
            .is_ok()
    );
}

fn service() -> Application {
    common::configure(&FakePlatform::new())
        .with_env("BIOMETRIC_PROVIDER", "http")
        .with_env("BIOMETRIC_HTTP_URL", "https://faces.example.test/v1")
        .with_env("BIOMETRIC_HTTP_KEY", "face-service-key")
        .create()
}

#[laravel::test(app = service)]
async fn the_service_is_asked_with_its_key_and_what_it_says_is_believed(_app: Application) {
    use crate::domains::attendance::infrastructure::biometrics::ConfiguredBiometrics;

    let fake = client::fake()
        .with(
            "faces.example.test/v1/enroll",
            client::response().json(json!({ "handle": "face-77" })),
        )
        .with(
            "faces.example.test/v1/verify",
            client::response().json(json!({ "similarity": 0.93, "live": true })),
        );
    let provider = ConfiguredBiometrics;

    let reference = provider.enroll(b"photo").await.unwrap();
    let answer = provider.check(b"photo", &reference).await.unwrap();

    assert_eq!(reference, FaceReference::Handle { id: "face-77".into() });
    assert_eq!(
        answer,
        FaceCheck {
            similarity: 0.93,
            liveness: Liveness::Live
        }
    );
    let sent = fake.recorded();
    assert_eq!(sent.len(), 2);
    assert!(
        sent.iter()
            .all(|request| request.0.has_header("authorization", "Bearer face-service-key"))
    );
    let verify = sent[1].0.data();
    assert_eq!(verify["handle"], "face-77");
    assert!(verify["image"].is_string());
}

#[laravel::test(app = service)]
async fn the_service_may_keep_numbers_instead_and_may_say_it_is_a_picture(_app: Application) {
    use crate::domains::attendance::infrastructure::biometrics::ConfiguredBiometrics;

    let _fake = client::fake()
        .with(
            "faces.example.test/v1/enroll",
            client::response().json(json!({ "embedding": [0.1, 0.2] })),
        )
        .with(
            "faces.example.test/v1/verify",
            client::response().json(json!({ "similarity": 1.7, "live": false })),
        );
    let provider = ConfiguredBiometrics;

    let reference = provider.enroll(b"photo").await.unwrap();
    let answer = provider.check(b"photo", &reference).await.unwrap();

    assert_eq!(reference, FaceReference::Embedding { values: vec![0.1, 0.2] });
    assert_eq!(answer.similarity, 1.0);
    assert_eq!(answer.liveness, Liveness::Spoof);
}

#[laravel::test(app = service)]
async fn a_service_that_fails_or_finds_no_face_is_told_apart(_app: Application) {
    use crate::domains::attendance::infrastructure::biometrics::ConfiguredBiometrics;

    let provider = ConfiguredBiometrics;
    let reference = FaceReference::Handle { id: "x".into() };
    let _fake = client::fake().with(
        "faces.example.test/v1/verify",
        client::response().status(422).json(json!({ "error": "no_face" })),
    );
    assert_eq!(provider.check(b"photo", &reference).await, Err(FaceFault::NoFace));

    for answer in [
        client::response().status(500),
        client::response().status(422).json(json!({ "error": "bad_image" })),
        client::response().json(json!({ "unexpected": true })),
    ] {
        let _fake = client::fake().with("faces.example.test/v1/verify", answer);
        assert_eq!(provider.check(b"photo", &reference).await, Err(FaceFault::Unavailable));
    }
}

#[laravel::test(app = create)]
async fn with_no_provider_a_face_cannot_be_enrolled_and_a_tap_is_still_taken(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    pin(&app, &office, office.andi_id, "4321").await;
    let tablet = tablet(&app, &office, "photo").await;

    office
        .hr
        .upload(
            &app,
            FACES,
            json!({ "employee_id": office.andi_id, "consent": true }),
            "photo",
            Attachment::from_data(face(""), "face.jpg"),
        )
        .await
        .assert_redirect_back_with_errors(&["photo"]);
    tap(&app, &tablet.token, "tap-0000000000001", &[("pin", "4321")], face(""))
        .await
        .assert_status(201);
}

#[laravel::test(app = stubbed)]
async fn a_face_is_kept_only_with_consent_and_only_as_a_reference(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let office = office(&app, &platform, false).await;
    let send = |consent: serde_json::Value| {
        office
            .hr
            .upload(
                &app,
                FACES,
                json!({ "employee_id": office.andi_id, "consent": consent }),
                "photo",
                Attachment::from_data(face(""), "face.jpg"),
            )
            .from("/attendance/setup")
    };

    send(json!(false)).await.assert_redirect_back_with_errors(&["consent"]);
    assert!(entries("attendance.face_enrolled").await.is_empty());

    send(json!(true)).await.assert_redirect_back_without_errors();
    let page = office.hr.get(&app, "/attendance/setup").await;
    let page = page.assert_ok().assert_inertia();
    let faces = page.prop("faces").cloned().unwrap();
    assert_eq!(faces[0]["employee_id"], office.andi_id);
    assert_eq!(faces[0]["provider"], "stub");
    assert_eq!(page.prop("face_provider").unwrap(), "stub");
    assert!(!faces.to_string().contains("embedding"));
    let audit = entries("attendance.face_enrolled").await;
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].meta.0["consent_recorded_by"], "sub-sari");
    assert!(!audit[0].meta.0.to_string().contains("embedding"));

    // Enrolling again replaces the reference, and one person has one.
    send(json!(true)).await.assert_redirect_back_without_errors();
    let page = office.hr.get(&app, "/attendance/setup").await;
    assert_eq!(
        page.assert_inertia().prop("faces").unwrap().as_array().unwrap().len(),
        1
    );

    office
        .hr
        .delete(&app, &format!("{FACES}/{}", office.andi_id))
        .from("/attendance/setup")
        .await
        .assert_redirect_back_without_errors();
    let page = office.hr.get(&app, "/attendance/setup").await;
    assert!(
        page.assert_inertia()
            .prop("faces")
            .unwrap()
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(entries("attendance.face_removed").await.len(), 1);
    office
        .hr
        .delete(&app, &format!("{FACES}/{}", office.andi_id))
        .from("/attendance/setup")
        .await
        .assert_status(404);
}

#[laravel::test(app = stubbed)]
async fn a_photo_without_a_face_is_not_enrolled_and_only_hr_enrolls(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let platform = platform();
    let _fake = platform.serve();
    let _disk = laravel::storage::fake("local").unwrap();
    let office = office(&app, &platform, false).await;
    let body = json!({ "employee_id": office.andi_id, "consent": true });

    office
        .hr
        .upload(
            &app,
            FACES,
            body.clone(),
            "photo",
            Attachment::from_data(face("NOFACE"), "face.jpg"),
        )
        .await
        .assert_redirect_back_with_errors(&["photo"]);
    office
        .andi
        .upload(&app, FACES, body, "photo", Attachment::from_data(face(""), "face.jpg"))
        .await
        .assert_forbidden();
    let _ = json_of;
}
