//! The outbox is delivered to the webhook: signed, in order, again after a failure, and set aside
//! when it keeps failing.

use hmac::{Hmac, KeyInit, Mac};
use laravel::config::app::Environment;
use laravel::http::client;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::Sha256;
use sso_sas::testing::FakePlatform;

use crate::shared::events::{self, OutboxEvent, Webhook};
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{self as common, tenant_id};

const URL: &str = "https://hooks.example.test/hrms";
const SECRET: &str = "a-webhook-secret-of-32-characters";

fn delivering() -> Application {
    common::configure(&FakePlatform::new())
        .with_env("HRMS_WEBHOOK_URL", URL)
        .with_env("HRMS_WEBHOOK_SECRET", SECRET)
        .create()
}

async fn local_tenant(slug: &str) -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id(slug)),
        create!(Tenant { name: slug, .. }),
    )
    .await
    .unwrap()
}

async fn leave_event(slug: &str, number: &str) {
    common::in_tenant(slug, async || {
        events::publish(
            &local_tenant(slug).await,
            None,
            "hrms.employee.created.v1",
            number,
            json!({ "employee_number": number }),
        )
        .await
        .unwrap()
    })
    .await
}

async fn outbox(slug: &str) -> Vec<OutboxEvent> {
    common::in_tenant(slug, async || {
        OutboxEvent::query()
            .order_by(OutboxEvent::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

fn subject(request: &client::Request) -> String {
    request.data()["subject"].as_str().unwrap_or_default().to_owned()
}

#[laravel::test(app = delivering)]
async fn a_pending_event_is_delivered_once_and_signed(_app: Application) {
    leave_event("maju-jaya", "E-001").await;
    let http = client::fake();

    let delivered = events::relay().await.unwrap();
    let again = events::relay().await.unwrap();

    assert_eq!((delivered.sent, delivered.failed), (1, 0));
    assert_eq!((again.sent, again.failed), (0, 0));
    http.assert_sent_count(1);
    let event = outbox("maju-jaya").await.remove(0);
    assert!(event.published_at.is_some());
    http.assert_sent(|request| {
        let timestamp = request.header("x-hrms-timestamp").expect("a timestamp");
        let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
        mac.update(format!("{timestamp}.").as_bytes());
        mac.update(request.body());
        let signature: String = mac
            .finalize()
            .into_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let body: Value = request.data();

        request.url() == URL
            && request.has_header("x-hrms-signature", &format!("sha256={signature}"))
            && request.has_header("idempotency-key", &event.event_id)
            && request.has_header("content-type", "application/json")
            && body["event_id"] == json!(event.event_id)
            && body["name"] == json!("hrms.employee.created.v1")
            && body["tenant_id"] == json!(tenant_id("maju-jaya"))
            && body["subject"] == json!("E-001")
            && body["correlation_id"] == json!(event.correlation_id)
            && body["payload"] == json!({ "employee_number": "E-001" })
    });
}

#[laravel::test(app = delivering)]
async fn relay_still_sends_old_fields_with_the_signature_unchanged(_app: Application) {
    leave_event("maju-jaya", "E-001").await;
    let http = client::fake();

    events::relay().await.unwrap();

    let event = outbox("maju-jaya").await.remove(0);
    http.assert_sent(|request| {
        let timestamp = request.header("x-hrms-timestamp").expect("a timestamp");
        let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
        mac.update(format!("{timestamp}.").as_bytes());
        mac.update(request.body());
        let signature: String = mac
            .finalize()
            .into_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let body: Value = request.data();
        let old = [
            "event_id",
            "name",
            "tenant_id",
            "subject",
            "occurred_at",
            "correlation_id",
            "actor_sub",
            "payload",
        ];

        request.has_header("x-hrms-signature", &format!("sha256={signature}"))
            && request.has_header("x-hrms-event", "hrms.employee.created.v1")
            && old.iter().all(|key| body.get(key).is_some())
            && body["occurred_at"] == json!(event.occurred_at.to_string())
            && body["spec_version"] == json!("1")
            && body["version"] == json!(1)
            && body["schema"] == json!("urn:hrms:event:hrms.employee.created.v1")
            && body.get("causation_id").is_some()
    });
}

#[laravel::test(app = delivering)]
async fn a_failed_delivery_is_tried_again_later_and_holds_back_what_came_after(app: Application) {
    app.freeze_time();
    leave_event("maju-jaya", "E-001").await;
    leave_event("maju-jaya", "E-002").await;
    let http = client::fake().with(URL, client::sequence().push(500).push(200).push(200));

    let first = events::relay().await.unwrap();
    let too_soon = events::relay().await.unwrap();

    assert_eq!((first.sent, first.failed), (0, 1));
    assert_eq!((too_soon.sent, too_soon.failed), (0, 0));
    http.assert_sent_count(1);
    let waiting = outbox("maju-jaya").await;
    assert_eq!(waiting[0].attempts, 1);
    assert!(waiting[0].last_error.as_deref().unwrap().contains("500"));
    assert!(
        waiting
            .iter()
            .all(|event| event.published_at.is_none() && event.failed_at.is_none())
    );
    assert_eq!(waiting[1].attempts, 0);

    app.travel(2.minutes());
    let later = events::relay().await.unwrap();

    assert_eq!((later.sent, later.failed), (2, 0));
    let order: Vec<String> = http.recorded().iter().map(|(request, _)| subject(request)).collect();
    assert_eq!(order, ["E-001", "E-001", "E-002"]);
}

#[laravel::test(app = delivering)]
async fn an_event_that_keeps_failing_is_set_aside_until_asked_for_again(_app: Application) {
    leave_event("maju-jaya", "E-001").await;
    leave_event("maju-jaya", "E-002").await;
    common::in_tenant("maju-jaya", async || {
        update!(OutboxEvent::query().filter(OutboxEvent::subject.eq("E-001")) { attempts: 9 })
            .await
            .unwrap();
    })
    .await;
    let _http = client::fake().with(URL, client::sequence().push(503).push(200).push(200));

    let delivered = events::relay().await.unwrap();

    assert_eq!((delivered.sent, delivered.failed), (1, 1));
    let events_left = outbox("maju-jaya").await;
    assert!(events_left[0].failed_at.is_some() && events_left[0].published_at.is_none());
    assert!(events_left[1].published_at.is_some());

    assert_eq!(events::retry_failed().await.unwrap(), 1);
    let retried = events::relay().await.unwrap();

    assert_eq!((retried.sent, retried.failed), (1, 0));
    assert!(outbox("maju-jaya").await[0].published_at.is_some());
}

#[laravel::test(app = delivering)]
async fn a_tenant_that_cannot_be_reached_does_not_hold_up_the_others(_app: Application) {
    create!(Tenant {
        name: "Belum siap",
        sso_tenant_id: "9f0e1d2c-3b4a-4958-8766-554433221100",
    })
    .await
    .unwrap();
    leave_event("sentosa", "S-001").await;
    let http = client::fake();

    let delivered = events::relay().await.unwrap();

    assert_eq!((delivered.sent, delivered.failed), (1, 0));
    http.assert_sent_count(1);
}

#[laravel::test(app = common::create)]
async fn without_an_address_events_wait_in_the_outbox(_app: Application) {
    leave_event("maju-jaya", "E-001").await;
    let http = client::fake();

    let delivered = events::relay().await.unwrap();

    assert_eq!((delivered.sent, delivered.failed), (0, 0));
    http.assert_nothing_sent();
    let event = outbox("maju-jaya").await.remove(0);
    assert!(event.published_at.is_none() && event.attempts == 0);
}

#[test]
fn a_webhook_needs_a_long_secret_and_https_in_production() {
    let webhook = |url: &str, secret: &str| Webhook {
        url: url.to_owned(),
        secret: secret.to_owned(),
    };

    assert!(webhook("", "").check_for(&Environment::Production).is_ok());
    assert!(webhook(URL, SECRET).check_for(&Environment::Production).is_ok());
    assert!(webhook(URL, "").check_for(&Environment::Local).is_err());
    assert!(webhook(URL, "short").check_for(&Environment::Local).is_err());
    assert!(
        webhook("http://hooks.example.test", SECRET)
            .check_for(&Environment::Production)
            .is_err()
    );
    assert!(
        webhook("http://localhost:9000/hook", SECRET)
            .check_for(&Environment::Local)
            .is_ok()
    );
}

#[laravel::test(app = common::create)]
async fn the_relay_runs_every_minute(app: Application) {
    app.command("schedule:list")
        .await
        .assert_successful()
        .assert_output_contains("relay");
}

#[laravel::test(app = delivering)]
async fn the_status_names_what_is_held_back_and_what_was_set_aside(app: Application) {
    app.freeze_time();
    leave_event("maju-jaya", "E-001").await;
    let _http = client::fake().with(URL, client::sequence().push(500).push(500));

    app.command("outbox:status")
        .await
        .assert_successful()
        .assert_output_contains("maju-jaya: 1 menunggu, 0 disisihkan");

    events::relay().await.unwrap();
    let event_id = outbox("maju-jaya").await[0].event_id.clone();

    app.command("outbox:status")
        .await
        .assert_successful()
        .assert_output_contains(&format!(
            "tertahan {event_id} hrms.employee.created.v1: 1 percobaan, the receiver answered HTTP 500"
        ));

    common::in_tenant("maju-jaya", async || {
        update!(OutboxEvent::query().filter(OutboxEvent::subject.eq("E-001")) { attempts: 9 })
            .await
            .unwrap();
    })
    .await;
    app.travel(2.minutes());
    events::relay().await.unwrap();

    // Something set aside waits for a person, so the command fails and a monitor notices.
    app.command("outbox:status")
        .await
        .assert_failed()
        .assert_output_contains("maju-jaya: 0 menunggu, 1 disisihkan")
        .assert_output_contains(&format!("disisihkan {event_id} hrms.employee.created.v1: 10 percobaan"));
}
