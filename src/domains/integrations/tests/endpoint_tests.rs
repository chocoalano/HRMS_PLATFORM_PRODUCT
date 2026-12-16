//! The accounting endpoint and the queue through their pages: who may open them, that the secret
//! is kept and never shown again, what an address may be, and how a test of it is signed.

use laravel::db;
use laravel::http::client;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use super::delivery_tests::{RECEIVER, SECRET, delivery, enqueue, office, receiver, run_after};
use crate::domains::integrations::{DeliveryStatus, signature};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::access::permission;
use crate::shared::events::OutboxEvent;
use crate::testing::fixtures::workforce::Person;
use crate::testing::fixtures::{create, in_tenant, platform};

const PAGE: &str = "/integrations/accounting";

async fn everything_written() -> String {
    in_tenant("maju-jaya", async || {
        let audit = AuditEvent::query().get().await.unwrap();
        let outbox = OutboxEvent::query().get().await.unwrap();
        format!(
            "{}{}",
            audit
                .iter()
                .map(|event| format!("{} {:?} {:?}", event.action, event.subject, event.meta.0))
                .collect::<String>(),
            outbox
                .iter()
                .map(|event| format!("{} {:?}", event.name, event.payload.0))
                .collect::<String>(),
        )
    })
    .await
}

async fn kept_secret() -> Vec<String> {
    in_tenant("maju-jaya", async || {
        db::query!("SELECT signing_secret FROM accounting_endpoints")
            .select()
            .await
            .unwrap()
            .into_iter()
            .map(|row| row.try_get("signing_secret").unwrap())
            .collect()
    })
    .await
}

#[laravel::test(app = create)]
async fn only_someone_who_manages_the_integrations_may_open_or_change_anything(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    // Payroll's own permissions are not enough: this sends salary data out of the application.
    let finance = Person::with(
        &app,
        &platform,
        "sub-sari",
        &[
            permission::PAYROLL_MANAGE,
            permission::PAYROLL_LOCK,
            permission::SELF_VIEW,
        ],
    )
    .await;
    let body = json!({ "url": RECEIVER, "signing_secret": SECRET, "active": true });

    finance.get(&app, PAGE).await.assert_status(403);
    finance.put(&app, PAGE, body).await.assert_status(403);
    finance
        .post(&app, "/integrations/accounting/test", json!({}))
        .await
        .assert_status(403);
    finance.get(&app, "/integrations/deliveries").await.assert_status(403);
    finance
        .post(&app, "/integrations/deliveries/1/resend", json!({}))
        .await
        .assert_status(403);
}

#[laravel::test(app = create)]
async fn the_secret_is_sealed_in_the_database_and_never_shown_or_written_down_again(app: Application) {
    let person = office(&app, true).await;

    let page = person.get(&app, PAGE).await;
    page.assert_ok();
    let endpoint = page.assert_inertia().prop("endpoint").cloned().unwrap();
    assert_eq!(
        (endpoint["url"].as_str(), endpoint["active"].as_bool()),
        (Some(RECEIVER), Some(true))
    );
    assert_eq!(endpoint["has_secret"], true);
    assert!(!page.text().contains(SECRET), "the page gave the secret back");

    // At rest it is not the text that was given.
    let stored = kept_secret().await;
    assert_eq!(stored.len(), 1);
    assert!(!stored[0].contains(SECRET), "stored as it was written");
    // And it reaches neither the audit trail nor the events.
    let written = everything_written().await;
    assert!(written.contains("integrations.endpoint_saved") && written.contains("akuntansi.example.test"));
    assert!(!written.contains(SECRET));
    assert!(
        !written.contains("hrms/events"),
        "the audit keeps the host, not the path"
    );
}

#[laravel::test(app = create)]
async fn a_form_with_a_secret_that_fails_does_not_send_it_back_to_the_page(app: Application) {
    let person = office(&app, true).await;
    let secret = "sebuah-rahasia-baru-yang-panjang-sekali";

    person
        .put(
            &app,
            PAGE,
            json!({ "url": "http://akuntansi.example.test/x", "signing_secret": secret }),
        )
        .await
        .assert_redirect_back_with_errors(&["url"]);
    let page = person.get(&app, PAGE).await;
    page.assert_ok();
    assert!(!page.text().contains(secret), "flashed back as old input");
    assert!(!everything_written().await.contains(secret));
}

#[laravel::test(app = create)]
async fn a_blank_secret_keeps_the_one_saved_and_a_new_one_signs_from_then_on(app: Application) {
    let person = office(&app, true).await;

    person
        .put(
            &app,
            PAGE,
            json!({ "url": "https://akuntansi.example.test/baru", "signing_secret": "", "active": true }),
        )
        .await
        .assert_redirect_back_without_errors();
    let fake = receiver(client::sequence().when_empty(client::response().status(200)));
    enqueue("k-1").await;
    run_after(&app, 0).await;
    let first = &fake.sent()[0];
    assert_eq!(first.url(), "https://akuntansi.example.test/baru");
    let timestamp = first.header("x-hrms-timestamp").unwrap();
    assert_eq!(
        first.header("x-hrms-signature").unwrap(),
        signature(SECRET, timestamp, first.body())
    );

    let renewed = "rahasia-pengganti-yang-juga-panjang-01";
    person
        .put(
            &app,
            PAGE,
            json!({ "url": RECEIVER, "signing_secret": renewed, "active": true }),
        )
        .await
        .assert_redirect_back_without_errors();
    enqueue("k-2").await;
    run_after(&app, 0).await;
    let second = &fake.sent()[1];
    let timestamp = second.header("x-hrms-timestamp").unwrap();
    assert_eq!(
        second.header("x-hrms-signature").unwrap(),
        signature(renewed, timestamp, second.body())
    );
    assert_ne!(
        second.header("x-hrms-signature").unwrap(),
        signature(SECRET, timestamp, second.body())
    );
    assert!(!everything_written().await.contains(renewed));
}

#[laravel::test(app = create)]
async fn the_address_and_the_secret_are_checked(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let person = Person::with(&app, &platform, "sub-sari", &[permission::INTEGRATIONS_MANAGE]).await;
    let put = async |body: Value| person.put(&app, PAGE, body).await;

    // The first time a secret is needed, and a short one is no secret.
    put(json!({ "url": RECEIVER }))
        .await
        .assert_redirect_back_with_errors(&["signing_secret"]);
    put(json!({ "url": RECEIVER, "signing_secret": "pendek" }))
        .await
        .assert_redirect_back_with_errors(&["signing_secret"]);
    for url in [
        "http://akuntansi.example.test/hook",
        "http://localhost.penyerang.test/hook",
        "http://localhost@penyerang.test/hook",
        "https://pengguna:sandi@akuntansi.example.test/hook",
        "ftp://akuntansi.example.test/hook",
        "javascript:alert(1)",
        "bukan alamat",
    ] {
        put(json!({ "url": url, "signing_secret": SECRET }))
            .await
            .assert_redirect_back_with_errors(&["url"]);
    }
    assert!(kept_secret().await.is_empty());
    // A machine on the developer's own computer may be called without https where it is not production.
    put(json!({ "url": "http://localhost:9000/hook", "signing_secret": SECRET }))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(kept_secret().await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_test_sends_a_signed_ping_and_keeps_how_it_went(app: Application) {
    let person = office(&app, true).await;
    let fake = receiver(
        client::sequence()
            .push(client::response().status(200))
            .push(client::response().status(503)),
    );

    person
        .post(&app, "/integrations/accounting/test", json!({}))
        .await
        .assert_redirect_back_without_errors();
    let ping = &fake.sent()[0];
    assert_eq!(ping.header("x-hrms-event"), Some("hrms.integrations.ping.v1"));
    let timestamp = ping.header("x-hrms-timestamp").unwrap();
    assert_eq!(
        ping.header("x-hrms-signature").unwrap(),
        signature(SECRET, timestamp, ping.body())
    );
    let endpoint = person
        .get(&app, PAGE)
        .await
        .assert_inertia()
        .prop("endpoint")
        .cloned()
        .unwrap();
    assert_eq!(endpoint["last_test_status"], 200);

    // A test is one call: a failure is shown as it is and nothing is queued for later.
    person
        .post(&app, "/integrations/accounting/test", json!({}))
        .await
        .assert_redirect_back_without_errors();
    let endpoint = person
        .get(&app, PAGE)
        .await
        .assert_inertia()
        .prop("endpoint")
        .cloned()
        .unwrap();
    assert_eq!(endpoint["last_test_status"], 503);
    assert_eq!(fake.sent().len(), 2);
    assert!(!everything_written().await.contains(SECRET));
}

#[laravel::test(app = create)]
async fn a_test_without_an_endpoint_says_so(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let person = Person::with(&app, &platform, "sub-sari", &[permission::INTEGRATIONS_MANAGE]).await;

    person
        .post(&app, "/integrations/accounting/test", json!({}))
        .await
        .assert_redirect_back_with_errors(&["url"]);
}

#[laravel::test(app = create)]
async fn the_queue_lists_what_failed_and_a_person_sends_it_again(app: Application) {
    let person = office(&app, true).await;
    let fake = receiver(client::sequence().when_empty(client::response().status(500).body("jangan-tampilkan-ini")));
    enqueue("k-1").await;
    run_after(&app, 0).await;
    for wait in [1, 5, 30, 120, 720] {
        run_after(&app, wait).await;
    }
    assert_eq!(delivery("k-1").await.status, DeliveryStatus::Failed);
    assert_eq!(fake.sent().len(), 6);

    // The day has gone by, so the person signs in again.
    let platform = platform();
    let _web = platform.serve();
    drop(person);
    let person = Person::with(&app, &platform, "sub-sari", &[permission::INTEGRATIONS_MANAGE]).await;
    let page = person.get(&app, "/integrations/deliveries").await;
    page.assert_ok();
    let inertia = page.assert_inertia();
    assert_eq!(
        (inertia.prop("failed").cloned(), inertia.prop("pending").cloned()),
        (Some(json!(1)), Some(json!(0)))
    );
    let row = inertia.prop("deliveries").cloned().unwrap()[0].clone();
    assert_eq!(
        (
            row["status"].as_str(),
            row["attempts"].as_u64(),
            row["last_status"].as_i64()
        ),
        (Some("failed"), Some(6), Some(500))
    );
    assert!(!page.text().contains("jangan-tampilkan-ini") && !page.text().contains(SECRET));
    let id = row["id"].as_u64().unwrap();

    let ok = receiver(client::sequence().push(client::response().status(200)));
    person
        .post(&app, &format!("/integrations/deliveries/{id}/resend"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(delivery("k-1").await.status, DeliveryStatus::Pending);
    assert_eq!(run_after(&app, 0).await.accepted, 1);
    assert_eq!(ok.sent().len(), 1);
    // Sent again only while it is failed.
    person
        .post(&app, &format!("/integrations/deliveries/{id}/resend"), json!({}))
        .await
        .assert_redirect_back_with_errors(&["delivery"]);
    person
        .post(&app, "/integrations/deliveries/9999/resend", json!({}))
        .await
        .assert_redirect_back_with_errors(&["delivery"]);
}
