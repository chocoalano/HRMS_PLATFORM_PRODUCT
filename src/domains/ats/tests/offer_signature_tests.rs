//! What the signature provider reports of an offer letter: a signature accepts the offer and a
//! refusal declines it, by the same rules as when HR writes the answer down.

use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::offer_flow_tests::{latest, made, offering, send};
use super::pipeline_flow_tests::{office, trail};
use crate::domains::ats::records::Offer;
use crate::shared::events::hmac_hex;
use crate::testing::fixtures::workforce::told_to;
use crate::testing::fixtures::{configure, in_tenant, platform, tenant_id};

const SECRET: &str = "rahasia-penyedia-tanda-tangan-uji";

fn create_with_provider() -> Application {
    configure(&FakePlatform::new())
        .with_env("HRMS_ESIGN_WEBHOOK_SECRET", SECRET)
        .create()
}

/// What the provider posts, signed as it signs: the time, the event's id and the body.
async fn report(app: &Application, event_id: &str, body: &Value) -> TestResponse {
    let body = body.to_string();
    let at = laravel::now().timestamp().as_second();
    let signature = hmac_hex(SECRET, format!("{at}.{event_id}.{body}").as_bytes());

    app.post("/api/v1/hrms/integrations/webhooks/simulasi")
        .header("content-type", "application/json")
        .header("x-event-id", event_id)
        .header("x-provider-timestamp", at.to_string())
        .header("x-provider-signature", signature)
        .body(body)
        .await
}

async fn reference(offer: u64) -> String {
    in_tenant("maju-jaya", async || {
        Offer::find(offer).await.unwrap().unwrap().provider_reference.unwrap()
    })
    .await
}

/// Where the inbox got with one event, and what recruitment made of it.
async fn outcome(event_id: &str) -> String {
    in_tenant("maju-jaya", async || {
        laravel::db::query!(
            "SELECT status || ' ' || coalesce(result, '-') FROM inbox_events WHERE event_id = {event_id}"
        )
        .scalar::<String>()
        .await
        .unwrap()
        .expect("an inbox row")
    })
    .await
}

fn said(reference: &str, event: &str) -> Value {
    json!({ "tenant": tenant_id("maju-jaya"), "reference": reference, "event": event })
}

#[laravel::test(app = create_with_provider)]
async fn offer_signature_reaches_ats_through_the_registered_consumer(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 1).await;
    let recruiter = &office.recruiter;
    let offer = made(&app, recruiter, set.application, set.template, 6_000_000, "o-1").await;
    send(&app, recruiter, offer).await.assert_redirect_back_without_errors();
    let reference = reference(offer).await;

    // Whether anybody knows the reference is only found out afterwards, and it is tried again.
    report(&app, "evt-1", &said("sim-tidak-ada", "signed"))
        .await
        .assert_status(202);
    assert_eq!(outcome("evt-1").await, "failed -");
    report(&app, "evt-2", &said(&reference, "viewed"))
        .await
        .assert_status(202);
    assert_eq!(outcome("evt-2").await, "processed ignored");
    report(&app, "evt-3", &said(&reference, "signed"))
        .await
        .assert_status(202);
    assert_eq!(outcome("evt-3").await, "processed applied");
    report(&app, "evt-3", &said(&reference, "signed"))
        .await
        .assert_ok()
        .assert_json(json!({ "status": "duplicate" }));
    // The same answer under another id is the offer's to recognise.
    report(&app, "evt-5", &said(&reference, "signed"))
        .await
        .assert_status(202);
    assert_eq!(outcome("evt-5").await, "processed duplicate");
    // A refusal that arrives after the signature changes nothing.
    report(&app, "evt-4", &said(&reference, "declined"))
        .await
        .assert_status(202);
    assert_eq!(outcome("evt-4").await, "processed ignored");

    assert_eq!(latest(&app, recruiter, set.application).await["status"], "accepted");
    assert_eq!(trail("ats.offer_accepted").await, 1);
    let told: Vec<String> = told_to("sub-rudi").await.into_iter().map(|one| one.0).collect();
    assert_eq!(
        told.iter().filter(|said| said.contains("menerima offer")).count(),
        1,
        "{told:?}"
    );
}

#[laravel::test(app = create_with_provider)]
async fn a_refusal_from_the_provider_declines_the_offer(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 1).await;
    let recruiter = &office.recruiter;
    let offer = made(&app, recruiter, set.application, set.template, 6_000_000, "o-1").await;
    send(&app, recruiter, offer).await.assert_redirect_back_without_errors();
    let reference = reference(offer).await;

    report(&app, "evt-1", &said(&reference, "declined"))
        .await
        .assert_status(202);
    assert_eq!(outcome("evt-1").await, "processed applied");

    let answered = latest(&app, recruiter, set.application).await;
    assert_eq!(answered["status"], "declined");
    assert_eq!(answered["response_reason"], "Ditolak lewat penyedia tanda tangan.");
}
