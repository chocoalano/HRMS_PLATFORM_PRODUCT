//! What is sent to subscribers: one delivery for each that asks for an event, signed, tried again on
//! the schedule, and never held back by another receiver that is down.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use laravel::http::client::{self, HttpFake, Request};
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::subscription_tests::{
    OTHER_SECRET, OWN, SECRET, THEIRS, URL_A, URL_B, audits, draft, office, person, register, register_as, rotate,
    switch, variables,
};
use crate::domains::integrations::application::ports::WebhookPorts;
use crate::domains::integrations::domain::repositories::SubscriptionRepository;
use crate::domains::integrations::domain::webhook_delivery::previous_still_signs;
use crate::domains::integrations::infrastructure::records::IntegrationSubscription;
use crate::domains::integrations::{
    SubscriptionRefusal, WebhookDelivery, WebhookFanout, WebhookStatus, deliver_events::Delivered, deliver_webhooks,
    signature, webhook_ports_with,
};
use crate::shared::events::{self, Envelope, Fanned, Fanout, OutboxEvent};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::tenant;
use crate::testing::fixtures::{self as common, create, in_tenant};

const CREATED: &str = "hrms.employee.created.v1";
const GLOBAL: &str = "https://platform.example.test/events";

pub async fn publish(subject: &str) {
    in_tenant("maju-jaya", async || {
        events::publish(
            &tenant().await,
            None,
            CREATED,
            subject,
            json!({ "employee_number": subject }),
        )
        .await
        .unwrap()
    })
    .await
}

/// The relay's turn.
async fn pass_on() {
    events::relay().await.unwrap();
}

async fn outbox() -> Vec<OutboxEvent> {
    in_tenant("maju-jaya", async || {
        OutboxEvent::query()
            .order_by(OutboxEvent::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

/// A subscription's deliveries, the oldest first.
async fn deliveries(subscription: u64) -> Vec<WebhookDelivery> {
    in_tenant("maju-jaya", async || {
        let (tenant, sari) = (tenant().await, person("sub-sari").await);
        let ports = webhook_ports_with(false, variables());
        let mut found = deliver_webhooks::history(&ports, &tenant, &sari, subscription)
            .await
            .unwrap()
            .expect("allowed");
        found.reverse();
        found
    })
    .await
}

async fn run(strict: bool, variables: std::collections::HashMap<String, String>) -> Delivered {
    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        deliver_webhooks::deliver_due(&webhook_ports_with(strict, variables), &tenant)
            .await
            .unwrap()
    })
    .await
}

/// The job's work, `minutes` later than the last time.
async fn run_after(app: &Application, minutes: i64) -> Delivered {
    app.travel(minutes.minutes());
    run(false, variables()).await
}

async fn resend(id: u64) -> Result<(), SubscriptionRefusal> {
    in_tenant("maju-jaya", async || {
        let (tenant, sari) = (tenant().await, person("sub-sari").await);
        deliver_webhooks::resend(&webhook_ports_with(false, variables()), &tenant, &sari, id)
            .await
            .unwrap()
    })
    .await
}

async fn failures(id: u64) -> i32 {
    in_tenant("maju-jaya", async || {
        IntegrationSubscription::query()
            .filter(IntegrationSubscription::id.eq(id))
            .first()
            .await
            .unwrap()
            .unwrap()
            .failures
    })
    .await
}

fn ok() -> client::FakeResponse {
    client::response().status(200).json(json!({ "received": true }))
}

fn down() -> client::FakeResponse {
    client::response()
        .status(500)
        .body("rahasia-dari-penerima: stack trace")
}

fn receivers() -> HttpFake {
    client::fake().with("penerima-a.example.test/*", client::sequence().when_empty(ok()))
}

fn to(fake: &HttpFake, url: &str) -> Vec<Request> {
    fake.sent().into_iter().filter(|request| request.url() == url).collect()
}

fn header<'a>(request: &'a Request, name: &str) -> &'a str {
    request.header(name).unwrap_or_else(|| panic!("no {name}"))
}

/// A receiver on this machine that answers each call in turn with what is given, after waiting.
fn listening(answers: Vec<(u64, String)>) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let counted = hits.clone();
    thread::spawn(move || {
        for (wait, answer) in answers {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
            let mut buffer = [0u8; 16384];
            let _ = stream.read(&mut buffer);
            counted.fetch_add(1, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(wait));
            let _ = stream.write_all(answer.as_bytes());
        }
    });

    (format!("http://127.0.0.1:{port}/hook"), hits)
}

fn answer(line: &str, more: &str) -> String {
    format!("HTTP/1.1 {line}\r\n{more}content-length: 0\r\nconnection: close\r\n\r\n")
}

#[laravel::test(app = create)]
async fn fan_out_creates_one_delivery_per_matching_subscription_in_the_publish_transaction(app: Application) {
    office(&app).await;
    let domain = register(URL_A, &["hrms.employee.*"]).await;
    // Two patterns that both ask for it still make one delivery.
    let exact = register(URL_B, &[CREATED, "hrms.employee.*"]).await;
    let other = register(URL_B, &["hrms.payroll.*"]).await;
    let fake = receivers();
    publish("E-001").await;
    assert!(deliveries(domain.id).await.is_empty());

    pass_on().await;

    let event = outbox().await.remove(0);
    assert!(event.fanned_out_at.is_some());
    // There is no webhook of the platform here: its mark is its own.
    assert!(event.published_at.is_none());
    for id in [domain.id, exact.id] {
        let made = deliveries(id).await;
        assert_eq!(made.len(), 1);
        let delivery = &made[0];
        assert_eq!(delivery.status, WebhookStatus::Pending);
        assert_eq!(delivery.event_id, event.event_id);
        assert_eq!(delivery.event_name, CREATED);
        assert_eq!(delivery.correlation_id, event.correlation_id);
        assert_eq!(delivery.body, Envelope::of(&event).to_json().to_string());
    }
    assert!(deliveries(other.id).await.is_empty());
    // Making a delivery sends nothing.
    assert!(fake.sent().is_empty());
}

/// Makes the deliveries and then fails, as a fault half way would.
struct Broken;

impl Fanout for Broken {
    fn wanted_after<'a>(&'a self, tenant: &'a Tenant) -> Fanned<'a, Option<u64>> {
        WebhookFanout.wanted_after(tenant)
    }

    fn fan_out<'a>(&'a self, tenant: &'a Tenant, event: &'a OutboxEvent) -> Fanned<'a, u64> {
        Box::pin(async move {
            assert_eq!(WebhookFanout.fan_out(tenant, event).await?, 1);
            Err(laravel::Error::msg("broken half way"))
        })
    }
}

fn breaking() -> Application {
    common::configure(&FakePlatform::new())
        .with_services(|app| {
            app.instance_as::<dyn Fanout>(Arc::new(Broken));
        })
        .create()
}

#[laravel::test(app = breaking)]
async fn a_fan_out_that_fails_leaves_neither_a_delivery_nor_a_mark(app: Application) {
    office(&app).await;
    let made = register(URL_A, &["hrms.employee.*"]).await;
    publish("E-001").await;

    pass_on().await;

    assert!(deliveries(made.id).await.is_empty());
    assert!(outbox().await[0].fanned_out_at.is_none());
}

#[laravel::test(app = create)]
async fn same_event_twice_makes_one_delivery_per_subscription(app: Application) {
    office(&app).await;
    let made = register(URL_A, &["hrms.employee.*"]).await;
    publish("E-001").await;

    pass_on().await;
    pass_on().await;
    let again = in_tenant("maju-jaya", async || {
        // Passed on again, as after a mark that was lost.
        update!(OutboxEvent::query().filter(OutboxEvent::subject.eq("E-001")) {
            fanned_out_at: None::<Timestamp>,
        })
        .await
        .unwrap();
        let (tenant, event) = (tenant().await, OutboxEvent::query().first().await.unwrap().unwrap());
        deliver_webhooks::fan_out(&webhook_ports_with(false, variables()), &tenant, &event)
            .await
            .unwrap()
    })
    .await;
    pass_on().await;

    assert_eq!(again, 0);
    assert_eq!(deliveries(made.id).await.len(), 1);
}

fn with_platform_webhook() -> Application {
    common::configure(&FakePlatform::new())
        .with_env("HRMS_WEBHOOK_URL", GLOBAL)
        .with_env("HRMS_WEBHOOK_SECRET", "a-webhook-secret-of-32-characters")
        .create()
}

#[laravel::test(app = with_platform_webhook)]
async fn the_platforms_webhook_and_the_subscriptions_do_not_hold_each_other_back(app: Application) {
    office(&app).await;
    let made = register(URL_A, &["hrms.employee.*"]).await;
    let fake = client::fake()
        .with(
            "platform.example.test/*",
            client::sequence().push(down()).when_empty(ok()),
        )
        .with("penerima-a.example.test/*", client::sequence().when_empty(ok()));
    publish("E-001").await;
    publish("E-002").await;

    pass_on().await;

    // The platform's receiver is down, and holds its own queue back as it always did.
    assert_eq!(to(&fake, GLOBAL).len(), 1);
    assert!(outbox().await.iter().all(|event| event.published_at.is_none()));
    assert_eq!(deliveries(made.id).await.len(), 2);
    assert_eq!(run_after(&app, 0).await.accepted, 2);

    app.travel(2.minutes());
    pass_on().await;

    assert!(outbox().await.iter().all(|event| event.published_at.is_some()));
    assert_eq!(to(&fake, GLOBAL).len(), 3);
    assert_eq!(deliveries(made.id).await.len(), 2);
}

#[laravel::test(app = create)]
async fn a_subscription_receives_only_what_happens_after_it_is_switched_on(app: Application) {
    office(&app).await;
    publish("E-001").await;
    pass_on().await;
    // Nobody was subscribed: it is marked and left.
    assert!(outbox().await[0].fanned_out_at.is_some());

    publish("E-002").await;
    let early = register(URL_A, &["hrms.employee.*"]).await;
    publish("E-003").await;
    // Registered after the event, and before the relay came by.
    let late = register(URL_B, &["hrms.employee.*"]).await;
    publish("E-004").await;
    pass_on().await;

    let subjects = |made: Vec<WebhookDelivery>| -> Vec<String> {
        made.iter()
            .map(|delivery| {
                let body: Value = serde_json::from_str(&delivery.body).unwrap();
                body["subject"].as_str().unwrap().to_owned()
            })
            .collect()
    };
    assert_eq!(subjects(deliveries(early.id).await), vec!["E-003", "E-004"]);
    assert_eq!(subjects(deliveries(late.id).await), vec!["E-004"]);
    assert!(outbox().await.iter().all(|event| event.fanned_out_at.is_some()));
}

#[laravel::test(app = create)]
async fn the_old_version_of_an_event_goes_only_to_those_who_name_it(app: Application) {
    const V1: &str = "hrms.payroll.cutoff_reopened.v1";
    const V2: &str = "hrms.payroll.cutoff_reopened.v2";

    office(&app).await;
    let everything = register_everything().await;
    let domain = register(URL_A, &["hrms.payroll.*"]).await;
    let old = register(URL_B, &[V1]).await;
    let new = register("https://penerima-c.example.test/hook", &[V2]).await;
    let both = register("https://penerima-d.example.test/hook", &[V1, V2]).await;
    in_tenant("maju-jaya", async || {
        let payload = |reason: bool| {
            let mut body = json!({ "period": "2026-12", "from_state": "locked", "from_version": 1, "to_version": 2 });
            if reason {
                body["reason"] = json!("Salah hitung");
            }
            body
        };
        // As the payroll leaves them: the two in one transaction.
        laravel::db::transaction(async |_| {
            events::publish(&tenant().await, None, V1, "payroll:2026-12", payload(true)).await?;
            events::publish(&tenant().await, None, V2, "payroll:2026-12", payload(false)).await
        })
        .await
        .unwrap();
    })
    .await;
    pass_on().await;

    let names = async |id: u64| -> Vec<String> {
        deliveries(id)
            .await
            .into_iter()
            .map(|delivery| delivery.event_name)
            .collect()
    };
    // Everything and the whole domain get the new one only: no copy, and no text a person wrote.
    assert_eq!(names(everything).await, [V2]);
    assert_eq!(names(domain.id).await, [V2]);
    for id in [everything, domain.id] {
        for delivery in deliveries(id).await {
            assert!(!delivery.body.contains("reason") && !delivery.body.contains("Salah hitung"));
        }
    }
    // Naming the old one still gets it, with the text, until it is stopped.
    assert_eq!(names(old.id).await, [V1]);
    assert!(deliveries(old.id).await[0].body.contains("Salah hitung"));
    assert_eq!(names(new.id).await, [V2]);
    assert_eq!(names(both.id).await, [V1, V2]);
}

/// A subscription of everything, which has to be agreed to in words.
async fn register_everything() -> u64 {
    let mut asked = super::subscription_tests::draft(
        "https://penerima-e.example.test/hook",
        &["*"],
        super::subscription_tests::SECRET,
    );
    asked.everything = true;

    super::subscription_tests::register_as("sub-sari", false, asked)
        .await
        .expect("registered")
        .id
}

#[laravel::test(app = create)]
async fn disabled_subscription_receives_nothing(app: Application) {
    office(&app).await;
    let made = register(URL_A, &["hrms.employee.*"]).await;
    let fake = receivers();
    publish("E-001").await;
    pass_on().await;
    switch(made.id, false).await.expect("off");

    // What waits is held, and what happens meanwhile is not for it.
    assert_eq!(run_after(&app, 0).await, Delivered::default());
    publish("E-002").await;
    pass_on().await;
    assert!(fake.sent().is_empty());
    assert_eq!(deliveries(made.id).await.len(), 1);

    publish("E-003").await;
    switch(made.id, true).await.expect("on");
    pass_on().await;

    assert_eq!(deliveries(made.id).await.len(), 1);
    assert_eq!(run_after(&app, 0).await.accepted, 1);
    assert_eq!(fake.sent().len(), 1);
}

#[laravel::test(app = create)]
async fn a_dead_receiver_does_not_hold_back_another(app: Application) {
    office(&app).await;
    // The dead one first, so that it is tried first.
    let dead = register(URL_B, &["hrms.employee.*"]).await;
    let alive = register(URL_A, &["hrms.employee.*"]).await;
    let fake = client::fake()
        .with("penerima-b.example.test/*", client::failed_connection())
        .with("penerima-a.example.test/*", client::sequence().when_empty(ok()));
    for subject in ["E-001", "E-002", "E-003"] {
        publish(subject).await;
    }
    pass_on().await;

    let done = run_after(&app, 0).await;

    assert_eq!((done.accepted, done.retrying, done.failed), (3, 1, 0));
    assert!(
        deliveries(alive.id)
            .await
            .iter()
            .all(|one| one.status == WebhookStatus::Accepted)
    );
    // A receiver that does not answer costs one try in a run, not one for each thing waiting.
    let tried: Vec<u32> = deliveries(dead.id).await.iter().map(|one| one.attempts).collect();
    assert_eq!(tried, vec![1, 0, 0]);
    assert_eq!(to(&fake, URL_A).len(), 3);
}

#[laravel::test(app = create)]
async fn an_answer_that_is_an_error_holds_back_nothing_else_of_the_same_receiver(app: Application) {
    office(&app).await;
    let made = register(URL_A, &["hrms.employee.*"]).await;
    let _fake = client::fake().with(
        "penerima-a.example.test/*",
        client::sequence().push(down()).when_empty(ok()),
    );
    publish("E-001").await;
    publish("E-002").await;
    pass_on().await;

    let done = run_after(&app, 0).await;

    assert_eq!((done.accepted, done.retrying), (1, 1));
    let statuses: Vec<WebhookStatus> = deliveries(made.id).await.iter().map(|one| one.status).collect();
    assert_eq!(statuses, vec![WebhookStatus::Pending, WebhookStatus::Accepted]);
    // A delivery taken starts the count of failures over.
    assert_eq!(failures(made.id).await, 0);
}

#[laravel::test(app = create)]
async fn one_run_takes_twenty_of_a_subscription_at_most(app: Application) {
    office(&app).await;
    let made = register(URL_A, &["hrms.employee.*"]).await;
    let fake = receivers();
    for number in 1..=21 {
        publish(&format!("E-{number:03}")).await;
    }
    pass_on().await;

    assert_eq!(run_after(&app, 0).await.accepted, 20);
    assert_eq!(run_after(&app, 0).await.accepted, 1);
    assert_eq!(fake.sent().len(), 21);
    assert_eq!(deliveries(made.id).await.len(), 21);
}

#[laravel::test(app = create)]
async fn retry_schedule_1_5_30_120_720_then_failed(app: Application) {
    office(&app).await;
    let made = register(URL_A, &["hrms.employee.*"]).await;
    let fake = client::fake().with("penerima-a.example.test/*", client::sequence().when_empty(down()));
    publish("E-001").await;
    pass_on().await;

    assert_eq!(run_after(&app, 0).await.retrying, 1);
    run_after(&app, 0).await;
    assert_eq!(fake.sent().len(), 1);
    for (wait, attempts) in [(1, 2), (5, 3), (30, 4), (120, 5), (720, 6)] {
        run_after(&app, wait - 1).await;
        assert_eq!(fake.sent().len(), attempts - 1, "{wait} minutes: not yet");
        run_after(&app, 1).await;
        assert_eq!(fake.sent().len(), attempts, "{wait} minutes: sent");
    }

    let last = deliveries(made.id).await.remove(0);
    assert_eq!((last.status, last.attempts), (WebhookStatus::Failed, 6));
    assert!(last.failed_at.is_some() && last.next_attempt_at.is_none());
    assert_eq!(last.last_status, Some(500));
    let error = last.last_error.clone().unwrap();
    assert!(
        !error.contains("rahasia-dari-penerima") && !error.contains("penerima-a"),
        "{error}"
    );
    assert_eq!(failures(made.id).await, 6);
    run_after(&app, 5000).await;
    assert_eq!(fake.sent().len(), 6);

    let rows = audits("integrations.webhook").await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].action, "integrations.webhook_failed");
    assert_eq!(
        rows[0].subject.as_deref(),
        Some(format!("webhook_delivery:{}", last.id).as_str())
    );
    assert_eq!(rows[0].actor_sub, None);
    assert_eq!(
        rows[0].meta.0,
        json!({
            "attempts": 6,
            "event": CREATED,
            "event_id": last.event_id,
            "status": 500,
            "subscription": made.id,
        })
    );

    // Sent again by a person: the same event and body, once however often it is asked.
    let back = client::fake().with("penerima-a.example.test/*", client::sequence().when_empty(ok()));
    assert_eq!(resend(last.id).await, Ok(()));
    assert_eq!(resend(last.id).await, Err(SubscriptionRefusal::NotFailed));
    let queued = deliveries(made.id).await.remove(0);
    assert_eq!(
        (queued.status, queued.attempts, queued.resends),
        (WebhookStatus::Pending, 0, 1)
    );
    assert_eq!(run_after(&app, 0).await.accepted, 1);
    assert_eq!(back.sent().len(), 1);
    assert_eq!(back.sent()[0].body(), last.body.as_bytes());
    assert_eq!(header(&back.sent()[0], "idempotency-key"), last.event_id);
    assert_eq!(failures(made.id).await, 0);
    let rows = audits("integrations.webhook_resent").await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].actor_sub.as_deref(), Some("sub-sari"));
    assert_eq!(
        rows[0].meta.0,
        json!({ "event": CREATED, "event_id": last.event_id, "subscription": made.id })
    );
    assert_eq!(resend(last.id).await, Err(SubscriptionRefusal::NotFailed));
    assert_eq!(resend(9999).await, Err(SubscriptionRefusal::UnknownDelivery));
}

#[laravel::test(app = create)]
async fn a_subscription_that_is_off_is_not_sent_to_again(app: Application) {
    office(&app).await;
    let made = register(URL_A, &["hrms.employee.*"]).await;
    let _fake = client::fake().with("penerima-a.example.test/*", client::sequence().when_empty(down()));
    publish("E-001").await;
    pass_on().await;
    for wait in [0, 1, 5, 30, 120, 720] {
        run_after(&app, wait).await;
    }
    let failed = deliveries(made.id).await.remove(0);
    assert_eq!(failed.status, WebhookStatus::Failed);
    switch(made.id, false).await.expect("off");

    assert_eq!(resend(failed.id).await, Err(SubscriptionRefusal::Inactive));
    assert_eq!(deliveries(made.id).await[0].status, WebhookStatus::Failed);
    assert!(audits("integrations.webhook_resent").await.is_empty());
}

#[laravel::test(app = create)]
async fn latency_and_status_recorded_per_attempt(app: Application) {
    office(&app).await;
    let (url, hits) = listening(vec![
        (150, answer("503 Service Unavailable", "")),
        (0, answer("204 No Content", "")),
    ]);
    let made = register(&url, &["hrms.employee.*"]).await;
    publish("E-001").await;
    pass_on().await;

    run_after(&app, 0).await;

    let first = deliveries(made.id).await.remove(0);
    assert_eq!((first.status, first.last_status), (WebhookStatus::Pending, Some(503)));
    let slow = first.last_latency_ms.expect("timed");
    assert!((140..10_000).contains(&slow), "{slow} ms");

    run_after(&app, 1).await;

    let second = deliveries(made.id).await.remove(0);
    assert_eq!(
        (second.status, second.last_status),
        (WebhookStatus::Accepted, Some(204))
    );
    assert!(second.last_latency_ms.expect("timed") < slow);
    assert!(second.accepted_at.is_some() && second.last_error.is_none());
    assert_eq!(hits.load(Ordering::SeqCst), 2);
}

#[laravel::test(app = create)]
async fn idempotency_key_equals_event_id(app: Application) {
    office(&app).await;
    let made = register(URL_A, &["hrms.employee.*"]).await;
    let fake = client::fake().with("penerima-a.example.test/*", client::sequence().push(down()).push(ok()));
    publish("E-001").await;
    pass_on().await;

    run_after(&app, 0).await;
    run_after(&app, 1).await;

    let event = outbox().await.remove(0);
    let sent = fake.sent();
    assert_eq!(sent.len(), 2);
    for request in &sent {
        assert_eq!(header(request, "idempotency-key"), event.event_id);
        assert_eq!(header(request, "x-hrms-event"), CREATED);
        assert_eq!(
            Some(header(request, "x-correlation-id")),
            event.correlation_id.as_deref()
        );
        let body: Value = serde_json::from_slice(request.body()).unwrap();
        assert_eq!(body, Envelope::of(&event).to_json());
    }
    assert_eq!(sent[0].body(), sent[1].body());
    assert_eq!(deliveries(made.id).await[0].status, WebhookStatus::Accepted);
}

#[test]
fn a_replaced_secret_signs_for_a_day() {
    let rotated: Timestamp = "2026-12-14T02:00:00Z".parse().unwrap();
    assert!(previous_still_signs(rotated, rotated));
    assert!(previous_still_signs(rotated, rotated + 24.hours() - 1.seconds()));
    assert!(!previous_still_signs(rotated, rotated + 24.hours()));
}

#[laravel::test(app = create)]
async fn signature_header_and_previous_signature_during_rotation(app: Application) {
    office(&app).await;
    let made = register(URL_A, &["hrms.employee.*"]).await;
    let fake = receivers();
    let send = async |subject: &str, minutes: i64| {
        publish(subject).await;
        pass_on().await;
        assert_eq!(run_after(&app, minutes).await.accepted, 1);
        fake.sent().pop().unwrap()
    };
    let signed =
        |secret: &str, request: &Request| signature(secret, header(request, "x-hrms-timestamp"), request.body());

    let first = send("E-001", 0).await;
    assert_eq!(header(&first, "x-hrms-signature"), signed(SECRET, &first));
    assert!(first.header("x-hrms-signature-previous").is_none());
    let now = laravel::now().timestamp().as_second().to_string();
    assert_eq!(header(&first, "x-hrms-timestamp"), now);

    rotate(made.id, OTHER_SECRET).await.expect("rotated");
    let second = send("E-002", 0).await;
    assert_eq!(header(&second, "x-hrms-signature"), signed(OTHER_SECRET, &second));
    assert_eq!(header(&second, "x-hrms-signature-previous"), signed(SECRET, &second));

    let third = send("E-003", 23 * 60).await;
    assert_eq!(header(&third, "x-hrms-signature-previous"), signed(SECRET, &third));
    let fourth = send("E-004", 60).await;
    assert_eq!(header(&fourth, "x-hrms-signature"), signed(OTHER_SECRET, &fourth));
    assert!(fourth.header("x-hrms-signature-previous").is_none());
}

#[laravel::test(app = create)]
async fn a_secret_that_cannot_be_read_sends_nothing(app: Application) {
    office(&app).await;
    let mut from_env = draft(URL_A, &["hrms.employee.*"], &format!("env:{OWN}ERP"));
    from_env.name = "Dari lingkungan".to_owned();
    let made = register_as("sub-sari", false, from_env).await.expect("registered");
    let fake = receivers();
    publish("E-001").await;
    publish("E-002").await;
    pass_on().await;

    // The variable went away, or became too short: nothing leaves, and one try is spent.
    for variables in [
        std::collections::HashMap::new(),
        std::collections::HashMap::from([(format!("{OWN}ERP"), "nilai-k9x".to_owned())]),
    ] {
        app.travel(10.minutes());
        let done = run(false, variables).await;
        assert_eq!((done.accepted, done.retrying), (0, 1));
    }
    assert!(fake.sent().is_empty());
    let held = deliveries(made.id).await;
    let tried: Vec<u32> = held.iter().map(|one| one.attempts).collect();
    assert_eq!(tried, vec![2, 0]);
    assert_eq!(held[0].last_status, None);
    let error = held[0].last_error.clone().unwrap();
    // The message says that it is missing or short, never what it held.
    assert!(error.contains("Rahasia") && !error.contains("nilai-k9x"), "{error}");

    // A row that names a variable outside the prefix is refused when it is sent, too.
    in_tenant("maju-jaya", async || {
        update!(IntegrationSubscription::query().filter(IntegrationSubscription::id.eq(made.id)) {
            env_name: Some("APP_KEY".to_owned()),
        })
        .await
        .unwrap();
    })
    .await;
    app.travel(10.minutes());
    let given = std::collections::HashMap::from([("APP_KEY".to_owned(), SECRET.to_owned())]);
    assert_eq!(run(false, given).await.accepted, 0);
    assert!(fake.sent().is_empty());
}

#[laravel::test(app = create)]
async fn a_reference_that_is_not_under_the_prefix_of_the_company_sends_nothing_and_is_told_until_replaced(
    app: Application,
) {
    use crate::domains::integrations::delivery::http::responses::SubscriptionView;
    use crate::shared::notifications::InAppNotification;

    const STALE: &str = "Rujukan rahasia tidak sesuai awalan variabel organisasi ini";

    office(&app).await;
    let made = register(URL_A, &["hrms.employee.*"]).await;
    let key = format!("webhook:{}:secret", made.id);
    let fake = receivers();
    publish("E-001").await;
    pass_on().await;
    let point_at = async |name: &str| {
        let name = name.to_owned();
        in_tenant("maju-jaya", async || {
            update!(IntegrationSubscription::query().filter(IntegrationSubscription::id.eq(made.id)) {
                secret_kind: "env".to_owned(),
                sealed_secret: None::<laravel::crypt::Encrypted<String>>,
                env_name: Some(name),
            })
            .await
            .unwrap();
        })
        .await;
    };
    let shown = async || {
        in_tenant("maju-jaya", async || {
            let row = IntegrationSubscription::query()
                .filter(IntegrationSubscription::id.eq(made.id))
                .first()
                .await
                .unwrap()
                .unwrap();
            let subscription = crate::domains::integrations::Subscription::from(row);
            serde_json::to_value(SubscriptionView::of(&subscription, OWN)).unwrap()
        })
        .await
    };
    let bells = async || {
        let key = key.clone();
        in_tenant("maju-jaya", async || {
            InAppNotification::query()
                .filter(InAppNotification::key.eq(key))
                .get()
                .await
                .unwrap()
                .into_iter()
                .map(|notice| (notice.user_sub, notice.read_at.is_some()))
                .collect::<Vec<_>>()
        })
        .await
    };

    // The reference of before there was a prefix, and the variable it names is set, and long enough.
    point_at("HRMS_INTEGRATION_ERP").await;
    assert_eq!(shown().await["secret_stale"], true);
    app.travel(10.minutes());
    let done = run(false, variables()).await;
    assert_eq!((done.accepted, done.retrying), (0, 1));
    assert!(
        fake.sent().is_empty(),
        "nothing is sent with a secret that is not the company's"
    );
    let held = deliveries(made.id).await;
    assert_eq!(held[0].last_error.as_deref(), Some(STALE));
    // The managers are told once, in words that name no variable.
    assert_eq!(bells().await, vec![("sub-sari".to_owned(), false)]);
    app.travel(10.minutes());
    run(false, variables()).await;
    assert_eq!(bells().await.len(), 1);

    // Another company's variable, which is there to be read, is not read: the same answer.
    point_at(&format!("{THEIRS}ERP")).await;
    assert_eq!(shown().await["secret_stale"], true);
    app.travel(60.minutes());
    run(false, variables()).await;
    assert!(fake.sent().is_empty());
    let said = deliveries(made.id).await[0].last_error.clone().unwrap();
    assert_eq!(said, STALE);
    for word in ["HRMS_INTEGRATION", "B2E49D7C", OTHER_SECRET] {
        assert!(!said.contains(word), "{said}");
    }
    for notice in in_tenant("maju-jaya", async || InAppNotification::all().await.unwrap()).await {
        assert!(
            !notice.title.contains("B2E49D7C") && !notice.title.contains("HRMS_INTEGRATION"),
            "{}",
            notice.title
        );
    }

    // Replaced with a variable of the company's own, it signs again, and what was told is settled.
    rotate(made.id, &format!("env:{OWN}ERP")).await.expect("rotated");
    assert_eq!(shown().await["secret_stale"], false);
    assert_eq!(bells().await, vec![("sub-sari".to_owned(), true)]);
    app.travel(180.minutes());
    assert_eq!(run(false, variables()).await.accepted, 1);
    assert_eq!(fake.sent().len(), 1);
}

#[laravel::test(app = create)]
async fn in_production_a_stored_local_address_is_not_called(app: Application) {
    office(&app).await;
    let made = register("http://localhost:9/hook", &["hrms.employee.*"]).await;
    let fake = client::fake();
    publish("E-001").await;
    pass_on().await;

    let done = run(true, variables()).await;

    assert_eq!((done.accepted, done.retrying), (0, 1));
    assert!(fake.sent().is_empty());
    let held = deliveries(made.id).await.remove(0);
    assert_eq!(held.last_status, None);
    assert!(held.last_error.unwrap().contains("internal"));
}

#[laravel::test(app = create)]
async fn a_redirect_is_not_followed(app: Application) {
    office(&app).await;
    let (elsewhere, followed) = listening(vec![(0, answer("200 OK", ""))]);
    let moved = format!("location: {elsewhere}\r\n");
    let (url, hits) = listening(vec![(0, answer("307 Temporary Redirect", &moved))]);
    let made = register(&url, &["hrms.employee.*"]).await;
    publish("E-001").await;
    pass_on().await;

    run_after(&app, 0).await;

    let held = deliveries(made.id).await.remove(0);
    assert_eq!((held.status, held.last_status), (WebhookStatus::Pending, Some(307)));
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    assert_eq!(followed.load(Ordering::SeqCst), 0);
}

/// An event of another tenant that sits in the same database is nobody's here.
#[laravel::test(app = create)]
async fn isolation(app: Application) {
    office(&app).await;
    let made = register(URL_A, &["hrms.employee.*"]).await;
    in_tenant("maju-jaya", async || {
        let other = Tenant {
            id: 4242,
            ..tenant().await
        };
        events::publish(&other, None, CREATED, "E-LAIN", json!({ "employee_number": "E-LAIN" }))
            .await
            .unwrap();
    })
    .await;
    publish("E-001").await;
    // And one after mine, so that the newest row of the table is not this
    // tenant's: a watermark that ignored the tenant would take it.
    in_tenant("maju-jaya", async || {
        let other = Tenant {
            id: 4242,
            ..tenant().await
        };
        events::publish(
            &other,
            None,
            CREATED,
            "E-LAIN-2",
            json!({ "employee_number": "E-LAIN-2" }),
        )
        .await
        .unwrap();
    })
    .await;

    pass_on().await;

    let sent = deliveries(made.id).await;
    assert_eq!(sent.len(), 1);
    assert!(sent[0].body.contains("E-001"));
    let rows = outbox().await;
    assert!(rows[0].fanned_out_at.is_none(), "another tenant's row was marked");
    assert!(rows[1].fanned_out_at.is_some());
    assert!(rows[2].fanned_out_at.is_none(), "another tenant's row was marked");
    in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&tenant().await);
        assert_eq!(events::latest_id(scope).await.unwrap(), rows[1].id);
        let ports = webhook_ports_with(false, variables());
        assert_eq!(ports.subscriptions().active(scope).await.unwrap()[0].id, made.id);
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_job_sends_what_is_due_and_is_on_the_schedule(app: Application) {
    office(&app).await;
    register(URL_A, &["hrms.employee.*"]).await;
    let fake = receivers();
    publish("E-001").await;
    pass_on().await;

    app.command("integrations:deliver-webhooks")
        .await
        .assert_successful()
        .assert_output_contains("1 webhook diterima, 0 dicoba lagi nanti, 0 gagal.");

    assert_eq!(fake.sent().len(), 1);
    let listed = app.command("schedule:list").await;
    listed.assert_successful();
    let line = listed
        .output()
        .lines()
        .find(|line| line.contains("integrations:deliver-webhooks"))
        .expect("a line for the job");
    assert!(line.contains("* * * * *"), "{line}");
}
