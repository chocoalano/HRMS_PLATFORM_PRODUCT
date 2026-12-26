//! How the connections to other systems are doing: when a queue is too long to be well, what share of
//! the last day's tries failed and how long they took, what is not set up at all, what the platform
//! alone knows, and how long the machines have been silent.

use std::sync::Arc;

use laravel::db::query;
use laravel::model::{create as insert, update};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::json;
use sso_sas::testing::FakePlatform;

use super::delivery_tests;
use super::subscription_tests::{URL_A, office, person, register, variables};
use super::webhook_delivery_tests::publish;
use crate::domains::attendance::{self, Machine, MachineRepository, Ports};
use crate::domains::integrations::application::ports::{
    Answering, InboundConsumer, InboundConsumers, InboxPorts, WebhookPorts,
};
use crate::domains::integrations::domain::NewInbox;
use crate::domains::integrations::domain::health::{
    HealthStatus as Status, Sample, Seen, assess, assess_machines, error_percent, error_status, freshness_status,
    latency, percentile, platform_managed, queue_status,
};
use crate::domains::integrations::domain::repositories::{InboxRepository, WebhookRepository};
use crate::domains::integrations::domain::webhook_delivery::NewWebhook;
use crate::domains::integrations::infrastructure::records::{
    AccountingDelivery, AccountingEndpoint, InboxEventRow, IntegrationSubscription, WebhookDeliveryRow,
};
use crate::domains::integrations::{
    Connection, ConnectionKind, Consumed, Health, HealthRefusal, health_ports, inbox_ports, read_health,
    webhook_ports_with,
};
use crate::shared::auth::User;
use crate::shared::events::{self, Discard, OutboxEvent};
use crate::shared::notifications::{self, Notice, mailer_delivers};
use crate::shared::tenancy::{Tenant, TenantScope, TenantUser};
use crate::testing::fixtures::workforce::tenant;
use crate::testing::fixtures::{self as common, create, in_tenant, tenant_id};

const GLOBAL: &str = "https://platform.example.test/events";
const GLOBAL_SECRET: &str = "rahasia-webhook-platform-000001";

/// The platform's own webhook has an address.
pub fn delivering() -> Application {
    common::configure(&FakePlatform::new())
        .with_env("HRMS_WEBHOOK_URL", GLOBAL)
        .with_env("HRMS_WEBHOOK_SECRET", GLOBAL_SECRET)
        .create()
}

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn noon() -> Timestamp {
    at("2026-12-14T02:00:00Z")
}

fn now() -> Timestamp {
    laravel::now().timestamp()
}

async fn here<T>(work: impl AsyncFnOnce(Tenant) -> T) -> T {
    in_tenant("maju-jaya", async || work(tenant().await).await).await
}

async fn health_as(sub: &str) -> Result<Health, HealthRefusal> {
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person(sub).await);
        read_health::read(&health_ports(), &tenant, &actor).await.unwrap()
    })
    .await
}

async fn health() -> Health {
    health_as("sub-sari").await.expect("allowed")
}

fn find<'a>(health: &'a Health, key: &str) -> &'a Connection {
    health
        .connections
        .iter()
        .find(|connection| connection.key == key)
        .unwrap_or_else(|| panic!("no connection `{key}` in {:?}", health.connections))
}

fn waiting_for(seconds: i64) -> Sample {
    Sample {
        configured: true,
        oldest_waiting_at: Some(noon() - seconds.seconds()),
        ..Sample::default()
    }
}

fn judged(sample: &Sample) -> Connection {
    assess(noon(), "outbox", ConnectionKind::Outbox, "Webhook platform", sample)
}

// The verdicts, without a database.

#[test]
fn queue_age_thresholds() {
    let table = [
        (0, Status::Healthy),
        (60, Status::Healthy),
        (14 * 60, Status::Healthy),
        // More than fifteen minutes, not fifteen.
        (15 * 60, Status::Healthy),
        (15 * 60 + 1, Status::Degraded),
        (16 * 60, Status::Degraded),
        (60 * 60, Status::Degraded),
        (60 * 60 + 1, Status::Failed),
        (61 * 60, Status::Failed),
        (24 * 3600, Status::Failed),
    ];

    for (seconds, expected) in table {
        let connection = judged(&waiting_for(seconds));
        assert_eq!(connection.status, expected, "waiting {seconds} seconds");
        assert_eq!(connection.oldest_waiting_seconds, Some(seconds));
        assert_eq!(queue_status(Some(seconds)), expected);
    }
    // Nothing waits.
    assert_eq!(queue_status(None), Status::Healthy);
    let idle = judged(&Sample {
        configured: true,
        ..Sample::default()
    });
    assert_eq!((idle.status, idle.oldest_waiting_seconds), (Status::Healthy, None));
    // A clock that is ahead does not make a negative wait.
    let ahead = judged(&Sample {
        configured: true,
        oldest_waiting_at: Some(noon() + 5.minutes()),
        ..Sample::default()
    });
    assert_eq!(ahead.oldest_waiting_seconds, Some(0));
}

#[test]
fn error_rate_thresholds() {
    // (errors, tried)
    let table = [
        (0, 0, Status::Healthy),
        (0, 20, Status::Healthy),
        (10, 100, Status::Healthy),
        (11, 100, Status::Degraded),
        (1, 3, Status::Degraded),
        (50, 100, Status::Degraded),
        (51, 100, Status::Failed),
        (2, 3, Status::Failed),
        (1, 1, Status::Failed),
    ];

    for (errors, tried, expected) in table {
        assert_eq!(error_status(errors, tried), expected, "{errors} of {tried}");
        let sample = Sample {
            configured: true,
            tried,
            errors,
            ..Sample::default()
        };
        assert_eq!(judged(&sample).status, expected, "{errors} of {tried}");
    }
    assert_eq!(error_percent(0, 0), None);
    assert_eq!(error_percent(1, 3), Some(33.3));
    assert_eq!(error_percent(5, 20), Some(25.0));
    assert_eq!(error_percent(2, 3), Some(66.7));
    assert_eq!(error_percent(0, 4), Some(0.0));
}

#[test]
fn percentiles_by_nearest_rank() {
    let hundred: Vec<i32> = (1..=100).collect();

    assert_eq!(percentile(&[], 50), None);
    assert_eq!(percentile(&[7], 50), Some(7));
    assert_eq!(percentile(&[7], 95), Some(7));
    assert_eq!(percentile(&hundred, 50), Some(50));
    assert_eq!(percentile(&hundred, 95), Some(95));
    assert_eq!(percentile(&hundred, 100), Some(100));
    // Twenty values: the tenth, and the nineteenth.
    let twenty: Vec<i32> = (1..=20).map(|n| n * 10).collect();
    assert_eq!(percentile(&twenty, 50), Some(100));
    assert_eq!(percentile(&twenty, 95), Some(190));
    // Ten: the fifth, and the tenth.
    let ten: Vec<i32> = (1..=10).collect();
    assert_eq!(percentile(&ten, 50), Some(5));
    assert_eq!(percentile(&ten, 95), Some(10));
    // Three: the second, and the third.
    assert_eq!(percentile(&[1, 2, 3], 50), Some(2));
    assert_eq!(percentile(&[1, 2, 3], 95), Some(3));

    // They are found whatever the order the latencies come in.
    let shuffled = [90, 10, 50, 30, 70, 20, 100, 60, 40, 80];
    let found = latency(&shuffled).expect("latencies");
    assert_eq!((found.p50_ms, found.p95_ms), (50, 100));
    assert!(latency(&[]).is_none());
}

#[test]
fn machine_silence_thresholds() {
    let table = [
        (Some(0), Status::Healthy),
        (Some(60 * 60), Status::Healthy),
        (Some(60 * 60 + 1), Status::Degraded),
        (Some(24 * 3600), Status::Degraded),
        (Some(24 * 3600 + 1), Status::Failed),
        // Never heard from: it may only be new.
        (None, Status::Degraded),
    ];

    for (silent, expected) in table {
        assert_eq!(freshness_status(silent), expected, "{silent:?}");
        let machine = Seen {
            name: "Pintu depan".to_owned(),
            last_seen_at: silent.map(|seconds| noon() - seconds.seconds()),
        };
        assert_eq!(assess_machines(noon(), &[machine]).status, expected, "{silent:?}");
    }
}

#[test]
fn the_worst_machine_sets_the_verdict_and_the_longest_silence_is_shown() {
    let seen = |name: &str, silent: Option<i64>| Seen {
        name: name.to_owned(),
        last_seen_at: silent.map(|seconds| noon() - seconds.seconds()),
    };

    let mixed = assess_machines(
        noon(),
        &[seen("A", Some(60)), seen("B", Some(2 * 3600)), seen("C", Some(300))],
    );
    assert_eq!(mixed.status, Status::Degraded);
    assert_eq!(mixed.freshness_seconds, Some(2 * 3600));
    assert_eq!(mixed.last_success_at, Some(noon() - 60.seconds()));
    assert_eq!(mixed.known[0].count, 3);
    // One that is long gone is failed, whatever the others do.
    let gone = assess_machines(noon(), &[seen("A", Some(60)), seen("B", Some(30 * 3600))]);
    assert_eq!(gone.status, Status::Failed);
    // One never heard from is the longest silent: no number says how long.
    let never = assess_machines(noon(), &[seen("A", Some(60)), seen("B", None)]);
    assert_eq!((never.status, never.freshness_seconds), (Status::Degraded, None));
    // Nothing to hear from.
    assert_eq!(assess_machines(noon(), &[]).status, Status::NotConfigured);
}

#[test]
fn a_connection_that_is_not_set_up_is_not_judged() {
    // However much is wrong with what there is, it is not set up.
    let sample = Sample {
        configured: false,
        oldest_waiting_at: Some(noon() - 5.hours()),
        tried: 10,
        errors: 10,
        latencies_ms: vec![100],
        last_success_at: Some(noon()),
    };
    let connection = judged(&sample);

    assert_eq!(connection.status, Status::NotConfigured);
    assert_eq!(
        (connection.tried, connection.errors, connection.oldest_waiting_seconds),
        (0, 0, None)
    );
    assert!(connection.latency.is_none() && connection.last_success_at.is_none());
    assert_eq!(Status::NotConfigured.label(), "Belum dikonfigurasi");
}

#[test]
fn only_a_mailer_that_delivers_is_set_up() {
    for delivers in ["smtp", "ses", "postmark", "SMTP", " smtp "] {
        assert!(mailer_delivers(delivers), "{delivers}");
    }
    for keeps in ["log", "LOG", " log ", "array", "", "  "] {
        assert!(!mailer_delivers(keeps), "{keeps:?}");
    }
}

// What is read.

#[laravel::test(app = create)]
async fn unconfigured_connection_is_reported_as_not_configured_not_healthy(app: Application) {
    office(&app).await;
    app.swap(InboundConsumers(vec![]));

    let health = health().await;

    for key in ["outbox", "subscriptions", "accounting", "inbox", "machines", "email"] {
        let connection = find(&health, key);
        assert_eq!(connection.status, Status::NotConfigured, "{key}");
        assert_eq!(
            (connection.tried, connection.errors, connection.oldest_waiting_seconds),
            (0, 0, None),
            "{key}"
        );
        assert!(
            connection.latency.is_none() && connection.last_success_at.is_none(),
            "{key}"
        );
    }
    // Nothing is judged, so nothing is called well either.
    assert_eq!(health.worst(), Status::Healthy);
    assert_eq!(health.at, now());
    assert!(
        health
            .connections
            .iter()
            .all(|connection| connection.status != Status::Healthy)
    );
}

#[laravel::test(app = delivering)]
async fn what_is_set_up_and_untroubled_is_healthy(app: Application) {
    // The accounting endpoint is on.
    delivery_tests::office(&app, true).await;
    register(URL_A, &["hrms.employee.*"]).await;
    app.swap(InboundConsumers(vec![Arc::new(Heard)]));
    machine("Pintu depan", Some(minutes_ago(5)), false).await;

    let health = health().await;

    for key in ["outbox", "accounting", "inbox", "machines"] {
        assert_eq!(find(&health, key).status, Status::Healthy, "{key}");
    }
    let subscriptions: Vec<&Connection> = health
        .connections
        .iter()
        .filter(|connection| connection.kind == ConnectionKind::Subscription)
        .collect();
    assert_eq!(subscriptions.len(), 1);
    assert_eq!(subscriptions[0].status, Status::Healthy);
    assert!(subscriptions[0].key.starts_with("subscription:"));
    assert_eq!(subscriptions[0].name, "Gudang data");
    // Email is only logged in tests: not set up, however quiet.
    assert_eq!(find(&health, "email").status, Status::NotConfigured);
    assert_eq!(health.worst(), Status::Healthy);
}

#[laravel::test(app = create)]
async fn an_accounting_endpoint_that_is_switched_off_is_not_set_up(app: Application) {
    delivery_tests::office(&app, false).await;

    assert_eq!(find(&health().await, "accounting").status, Status::NotConfigured);
}

#[laravel::test(app = create)]
async fn a_subscription_that_is_switched_off_is_not_watched(app: Application) {
    office(&app).await;
    let on = register(URL_A, &["hrms.employee.*"]).await;
    let off = register("https://penerima-b.example.test/hook", &["hrms.employee.*"]).await;
    super::subscription_tests::switch(off.id, false)
        .await
        .expect("switched");

    let health = health().await;

    let keys: Vec<&str> = health
        .connections
        .iter()
        .filter(|connection| connection.kind == ConnectionKind::Subscription)
        .map(|connection| connection.key.as_str())
        .collect();
    assert_eq!(keys, vec![format!("subscription:{}", on.id)]);
}

#[laravel::test(app = create)]
async fn only_a_person_who_manages_integrations_may_look(app: Application) {
    office(&app).await;

    assert!(matches!(health_as("sub-budi").await, Err(HealthRefusal::NotAllowed)));
    assert!(health_as("sub-sari").await.is_ok());
}

fn minutes_ago(minutes: i64) -> String {
    (now() - minutes.minutes()).to_string()
}

// What the last day's tries say.

async fn tried(subscription: u64, status: &str, silent_for: i64, latency_ms: Option<i32>) -> u64 {
    here(async |tenant| {
        let scope = TenantScope::of(&tenant);
        let new = NewWebhook {
            subscription_id: subscription,
            event_id: laravel::str::uuid().to_string(),
            event_name: "hrms.employee.created.v1".to_owned(),
            body: "{}".to_owned(),
            correlation_id: None,
        };
        let ports = webhook_ports_with(false, variables());
        assert!(ports.webhooks().add(scope, &new).await.unwrap());
        let id = WebhookDeliveryRow::query()
            .filter(WebhookDeliveryRow::event_id.eq(new.event_id.clone()))
            .first()
            .await
            .unwrap()
            .unwrap()
            .id;
        let at = now() - silent_for.minutes();
        update!(WebhookDeliveryRow::query().filter(WebhookDeliveryRow::id.eq(id)) {
            status: status.to_owned(),
            attempts: 1,
            last_attempt_at: Some(at),
            last_latency_ms: latency_ms,
            accepted_at: (status == "accepted").then_some(at),
            failed_at: (status == "failed").then_some(at),
            created_at: at,
        })
        .await
        .unwrap();

        id
    })
    .await
}

#[laravel::test(app = create)]
async fn error_rate_and_latency_percentiles_from_the_last_24_hours(app: Application) {
    office(&app).await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    // Twenty tries half an hour ago: fifteen accepted, three given up on, two waiting for another try.
    for n in 1..=20 {
        let status = match n {
            1..=15 => "accepted",
            16..=18 => "failed",
            _ => "pending",
        };
        tried(subscription, status, 30 + i64::from(n), Some(n * 10)).await;
    }
    // Yesterday's tries, which neither count nor time anything.
    for _ in 0..5 {
        tried(subscription, "failed", 25 * 60, Some(9999)).await;
    }

    let health = health().await;
    let connection = find(&health, &format!("subscription:{subscription}"));

    assert_eq!((connection.tried, connection.errors), (20, 5));
    assert_eq!(connection.error_percent, Some(25.0));
    let latency = connection.latency.expect("latencies");
    assert_eq!((latency.p50_ms, latency.p95_ms), (100, 190));
    assert_eq!(connection.status, Status::Degraded);
    // The newest acceptance.
    assert_eq!(connection.last_success_at, Some(now() - 31.minutes()));
    // The oldest try still waiting was made fifty minutes ago, and more than fifteen minutes is too long.
    assert_eq!(connection.oldest_waiting_seconds, Some(50 * 60));
}

#[laravel::test(app = create)]
async fn a_subscription_that_fails_most_of_the_time_has_failed(app: Application) {
    office(&app).await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    tried(subscription, "accepted", 10, Some(80)).await;
    tried(subscription, "failed", 10, Some(500)).await;
    tried(subscription, "failed", 10, None).await;

    let connection = find(&health().await, &format!("subscription:{subscription}")).clone();

    assert_eq!((connection.tried, connection.errors), (3, 2));
    assert_eq!(connection.error_percent, Some(66.7));
    assert_eq!(connection.status, Status::Failed);
    // The try that was never timed leaves the percentiles to those that were.
    let latency = connection.latency.expect("latencies");
    assert_eq!((latency.p50_ms, latency.p95_ms), (80, 500));
}

#[laravel::test(app = create)]
async fn a_subscription_whose_oldest_delivery_waits_too_long_is_degraded(app: Application) {
    office(&app).await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    // Waiting for an hour and a minute, and a newer one that waits for ten minutes.
    tried(subscription, "pending", 61, None).await;
    tried(subscription, "pending", 10, None).await;

    let connection = find(&health().await, &format!("subscription:{subscription}")).clone();

    assert_eq!(connection.oldest_waiting_seconds, Some(61 * 60));
    // Both were tried within the day and neither was accepted: failing as well as waiting.
    assert_eq!(connection.status, Status::Failed);
}

// The platform's own webhook.

#[laravel::test(app = delivering)]
async fn the_outbox_counts_what_waits_what_went_and_what_was_given_up(app: Application) {
    office(&app).await;
    publish_as_event("E-001", 16, None, None).await;
    publish_as_event("E-002", 3 * 60, Some(120), None).await;
    publish_as_event("E-003", 3 * 60, Some(90), None).await;
    publish_as_event("E-004", 3 * 60, None, Some(120)).await;
    // Given up on yesterday, and given up on today but set aside by a person: neither is a failure now.
    publish_as_event("E-005", 30 * 60, None, Some(25 * 60)).await;
    let aside = publish_as_event("E-006", 3 * 60, None, Some(100)).await;
    here(async |tenant| {
        let by = Discard {
            reason: "Dibuang".to_owned(),
            actor_sub: "sub-sari".to_owned(),
        };
        events::discard_event(TenantScope::of(&tenant), aside, &by)
            .await
            .unwrap()
            .expect("set aside");
    })
    .await;

    let connection = find(&health().await, "outbox").clone();

    assert_eq!(connection.oldest_waiting_seconds, Some(16 * 60));
    assert_eq!((connection.tried, connection.errors), (3, 1));
    assert_eq!(connection.error_percent, Some(33.3));
    assert_eq!(connection.last_success_at, Some(now() - 90.minutes()));
    assert_eq!(connection.status, Status::Degraded);
    assert!(connection.latency.is_none());
}

/// An event that happened `age` minutes ago, published or given up on `published` and `failed`
/// minutes ago.
async fn publish_as_event(subject: &str, age: i64, published: Option<i64>, failed: Option<i64>) -> u64 {
    publish(subject).await;
    here(async |tenant| {
        let id = events::latest_id(TenantScope::of(&tenant)).await.unwrap();
        update!(OutboxEvent::query().filter(OutboxEvent::id.eq(id)) {
            occurred_at: now() - age.minutes(),
            published_at: published.map(|minutes| now() - minutes.minutes()),
            failed_at: failed.map(|minutes| now() - minutes.minutes()),
        })
        .await
        .unwrap();

        id
    })
    .await
}

// Accounting.

#[laravel::test(app = create)]
async fn accounting_deliveries_keep_how_long_the_last_try_took(app: Application) {
    use crate::domains::integrations::DeliveryStatus;
    delivery_tests::office(&app, true).await;
    let fake = delivery_tests::receiver(
        laravel::http::client::sequence()
            .push(
                laravel::http::client::response()
                    .status(200)
                    .json(json!({ "ok": true })),
            )
            .push(laravel::http::client::response().status(500).body("x")),
    );

    assert!(delivery_tests::enqueue("kunci-1").await);
    assert_eq!(delivery_tests::run_after(&app, 0).await.accepted, 1);
    assert!(delivery_tests::enqueue("kunci-2").await);
    assert_eq!(delivery_tests::run_after(&app, 0).await.retrying, 1);
    assert_eq!(fake.sent().len(), 2);

    let rows = here(async |tenant| {
        AccountingDelivery::query()
            .filter(AccountingDelivery::tenant_id.eq(tenant.id))
            .order_by(AccountingDelivery::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await;
    // Both were called, an answer of 200 and one of 500, and both took some time to answer.
    assert_eq!(rows[0].status, DeliveryStatus::Accepted);
    assert!(
        rows[0].last_latency_ms.is_some_and(|ms| ms >= 0),
        "{:?}",
        rows[0].last_latency_ms
    );
    assert_eq!(rows[1].status, DeliveryStatus::Pending);
    assert_eq!(rows[1].last_status, Some(500));
    assert!(
        rows[1].last_latency_ms.is_some_and(|ms| ms >= 0),
        "{:?}",
        rows[1].last_latency_ms
    );

    // One that was called off since is nobody's failure, and is not counted among the tries.
    assert!(delivery_tests::enqueue("kunci-3").await);
    let called_off = rows[1].id;
    here(async |tenant| {
        update!(AccountingDelivery::query().filter(AccountingDelivery::tenant_id.eq(tenant.id) & AccountingDelivery::id.gt(called_off)) {
            status: DeliveryStatus::Cancelled,
            last_attempt_at: Some(now()),
        })
        .await
        .unwrap();
    })
    .await;

    // The health of the endpoint is made of them.
    let connection = find(&health().await, "accounting").clone();
    assert_eq!((connection.tried, connection.errors), (2, 1));
    assert!(connection.latency.is_some());
    assert_eq!(connection.status, Status::Degraded);
}

#[laravel::test(app = create)]
async fn a_delivery_that_called_nothing_has_no_latency(app: Application) {
    delivery_tests::office(&app, true).await;
    assert!(delivery_tests::enqueue("kunci-1").await);
    // The endpoint is switched off between making the delivery and sending it.
    here(async |tenant| {
        update!(AccountingEndpoint::query().filter(AccountingEndpoint::tenant_id.eq(tenant.id)) { active: false })
            .await
            .unwrap();
    })
    .await;

    assert_eq!(delivery_tests::run_after(&app, 0).await.retrying, 1);

    let row = here(async |tenant| {
        AccountingDelivery::query()
            .filter(AccountingDelivery::tenant_id.eq(tenant.id))
            .first()
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    assert_eq!(row.last_latency_ms, None);
}

// The inbox.

/// A consumer with a secret, which is what makes the inbox set up.
struct Heard;

impl InboundConsumer for Heard {
    fn name(&self) -> &'static str {
        "esign"
    }

    fn provider(&self) -> &'static str {
        "simulasi"
    }

    fn secret(&self) -> String {
        "rahasia-penerima-masuk-0000000001".to_owned()
    }

    fn addressee(&self, _content: &[u8]) -> Option<String> {
        None
    }

    fn consume<'a>(&'a self, _tenant: &'a Tenant, _event_id: &'a str, _content: &'a str) -> Answering<'a, Consumed> {
        Box::pin(async { Ok(Consumed::Applied) })
    }
}

async fn inbox_event(event_id: &str, status: &str, received_ago: i64, attempted_ago: Option<i64>) {
    here(async |tenant| {
        let new = NewInbox {
            consumer: "esign".to_owned(),
            provider: "simulasi".to_owned(),
            event_id: event_id.to_owned(),
            payload: "{}".to_owned(),
            correlation_id: "rantai".to_owned(),
        };
        let ports = inbox_ports();
        let id = ports
            .inbox()
            .add(TenantScope::of(&tenant), &new, now())
            .await
            .unwrap()
            .expect("stored");
        update!(InboxEventRow::query().filter(InboxEventRow::id.eq(id)) {
            status: status.to_owned(),
            received_at: now() - received_ago.minutes(),
            last_attempt_at: attempted_ago.map(|minutes| now() - minutes.minutes()),
            processed_at: (status == "processed").then(|| now() - received_ago.minutes() + 1.minutes()),
        })
        .await
        .unwrap();
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_inbox_counts_what_waits_what_was_processed_and_what_died(app: Application) {
    office(&app).await;
    app.swap(InboundConsumers(vec![Arc::new(Heard)]));
    // Waiting for twenty minutes; processed an hour ago; two that died this morning; and one from
    // two days ago that died, and does not count.
    inbox_event("evt-1", "received", 20, None).await;
    inbox_event("evt-2", "processed", 70, Some(60)).await;
    inbox_event("evt-3", "dead", 200, Some(180)).await;
    inbox_event("evt-4", "dead", 200, Some(170)).await;
    inbox_event("evt-5", "dead", 3000, Some(2900)).await;

    let connection = find(&health().await, "inbox").clone();

    assert_eq!(connection.oldest_waiting_seconds, Some(20 * 60));
    assert_eq!((connection.tried, connection.errors), (3, 2));
    assert_eq!(connection.error_percent, Some(66.7));
    assert_eq!(connection.status, Status::Failed);
    assert_eq!(connection.last_success_at, Some(now() - 69.minutes()));
    assert!(connection.latency.is_none());
}

#[laravel::test(app = create)]
async fn an_inbox_with_no_consumer_that_has_a_secret_is_not_set_up(app: Application) {
    office(&app).await;
    app.swap(InboundConsumers(vec![]));
    inbox_event("evt-1", "received", 120, None).await;

    let connection = find(&health().await, "inbox").clone();

    assert_eq!(connection.status, Status::NotConfigured);
    assert_eq!(connection.oldest_waiting_seconds, None);
}

// The machines.

async fn machine(name: &str, last_seen: Option<String>, archived: bool) {
    here(async |tenant| {
        // Through the machines' own repository, which keeps the secret encrypted as it should be.
        let kept = attendance::ports()
            .machines()
            .add(
                TenantScope::of(&tenant),
                Machine {
                    id: 0,
                    name: name.to_owned(),
                    site_id: 1,
                    secret: "rahasia".to_owned(),
                    last_seen_at: None,
                    archived: false,
                    push: None,
                },
            )
            .await
            .unwrap();
        let id = kept.id;
        let gone = archived.then(|| now().to_string());
        query!(
            "UPDATE attendance_machines SET last_seen_at = {last_seen}::timestamp, archived_at = {gone}::timestamp WHERE id = {id}"
        )
        .statement()
        .await
        .unwrap();
    })
    .await
}

#[laravel::test(app = create)]
async fn machine_freshness_uses_last_seen(app: Application) {
    office(&app).await;
    machine("Pintu depan", Some(minutes_ago(10)), false).await;
    machine("Gudang", Some(minutes_ago(125)), false).await;
    // A machine that was retired is nobody's worry, however long it has been silent.
    machine("Mesin lama", Some(minutes_ago(60 * 24 * 40)), true).await;

    let connection = find(&health().await, "machines").clone();

    assert_eq!(connection.status, Status::Degraded);
    assert_eq!(connection.freshness_seconds, Some(125 * 60));
    assert_eq!(connection.last_success_at, Some(now() - 10.minutes()));
    assert_eq!(connection.known[0].count, 2);
}

#[laravel::test(app = create)]
async fn a_machine_silent_for_more_than_a_day_has_failed_and_one_never_heard_from_is_degraded(app: Application) {
    office(&app).await;
    machine("Gudang", Some(minutes_ago(25 * 60)), false).await;
    assert_eq!(find(&health().await, "machines").status, Status::Failed);

    here(async |_| {
        query!("DELETE FROM attendance_machines").statement().await.unwrap();
    })
    .await;
    machine("Baru", None, false).await;

    let connection = find(&health().await, "machines").clone();
    assert_eq!(
        (connection.status, connection.freshness_seconds),
        (Status::Degraded, None)
    );
}

// The email.

#[laravel::test(app = create)]
async fn the_email_queue_counts_what_waits_what_went_and_what_failed(app: Application) {
    office(&app).await;
    here(async |tenant| {
        for n in 1..=4 {
            let key = format!("surat-{n}");
            let notice = Notice {
                key: &key,
                title: "Ada yang menunggu",
                link: Some("/approvals"),
            };
            notifications::deliver(&tenant, "sub-sari", &notice).await.unwrap();
        }
        let rows = notifications::Delivery::query()
            .filter(notifications::Delivery::tenant_id.eq(tenant.id))
            .order_by(notifications::Delivery::id.asc())
            .get()
            .await
            .unwrap();
        // One waits for twenty minutes, one went ten minutes ago, one was given up on, and one
        // waits for another try after failing.
        let set = async |id: u64, status: &str, attempts: i32, made: i64, sent: Option<i64>| {
            update!(notifications::Delivery::query().filter(notifications::Delivery::id.eq(id)) {
                status: status.to_owned(),
                attempts: attempts,
                created_at: now() - made.minutes(),
                updated_at: now() - made.minutes(),
                sent_at: sent.map(|minutes| now() - minutes.minutes()),
            })
            .await
            .unwrap();
        };
        set(rows[0].id, "queued", 0, 20, None).await;
        set(rows[1].id, "sent", 1, 12, Some(10)).await;
        set(rows[2].id, "failed", 5, 40, None).await;
        set(rows[3].id, "queued", 2, 90, None).await;

        let state = notifications::queue_state(&tenant, now() - 24.hours()).await.unwrap();

        // The oldest that waits is the one that has waited through two failures.
        assert_eq!(state.oldest_waiting_at, Some(now() - 90.minutes()));
        assert_eq!((state.sent, state.failed), (1, 2));
        assert_eq!(state.last_sent_at, Some(now() - 10.minutes()));
    })
    .await;
}

// The platform's accounts.

#[laravel::test(app = create)]
async fn sso_is_shown_as_platform_managed_with_known_counts_only(app: Application) {
    office(&app).await;
    here(async |tenant| {
        update!(User::query().filter(User::sub.eq("sub-budi")) { suspended: true })
            .await
            .unwrap();
        // Deleted, and suspended as well: counted once, as deleted.
        let gone = insert!(User {
            sub: "sub-ani",
            name: "Ani",
            email: "ani@example.test",
            suspended: true,
            deleted_at: Some(now()),
        })
        .await
        .unwrap();
        insert!(TenantUser {
            tenant_id: tenant.id,
            user_id: gone.id
        })
        .await
        .unwrap();
        // Of another organisation, and not listed for this one any more: not ours to count.
        let theirs = insert!(User {
            sub: "sub-lain",
            name: "Lain",
            email: "lain@example.test",
            suspended: true,
        })
        .await
        .unwrap();
        let sentosa = Tenant::first_or_create(
            Tenant::sso_tenant_id.eq(tenant_id("sentosa")),
            insert!(Tenant {
                name: "sentosa".to_owned(),
                ..
            }),
        )
        .await
        .unwrap();
        insert!(TenantUser {
            tenant_id: sentosa.id,
            user_id: theirs.id
        })
        .await
        .unwrap();
        let left = insert!(User {
            sub: "sub-pergi",
            name: "Pergi",
            email: "pergi@example.test",
            suspended: true,
        })
        .await
        .unwrap();
        insert!(TenantUser {
            tenant_id: tenant.id,
            user_id: left.id,
            revoked_at: Some(now())
        })
        .await
        .unwrap();
    })
    .await;

    let health = health().await;
    let sso = find(&health, "sso");

    assert_eq!((sso.status, sso.kind), (Status::Managed, ConnectionKind::Sso));
    let known: Vec<(&str, u64)> = sso.known.iter().map(|known| (known.label, known.count)).collect();
    assert_eq!(known, vec![("suspended", 1), ("deleted", 1)]);
    // Nothing is claimed of how it is doing.
    assert_eq!((sso.tried, sso.errors, sso.error_percent), (0, 0, None));
    assert!(sso.latency.is_none() && sso.last_success_at.is_none() && sso.freshness_seconds.is_none());
    assert_eq!(sso.oldest_waiting_seconds, None);
    // And it does not weigh on the verdict of the rest.
    assert_eq!(Status::Managed.label(), "Dikelola platform");
    let bare = platform_managed(0, 0);
    assert_eq!(bare.status, Status::Managed);
    assert_eq!(bare.known.iter().map(|known| known.count).sum::<u64>(), 0);
}

// Another organisation's rows.

#[laravel::test(app = delivering)]
async fn isolation(app: Application) {
    office(&app).await;
    app.swap(InboundConsumers(vec![Arc::new(Heard)]));
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    here(async |tenant| {
        let other = tenant.id + 1000;
        // Failing at everything, and of nobody's here: a subscription, deliveries, accounting, inbox,
        // outbox, a machine, and email.
        insert!(IntegrationSubscription {
            tenant_id: other,
            name: "Milik lain".to_owned(),
            url: URL_A.to_owned(),
            patterns: laravel::db::Json(vec!["*".to_owned()]),
            secret_kind: "env".to_owned(),
            active: true,
            failures: 0,
            receives_after: 0,
            created_by_sub: "lain".to_owned(),
        })
        .await
        .unwrap();
        for n in 0..4 {
            insert!(WebhookDeliveryRow {
                tenant_id: other,
                subscription_id: subscription,
                event_id: format!("lain-{n}"),
                event_name: "hrms.employee.created.v1".to_owned(),
                body: "{}".to_owned(),
                status: "failed".to_owned(),
                attempts: 6,
                resends: 0,
                last_attempt_at: Some(now()),
                last_latency_ms: Some(9999),
            })
            .await
            .unwrap();
        }
        query!(
            "INSERT INTO outbox_events (event_id, tenant_id, tenant_public_id, name, subject, payload, occurred_at, failed_at) \
             VALUES ('lain-1', {other}, 'lain', 'hrms.employee.created.v1', 'x', jsonb_build_object('a', 1), '2026-12-13 02:00:00', now())"
        )
        .statement()
        .await
        .unwrap();
        query!(
            "INSERT INTO attendance_machines (tenant_id, site_id, name, secret, last_seen_at, created_at, updated_at) \
             VALUES ({other}, 1, 'Mesin lain', 'x', '2020-01-01 00:00:00', now(), now())"
        )
        .statement()
        .await
        .unwrap();
    })
    .await;

    let health = health().await;

    // What is ours is untouched by it, and theirs has no connection of its own.
    assert_eq!(
        health
            .connections
            .iter()
            .filter(|connection| connection.kind == ConnectionKind::Subscription)
            .count(),
        1
    );
    let ours = find(&health, &format!("subscription:{subscription}"));
    assert_eq!((ours.tried, ours.errors, ours.latency.is_none()), (0, 0, true));
    assert_eq!(find(&health, "outbox").errors, 0);
    assert_eq!(find(&health, "outbox").oldest_waiting_seconds, None);
    assert_eq!(find(&health, "machines").status, Status::NotConfigured);
    assert_eq!(
        find(&health, "sso").known.iter().map(|known| known.count).sum::<u64>(),
        0
    );
    assert_eq!(health.worst(), Status::Healthy);
}
