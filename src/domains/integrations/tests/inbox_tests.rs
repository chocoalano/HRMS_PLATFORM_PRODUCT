//! What other systems send in: refused without a trace when it can't be believed, stored once when it
//! can, and handed to its consumer afterwards, once, with retries until it is dead.

use std::sync::{Arc, Mutex};

use laravel::model::{create as insert, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::employees::ESignConsumer;
use crate::domains::integrations::application::jobs::ProcessInboxJob;
use crate::domains::integrations::application::ports::{Consumers, InboxPorts};
use crate::domains::integrations::domain::repositories::InboxRepository;
use crate::domains::integrations::domain::{INBOX_TRIES, NewInbox, authentic, retry_after, scrubbed};
use crate::domains::integrations::infrastructure::records::InboxEventRow;
use crate::domains::integrations::{
    Answering, Consumed, InboundConsumer, InboundConsumers, InboxStatus, inbox_ports, process_inbox,
};
use crate::shared::audit::AuditEvent;
use crate::shared::events::{correlation_id, hmac_hex};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::{across_tenants, break_audit, break_writes_to, configure, create, in_tenant, tenant_id};

const SECRET: &str = "rahasia-penyedia-tanda-tangan-uji";
const PROBE_SECRET: &str = "rahasia-konsumen-uji-yang-panjang";
const ESIGN: &str = "/api/v1/hrms/integrations/webhooks/simulasi";
const PROBE: &str = "/api/v1/hrms/integrations/webhooks/uji";
const OTHER_PROBE: &str = "/api/v1/hrms/integrations/webhooks/uji-dua";
const NOW: &str = "2026-12-14T02:00:00Z";

/// Consumer, event id, body, and the correlation id it was handed over under.
type Calls = Arc<Mutex<Vec<(&'static str, String, String, String)>>>;

/// A consumer that does what the body tells it to, and remembers what it was handed.
struct Probe {
    name: &'static str,
    provider: &'static str,
    calls: Calls,
}

impl InboundConsumer for Probe {
    fn name(&self) -> &'static str {
        self.name
    }

    fn provider(&self) -> &'static str {
        self.provider
    }

    fn secret(&self) -> String {
        PROBE_SECRET.to_owned()
    }

    fn addressee(&self, content: &[u8]) -> Option<String> {
        let body: Value = serde_json::from_slice(content).ok()?;
        (body["event"] == "ping").then(|| body["tenant"].as_str().unwrap_or_default().to_owned())
    }

    fn consume<'a>(&'a self, _: &'a Tenant, event_id: &'a str, content: &'a str) -> Answering<'a, Consumed> {
        Box::pin(async move {
            self.calls
                .lock()
                .unwrap()
                .push((self.name, event_id.to_owned(), content.to_owned(), correlation_id()));
            let body: Value = serde_json::from_str(content)?;

            match body["do"].as_str().unwrap_or_default() {
                // Only the first time: that run is dropped while it waits.
                "stall" if self.calls.lock().unwrap().len() == 1 => std::future::pending().await,
                "fail" => {
                    let note = body["note"].as_str().unwrap_or_default();
                    Err(std::io::Error::other(format!("tidak bisa membaca {note}")).into())
                }
                "unknown" => Ok(Consumed::Unknown),
                "ignore" => Ok(Consumed::Ignored),
                "slow" => {
                    tokio::task::yield_now().await;
                    Ok(Consumed::Applied)
                }
                _ => Ok(Consumed::Applied),
            }
        })
    }
}

fn with_provider() -> Application {
    configure(&FakePlatform::new())
        .with_env("HRMS_ESIGN_WEBHOOK_SECRET", SECRET)
        .create()
}

/// Puts two probes beside the signature consumer.
fn probes(app: &Application) -> Calls {
    let calls = Calls::default();
    let probe = |name, provider| {
        Arc::new(Probe {
            name,
            provider,
            calls: calls.clone(),
        }) as Arc<dyn InboundConsumer>
    };
    app.swap(InboundConsumers(vec![
        Arc::new(ESignConsumer),
        probe("uji", "uji"),
        probe("uji-dua", "uji-dua"),
    ]));

    calls
}

async fn tenant_of(slug: &str) -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id(slug)),
        insert!(Tenant {
            name: slug.to_owned(),
            ..
        }),
    )
    .await
    .unwrap()
}

/// The company, at a fixed time.
async fn company(app: &Application) -> Tenant {
    app.travel_to(NOW.parse::<Timestamp>().unwrap());
    tenant_of("maju-jaya").await
}

fn now() -> i64 {
    laravel::now().timestamp().as_second()
}

fn ping(extra: Value) -> Value {
    let mut body = json!({ "tenant": tenant_id("maju-jaya"), "event": "ping" });
    for (key, value) in extra.as_object().unwrap() {
        body[key] = value.clone();
    }

    body
}

struct Post {
    secret: &'static str,
    at: i64,
    event_id: String,
    body: String,
}

impl Post {
    fn new(secret: &'static str, event_id: &str, body: &Value) -> Self {
        Self {
            secret,
            at: now(),
            event_id: event_id.to_owned(),
            body: body.to_string(),
        }
    }

    fn signature(&self) -> String {
        let signed = format!("{}.{}.{}", self.at, self.event_id, self.body);

        hmac_hex(self.secret, signed.as_bytes())
    }

    async fn to(&self, app: &Application, uri: &str) -> TestResponse {
        app.post(uri)
            .header("content-type", "application/json")
            .header("x-event-id", &self.event_id)
            .header("x-provider-timestamp", self.at.to_string())
            .header("x-provider-signature", self.signature())
            .body(self.body.clone())
            .await
    }
}

async fn send(app: &Application, event_id: &str, body: &Value) -> TestResponse {
    Post::new(PROBE_SECRET, event_id, body).to(app, PROBE).await
}

async fn rows() -> Vec<InboxEventRow> {
    across_tenants(async || {
        InboxEventRow::query()
            .order_by(InboxEventRow::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

async fn only_row() -> InboxEventRow {
    let mut rows = rows().await;
    assert_eq!(rows.len(), 1);

    rows.pop().unwrap()
}

async fn process(tenant: &Tenant, id: u64) -> Option<InboxStatus> {
    in_tenant("maju-jaya", async || {
        process_inbox::process(&inbox_ports(), tenant, id).await.unwrap()
    })
    .await
}

fn after(minutes: i64) -> Timestamp {
    NOW.parse::<Timestamp>().unwrap() + minutes.minutes()
}

async fn deaths() -> Vec<AuditEvent> {
    in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq("integrations.inbox_dead"))
            .get()
            .await
            .unwrap()
    })
    .await
}

#[test]
fn the_signature_covers_time_id_and_body_and_the_time_is_within_five_minutes() {
    let now: Timestamp = NOW.parse().unwrap();
    let body: &[u8] = br#"{"a":1}"#;
    let signed = |at: &str, id: &str, body: &[u8]| {
        let mut message = format!("{at}.{id}.").into_bytes();
        message.extend_from_slice(body);
        hmac_hex(SECRET, &message)
    };
    let at = now.as_second().to_string();
    let good = signed(&at, "evt-1", body);

    assert!(authentic(SECRET, &at, "evt-1", body, &good, now));
    assert!(!authentic(PROBE_SECRET, &at, "evt-1", body, &good, now));
    assert!(!authentic(SECRET, &at, "evt-2", body, &good, now));
    assert!(!authentic(SECRET, &at, "evt-1", br#"{"a":2}"#, &good, now));
    assert!(!authentic(SECRET, &at, "evt-1", body, &good[..63], now));
    assert!(!authentic(SECRET, &at, "evt-1", body, "", now));
    for (away, believed) in [(-301, false), (-300, true), (300, true), (301, false)] {
        let at = (now.as_second() + away).to_string();
        let signature = signed(&at, "evt-1", body);
        assert_eq!(
            authentic(SECRET, &at, "evt-1", body, &signature, now),
            believed,
            "{away} seconds"
        );
    }
    let signature = signed("sekarang", "evt-1", body);
    assert!(!authentic(SECRET, "sekarang", "evt-1", body, &signature, now));
}

#[test]
fn an_event_is_tried_again_after_1_5_30_and_120_minutes() {
    let waits: Vec<Option<i64>> = (1..=INBOX_TRIES + 1).map(retry_after).collect();

    assert_eq!(INBOX_TRIES, 5);
    assert_eq!(waits, [Some(1), Some(5), Some(30), Some(120), None, None]);
}

#[test]
fn what_the_sender_wrote_is_taken_out_of_an_error() {
    let payload =
        r#"{"reason":"Gaji terlalu kecil","reference":"sim-123","n":7,"ab":"ab","deep":[{"name":"Sari Wijaya"}]}"#;

    let said = scrubbed(
        "value \"Gaji terlalu kecil\" for sim-123 of Sari Wijaya is bad: ab",
        payload,
    );

    for secret in ["Gaji terlalu kecil", "sim-123", "Sari Wijaya"] {
        assert!(!said.contains(secret), "{said}");
    }
    assert!(said.contains("is bad: ab"), "a word of two letters stays: {said}");
    assert_eq!(scrubbed(&format!("got {payload}"), payload), "got [disunting]");
    assert_eq!(scrubbed("plain", "not json"), "plain");
    // One value inside another leaves nothing of the longer one behind.
    assert_eq!(
        scrubbed("who is Sari Wijaya", r#"{"a":"Sari","b":"Sari Wijaya"}"#),
        "who is [disunting]"
    );
}

#[laravel::test(app = create)]
async fn the_application_registers_the_signature_consumer(_app: Application) {
    let consumers = inbox_ports().consumers().all().await.unwrap();

    let names: Vec<&str> = consumers.iter().map(|consumer| consumer.name()).collect();
    assert_eq!(names, ["esign"]);
    assert_eq!(consumers[0].provider(), "simulasi");
}

#[laravel::test(app = with_provider)]
async fn refusals_answer_as_before_and_leave_no_row(app: Application) {
    company(&app).await;
    probes(&app);
    let signed = json!({ "tenant": tenant_id("maju-jaya"), "reference": "sim-1", "event": "signed" });
    let good = |id: &str, body: &Value| Post::new(SECRET, id, body);

    let mut wrong = good("evt-1", &signed);
    wrong.secret = PROBE_SECRET;
    wrong.to(&app, ESIGN).await.assert_status(401);
    for away in [-3600, -301, 301, 3600] {
        let mut stale = good("evt-1", &signed);
        stale.at = now() + away;
        stale.to(&app, ESIGN).await.assert_status(401);
    }
    // Signed, and then changed on the way.
    let post = good("evt-1", &signed);
    for (id, at, body) in [
        ("evt-2", post.at, post.body.clone()),
        ("evt-1", post.at + 1, post.body.clone()),
        ("evt-1", post.at, post.body.replace("signed", "declined")),
    ] {
        app.post(ESIGN)
            .header("content-type", "application/json")
            .header("x-event-id", id)
            .header("x-provider-timestamp", at.to_string())
            .header("x-provider-signature", post.signature())
            .body(body)
            .await
            .assert_status(401);
    }
    app.post(ESIGN)
        .header("content-type", "application/json")
        .body(signed.to_string())
        .await
        .assert_status(401);
    // A sender nobody is registered for, however well signed.
    good("evt-1", &signed)
        .to(&app, "/api/v1/hrms/integrations/webhooks/lain")
        .await
        .assert_status(404);
    let mut unheard = signed.clone();
    unheard["event"] = json!("shredded");
    good("evt-1", &unheard).to(&app, ESIGN).await.assert_status(422);
    good("", &signed).to(&app, ESIGN).await.assert_status(422);
    Post::new(SECRET, "evt-1", &json!("bukan objek"))
        .to(&app, ESIGN)
        .await
        .assert_status(422);
    for tenant in ["tidak-ada", ""] {
        let mut nowhere = signed.clone();
        nowhere["tenant"] = json!(tenant);
        good("evt-1", &nowhere).to(&app, ESIGN).await.assert_status(404);
    }

    assert!(rows().await.is_empty());
}

#[laravel::test(app = with_provider)]
async fn a_report_exactly_five_minutes_off_is_still_believed(app: Application) {
    company(&app).await;
    let body = json!({ "tenant": tenant_id("maju-jaya"), "reference": "sim-1", "event": "signed" });

    for (id, away) in [("evt-1", -300), ("evt-2", 300)] {
        let mut post = Post::new(SECRET, id, &body);
        post.at = now() + away;
        let answer = post.to(&app, ESIGN).await;
        assert_ne!(answer.status().as_u16(), 401, "{away} seconds");
    }
}

fn without_provider() -> Application {
    create()
}

#[laravel::test(app = without_provider)]
async fn without_a_secret_there_is_no_webhook(app: Application) {
    company(&app).await;
    let body = json!({ "tenant": tenant_id("maju-jaya"), "reference": "sim-1", "event": "signed" });

    Post::new(SECRET, "evt-1", &body)
        .to(&app, ESIGN)
        .await
        .assert_status(404);
    // Nor does an empty key sign anything.
    Post::new("", "evt-1", &body).to(&app, ESIGN).await.assert_status(404);

    assert!(rows().await.is_empty());
}

#[laravel::test(app = with_provider)]
async fn a_body_over_two_megabytes_is_refused(app: Application) {
    company(&app).await;
    probes(&app);
    let large = ping(json!({ "note": "x".repeat(2 * 1024 * 1024) }));

    send(&app, "evt-1", &large).await.assert_status(413);

    assert!(rows().await.is_empty());
}

#[laravel::test(app = with_provider)]
async fn throttle_still_applies(app: Application) {
    company(&app).await;
    let wrong = Post::new(PROBE_SECRET, "evt-1", &ping(json!({})));

    for _ in 0..60 {
        wrong.to(&app, ESIGN).await.assert_status(401);
    }
    wrong.to(&app, ESIGN).await.assert_status(429);
}

#[laravel::test(app = with_provider)]
async fn an_event_id_longer_than_can_be_kept_is_refused(app: Application) {
    company(&app).await;
    probes(&app);

    send(&app, &"e".repeat(121), &ping(json!({}))).await.assert_status(422);
    assert!(rows().await.is_empty());
    send(&app, &"e".repeat(120), &ping(json!({}))).await.assert_status(202);

    assert_eq!(only_row().await.event_id.len(), 120);
}

#[laravel::test(app = with_provider)]
async fn valid_signature_is_stored_and_answered_202_then_processed_by_the_job(app: Application) {
    let tenant = company(&app).await;
    let calls = probes(&app);
    let queue = laravel::queue::fake();
    let body = ping(json!({ "note": "apa adanya  " }));
    let post = Post::new(PROBE_SECRET, "evt-1", &body);

    let answer = app
        .post(PROBE)
        .header("content-type", "application/json")
        .header("x-correlation-id", "rantai-1")
        .header("x-event-id", "evt-1")
        .header("x-provider-timestamp", post.at.to_string())
        .header("x-provider-signature", post.signature())
        .body(post.body.clone())
        .await;

    answer.assert_status(202).assert_json(json!({ "status": "accepted" }));
    let row = only_row().await;
    assert_eq!(
        (row.consumer.as_str(), row.provider.as_str(), row.event_id.as_str()),
        ("uji", "uji", "evt-1")
    );
    assert_eq!((row.status.as_str(), row.attempts), ("received", 0));
    assert_eq!(row.tenant_id, tenant.id);
    assert_eq!(row.correlation_id.as_deref(), Some("rantai-1"));
    assert_eq!(row.received_at, NOW.parse::<Timestamp>().unwrap());
    assert!(calls.lock().unwrap().is_empty(), "nothing was processed in the request");
    queue.assert_pushed_times::<ProcessInboxJob>(1);
    queue.assert_pushed_where::<ProcessInboxJob>(|job| {
        job.tenant_public_id == tenant_id("maju-jaya")
            && job.correlation_id == "rantai-1"
            && job.event == row.id
            && job.idempotency_key == format!("inbox:{}:{}", tenant_id("maju-jaya"), row.id)
    });

    ProcessInboxJob::new(&tenant, row.id, "rantai-1")
        .handle()
        .await
        .unwrap();
    ProcessInboxJob::new(&tenant, row.id, "rantai-1")
        .handle()
        .await
        .unwrap();

    let done = only_row().await;
    assert_eq!((done.status.as_str(), done.attempts), ("processed", 1));
    assert_eq!(done.result.as_deref(), Some("applied"));
    assert_eq!(done.processed_at, Some(NOW.parse().unwrap()));
    assert_eq!((done.next_attempt_at, done.error), (None, None));
    assert_eq!(
        *calls.lock().unwrap(),
        [("uji", "evt-1".to_owned(), body.to_string(), "rantai-1".to_owned())]
    );
}

#[laravel::test(app = with_provider)]
async fn a_stored_event_is_queued_at_once(app: Application) {
    company(&app).await;
    let calls = probes(&app);

    // Without a fake the queue runs the job as it is dispatched.
    send(&app, "evt-1", &ping(json!({ "do": "ignore" })))
        .await
        .assert_status(202);

    assert_eq!(calls.lock().unwrap().len(), 1);
    let row = only_row().await;
    assert_eq!(
        (row.status.as_str(), row.result.as_deref()),
        ("processed", Some("ignored"))
    );
}

#[laravel::test(app = with_provider)]
async fn without_a_worker_the_command_processes_what_is_due(app: Application) {
    company(&app).await;
    let calls = probes(&app);
    let _queue = laravel::queue::fake();
    send(&app, "evt-1", &ping(json!({}))).await.assert_status(202);

    let ran = app.command("integrations:process-inbox").await;

    ran.assert_successful();
    assert!(ran.output().contains("1 diproses"), "{}", ran.output());
    let row = only_row().await;
    assert_eq!(row.status, "processed");
    assert_eq!(calls.lock().unwrap().len(), 1);
    // The command carries on the request's correlation id, as the job does.
    assert_eq!(Some(&calls.lock().unwrap()[0].3), row.correlation_id.as_ref());
}

#[laravel::test(app = with_provider)]
async fn same_event_twice_is_one_row_one_effect_and_answered_200_duplicate(app: Application) {
    company(&app).await;
    let calls = probes(&app);
    let queue = laravel::queue::fake();

    send(&app, "evt-1", &ping(json!({}))).await.assert_status(202);
    for body in [ping(json!({})), ping(json!({ "note": "lain" }))] {
        send(&app, "evt-1", &body)
            .await
            .assert_ok()
            .assert_json(json!({ "status": "duplicate" }));
    }
    queue.assert_pushed_times::<ProcessInboxJob>(1);
    app.command("integrations:process-inbox").await.assert_successful();
    send(&app, "evt-1", &ping(json!({}))).await.assert_ok();
    app.command("integrations:process-inbox").await.assert_successful();

    assert_eq!(rows().await.len(), 1);
    assert_eq!(calls.lock().unwrap().len(), 1);
}

#[laravel::test(app = with_provider)]
async fn consumers_dedupe_independently(app: Application) {
    company(&app).await;
    let calls = probes(&app);

    send(&app, "evt-1", &ping(json!({}))).await.assert_status(202);
    Post::new(PROBE_SECRET, "evt-1", &ping(json!({})))
        .to(&app, OTHER_PROBE)
        .await
        .assert_status(202);

    let consumers: Vec<String> = rows().await.into_iter().map(|row| row.consumer).collect();
    assert_eq!(consumers, ["uji", "uji-dua"]);
    let called: Vec<&str> = calls.lock().unwrap().iter().map(|call| call.0).collect();
    assert_eq!(called, ["uji", "uji-dua"]);
}

#[laravel::test(app = with_provider)]
async fn payload_is_sealed_at_rest(app: Application) {
    company(&app).await;
    probes(&app);
    let _queue = laravel::queue::fake();
    let body = ping(json!({ "reason": "Gaji terlalu kecil", "name": "Sari Wijaya" }));

    send(&app, "evt-1", &body).await.assert_status(202);

    let kept = in_tenant("maju-jaya", async || {
        laravel::db::query!("SELECT payload FROM inbox_events")
            .scalar::<String>()
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    for word in ["Gaji", "Sari", "ping", "sim-"] {
        assert!(!kept.contains(word), "{word} is readable in {kept}");
    }
    assert_eq!(
        laravel::crypt::decrypt_string(&kept).unwrap(),
        body.to_string(),
        "sealed with the application's key"
    );
    let audit = in_tenant("maju-jaya", async || AuditEvent::all().await.unwrap()).await;
    assert!(audit.iter().all(|event| !format!("{:?}", event.meta).contains("Gaji")));
}

#[laravel::test(app = with_provider)]
async fn failed_processing_retries_then_goes_dead(app: Application) {
    let tenant = company(&app).await;
    let calls = probes(&app);
    let _queue = laravel::queue::fake();
    send(
        &app,
        "evt-1",
        &ping(json!({ "do": "fail", "note": "rahasia-di-badan" })),
    )
    .await
    .assert_status(202);
    let id = only_row().await.id;

    let mut elapsed = 0;
    for (tries, wait) in [(1, 1), (2, 5), (3, 30), (4, 120)] {
        assert_eq!(process(&tenant, id).await, Some(InboxStatus::Failed));
        let row = only_row().await;
        assert_eq!((row.status.as_str(), row.attempts), ("failed", tries));
        assert_eq!(row.next_attempt_at, Some(after(elapsed + wait)));
        assert_eq!(
            row.error.as_deref(),
            Some("Galat saat memproses; rinciannya ada di log.")
        );
        // Not before its time.
        app.travel_to(after(elapsed + wait) - 1.seconds());
        assert_eq!(process(&tenant, id).await, None);
        elapsed += wait;
        app.travel_to(after(elapsed));
    }
    assert!(deaths().await.is_empty());
    assert_eq!(process(&tenant, id).await, Some(InboxStatus::Dead));

    let row = only_row().await;
    assert_eq!((row.status.as_str(), row.attempts), ("dead", 5));
    assert_eq!((row.next_attempt_at, row.dead_at), (None, Some(after(elapsed))));
    assert!(!row.error.unwrap().contains("rahasia-di-badan"));
    let audit = deaths().await;
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].subject.as_deref(), Some(format!("inbox_event:{id}").as_str()));
    assert_eq!(audit[0].actor_sub, None);
    assert_eq!(
        audit[0].meta.0,
        json!({ "attempts": 5, "consumer": "uji", "event_id": "evt-1" })
    );
    app.travel_to(after(elapsed + 10_000));
    assert_eq!(process(&tenant, id).await, None);
    assert_eq!(calls.lock().unwrap().len(), 5);
}

#[laravel::test(app = with_provider)]
async fn something_nobody_knows_yet_is_tried_again(app: Application) {
    company(&app).await;
    probes(&app);

    send(&app, "evt-1", &ping(json!({ "do": "unknown" })))
        .await
        .assert_status(202);

    let row = only_row().await;
    assert_eq!((row.status.as_str(), row.attempts), ("failed", 1));
    assert_eq!(row.error.as_deref(), Some("Konsumen tidak mengenal isinya."));
    assert_eq!(row.result, None);
}

#[laravel::test(app = with_provider)]
async fn the_command_counts_what_it_did(app: Application) {
    company(&app).await;
    probes(&app);
    let _queue = laravel::queue::fake();
    send(&app, "evt-1", &ping(json!({}))).await.assert_status(202);
    send(&app, "evt-2", &ping(json!({ "do": "fail" })))
        .await
        .assert_status(202);
    send(&app, "evt-3", &ping(json!({}))).await.assert_status(202);

    let ran = app.command("integrations:process-inbox").await;

    ran.assert_successful();
    assert!(
        ran.output().contains("2 diproses, 1 dicoba lagi nanti, 0 mati"),
        "{}",
        ran.output()
    );
}

#[laravel::test(app = with_provider)]
async fn a_dead_mark_and_its_audit_are_written_together(app: Application) {
    let tenant = company(&app).await;
    probes(&app);
    let _queue = laravel::queue::fake();
    send(&app, "evt-1", &ping(json!({ "do": "fail" })))
        .await
        .assert_status(202);
    let id = only_row().await.id;
    in_tenant("maju-jaya", async || {
        update!(InboxEventRow::query().filter(InboxEventRow::id.eq(id)) { attempts: 4 })
            .await
            .unwrap();
    })
    .await;
    break_audit("maju-jaya", true);

    let tried = in_tenant("maju-jaya", async || {
        process_inbox::process(&inbox_ports(), &tenant, id).await
    })
    .await;

    assert!(tried.is_err());
    assert_eq!(only_row().await.status, "processing");
    break_audit("maju-jaya", false);
    app.travel_to(after(5));
    assert_eq!(process(&tenant, id).await, Some(InboxStatus::Dead));
    assert_eq!(deaths().await.len(), 1);
}

#[laravel::test(app = with_provider)]
async fn two_runs_at_once_hand_an_event_over_once(app: Application) {
    let tenant = company(&app).await;
    let calls = probes(&app);
    let _queue = laravel::queue::fake();
    send(&app, "evt-1", &ping(json!({ "do": "slow" })))
        .await
        .assert_status(202);
    let id = only_row().await.id;

    let both = in_tenant("maju-jaya", async || {
        let ports = inbox_ports();
        tokio::join!(
            process_inbox::process(&ports, &tenant, id),
            process_inbox::process(&ports, &tenant, id)
        )
    })
    .await;

    let mut ended = [both.0.unwrap(), both.1.unwrap()];
    ended.sort_by_key(Option::is_some);
    assert_eq!(ended, [None, Some(InboxStatus::Processed)]);
    assert_eq!(calls.lock().unwrap().len(), 1);
    assert_eq!(only_row().await.attempts, 1);
}

#[laravel::test(app = with_provider)]
async fn a_run_that_stopped_halfway_is_taken_up_after_the_lease(app: Application) {
    let tenant = company(&app).await;
    let calls = probes(&app);
    let _queue = laravel::queue::fake();
    send(&app, "evt-1", &ping(json!({ "do": "stall" })))
        .await
        .assert_status(202);
    let id = only_row().await.id;
    // A run claimed it, reached the consumer, and was never heard of again.
    in_tenant("maju-jaya", async || {
        let ports = inbox_ports();
        tokio::select! {
            ended = process_inbox::process(&ports, &tenant, id) => panic!("the run ended: {ended:?}"),
            () = async {
                while calls.lock().unwrap().is_empty() {
                    tokio::task::yield_now().await;
                }
            } => {}
        }
    })
    .await;

    app.travel_to(after(4));
    assert_eq!(process(&tenant, id).await, None);
    app.travel_to(after(5));
    assert_eq!(process(&tenant, id).await, Some(InboxStatus::Processed));

    assert_eq!(only_row().await.attempts, 2);
    assert_eq!(calls.lock().unwrap().len(), 2);
}

#[laravel::test(app = with_provider)]
async fn an_event_whose_last_run_never_ended_is_dead_without_another(app: Application) {
    let tenant = company(&app).await;
    let calls = probes(&app);
    let _queue = laravel::queue::fake();
    send(&app, "evt-1", &ping(json!({}))).await.assert_status(202);
    let id = only_row().await.id;
    in_tenant("maju-jaya", async || {
        update!(InboxEventRow::query().filter(InboxEventRow::id.eq(id)) {
            status: "processing".to_owned(),
            attempts: 5,
        })
        .await
        .unwrap();
    })
    .await;

    assert_eq!(process(&tenant, id).await, Some(InboxStatus::Dead));

    assert!(calls.lock().unwrap().is_empty());
    assert_eq!(deaths().await.len(), 1);
}

#[laravel::test(app = with_provider)]
async fn an_event_for_a_consumer_that_is_gone_is_tried_again(app: Application) {
    let tenant = company(&app).await;
    probes(&app);
    let _queue = laravel::queue::fake();
    send(&app, "evt-1", &ping(json!({}))).await.assert_status(202);
    let id = only_row().await.id;
    app.swap(InboundConsumers(vec![Arc::new(ESignConsumer)]));

    assert_eq!(process(&tenant, id).await, Some(InboxStatus::Failed));

    assert_eq!(only_row().await.error.as_deref(), Some("Konsumen tidak terdaftar."));
}

#[laravel::test(app = with_provider)]
async fn only_the_run_that_holds_an_event_says_how_it_ended(app: Application) {
    let tenant = company(&app).await;
    let _queue = laravel::queue::fake();
    probes(&app);
    send(&app, "evt-1", &ping(json!({}))).await.assert_status(202);
    let id = only_row().await.id;

    in_tenant("maju-jaya", async || {
        let ports = inbox_ports();
        let (inbox, scope) = (ports.inbox(), TenantScope::of(&tenant));
        let first = inbox.claim(scope, id, after(0), after(5)).await.unwrap().unwrap();
        let second = inbox.claim(scope, id, after(5), after(10)).await.unwrap().unwrap();
        assert_eq!((first.attempts, second.attempts), (1, 2));

        assert!(!inbox.processed(scope, id, 1, "applied", after(6)).await.unwrap());
        assert!(!inbox.retry_at(scope, id, 1, after(7), "lambat").await.unwrap());
        assert!(!inbox.dead(scope, id, 1, after(6), "lambat").await.unwrap());
        assert!(inbox.processed(scope, id, 2, "applied", after(6)).await.unwrap());
        assert!(!inbox.retry_at(scope, id, 2, after(7), "lambat").await.unwrap());
        assert!(!inbox.dead(scope, id, 2, after(7), "lambat").await.unwrap());
        assert!(inbox.claim(scope, id, after(100), after(105)).await.unwrap().is_none());
    })
    .await;

    assert_eq!(only_row().await.status, "processed");
}

#[laravel::test(app = with_provider)]
async fn isolation(app: Application) {
    let tenant = company(&app).await;
    let other = tenant_of("sentosa").await;
    probes(&app);
    let _queue = laravel::queue::fake();

    // Each organisation's report is stored in its own database.
    let mut theirs = ping(json!({}));
    theirs["tenant"] = json!(tenant_id("sentosa"));
    send(&app, "evt-1", &ping(json!({}))).await.assert_status(202);
    send(&app, "evt-1", &theirs).await.assert_status(202);
    for (slug, owner) in [("maju-jaya", &tenant), ("sentosa", &other)] {
        let kept = in_tenant(slug, async || InboxEventRow::all().await.unwrap()).await;
        assert_eq!(kept.len(), 1, "{slug}");
        assert_eq!(kept[0].tenant_id, owner.id, "{slug}");
    }

    // A row of another tenant in this database is nobody's business here.
    in_tenant("maju-jaya", async || {
        let ports = inbox_ports();
        let (inbox, scope) = (ports.inbox(), TenantScope::of(&tenant));
        let id = InboxEventRow::all().await.unwrap()[0].id;
        update!(InboxEventRow::query().filter(InboxEventRow::id.eq(id)) { tenant_id: tenant.id + 1000 })
            .await
            .unwrap();

        assert!(inbox.find(scope, id).await.unwrap().is_none());
        assert!(inbox.due(scope, after(0), 10).await.unwrap().is_empty());
        assert!(inbox.claim(scope, id, after(0), after(5)).await.unwrap().is_none());
        update!(InboxEventRow::query().filter(InboxEventRow::id.eq(id)) {
            status: "processing".to_owned(),
            attempts: 1,
        })
        .await
        .unwrap();
        assert!(!inbox.processed(scope, id, 1, "applied", after(0)).await.unwrap());
        assert!(!inbox.retry_at(scope, id, 1, after(1), "galat").await.unwrap());
        assert!(!inbox.dead(scope, id, 1, after(1), "galat").await.unwrap());
        assert_eq!(process_inbox::process(&ports, &tenant, id).await.unwrap(), None);
        let mine = NewInbox {
            consumer: "uji".to_owned(),
            provider: "uji".to_owned(),
            event_id: "evt-1".to_owned(),
            payload: "{}".to_owned(),
            correlation_id: "rantai".to_owned(),
        };
        assert!(inbox.add(scope, &mine, after(0)).await.unwrap().is_some());
        assert!(inbox.add(scope, &mine, after(0)).await.unwrap().is_none());
    })
    .await;
}

#[laravel::test(app = with_provider)]
async fn a_report_that_cannot_be_stored_is_not_accepted(app: Application) {
    company(&app).await;
    probes(&app);
    break_writes_to("maju-jaya", "hrms.inbox_events", true);

    send(&app, "evt-1", &ping(json!({}))).await.assert_status(500);

    break_writes_to("maju-jaya", "hrms.inbox_events", false);
    assert!(rows().await.is_empty());
}
