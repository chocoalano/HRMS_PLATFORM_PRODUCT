//! The one queue of what failed: the five sources in one list, what of a body may be seen, sending
//! again as it was, setting aside with a reason, and that what was set aside stays aside.

use laravel::http::client;
use laravel::model::{create as insert, update};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::subscription_tests::{SECRET, URL_A, audits, office, person, register, switch, variables};
use crate::domains::integrations::application::ports::{DeadLetterPorts, InboxPorts, Ports};
use crate::domains::integrations::domain::repositories::{DeliveryRepository, InboxRepository};
use crate::domains::integrations::domain::{HIDDEN, NewInbox, Outgoing, mask, mask_notice};
use crate::domains::integrations::infrastructure::records::{AccountingDelivery, InboxEventRow, WebhookDeliveryRow};
use crate::domains::integrations::manage_dead_letters::{self, Bulk};
use crate::domains::integrations::{
    DeadLetter, DeadLetterRefusal, DeliveryStatus, EndpointCommand, Masked, Source, dead_letter_ports, deliver_events,
    deliver_webhooks, inbox_ports, manage_endpoint, ports, process_inbox, webhook_ports_with,
};
use crate::shared::events::{self, DeadLetterAction, Envelope, OutboxEvent};
use crate::shared::notifications::{self, Delivery as EmailDelivery, Notice};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::tenant;
use crate::testing::fixtures::{self as common, break_audit, create, in_tenant, tenant_id};

const CREATED: &str = "hrms.employee.created.v1";
const GLOBAL: &str = "https://platform.example.test/events";
const GLOBAL_SECRET: &str = "rahasia-webhook-platform-000001";
const ACCOUNTING: &str = "https://akuntansi.example.test/hrms/events";
const ACCOUNTING_SECRET: &str = "rahasia-penandatangan-akuntansi-01";
const KEY: &str = "6f1c2a52-8d0e-4c1b-9a57-3e0d1b7a4c11:2026-12:v1";
const OUTBOX_ERROR: &str = "the receiver answered HTTP 503";
const WEBHOOK_ERROR: &str = "Penerima menjawab HTTP 500";
const ACCOUNTING_ERROR: &str = "Penerima tidak dapat dihubungi";
const INBOX_ERROR: &str = "Konsumen tidak mengenal isinya.";
const EMAIL_ERROR: &str = "Penyedia email menolak atau tidak bisa dihubungi.";

/// The platform's own webhook is set, so that the relay sends to it.
fn delivering() -> Application {
    common::configure(&FakePlatform::new())
        .with_env("HRMS_WEBHOOK_URL", GLOBAL)
        .with_env("HRMS_WEBHOOK_SECRET", GLOBAL_SECRET)
        .create()
}

fn now() -> Timestamp {
    laravel::now().timestamp()
}

async fn here<T>(work: impl AsyncFnOnce(Tenant) -> T) -> T {
    in_tenant("maju-jaya", async || work(tenant().await).await).await
}

// One item of each source, made and then failed.

async fn publish(name: &str, subject: &str, payload: Value) -> u64 {
    here(async |tenant| {
        events::publish(&tenant, None, name, subject, payload).await.unwrap();
        events::latest_id(TenantScope::of(&tenant)).await.unwrap()
    })
    .await
}

async fn fail_outbox_row(id: u64) {
    here(async |_| {
        update!(OutboxEvent::query().filter(OutboxEvent::id.eq(id)) {
            attempts: 10,
            failed_at: Some(now()),
            last_error: Some(OUTBOX_ERROR.to_owned()),
        })
        .await
        .unwrap();
    })
    .await
}

fn employee(number: &str) -> Value {
    json!({ "employee_id": 7, "employee_number": number, "fields": ["phone"] })
}

async fn failed_outbox(subject: &str) -> u64 {
    let id = publish(CREATED, subject, employee(subject)).await;
    fail_outbox_row(id).await;

    id
}

/// A delivery to the subscriber of `hrms.employee.*`, which is registered first when there is none.
async fn webhook_delivery(subject: &str) -> u64 {
    let subscribed = here(async |_| {
        crate::domains::integrations::infrastructure::records::IntegrationSubscription::query()
            .first()
            .await
            .unwrap()
            .is_some()
    })
    .await;
    if !subscribed {
        register(URL_A, &["hrms.employee.*"]).await;
    }
    publish(CREATED, subject, employee(subject)).await;
    events::relay().await.unwrap();

    here(async |_| {
        WebhookDeliveryRow::query()
            .order_by(WebhookDeliveryRow::id.desc())
            .first()
            .await
            .unwrap()
            .expect("a delivery")
            .id
    })
    .await
}

async fn fail_webhook_row(id: u64) {
    here(async |_| {
        update!(WebhookDeliveryRow::query().filter(WebhookDeliveryRow::id.eq(id)) {
            status: "failed".to_owned(),
            attempts: 6,
            next_attempt_at: None::<Timestamp>,
            failed_at: Some(now()),
            last_status: Some(500),
            last_error: Some(WEBHOOK_ERROR.to_owned()),
        })
        .await
        .unwrap();
    })
    .await
}

async fn failed_webhook(subject: &str) -> u64 {
    let id = webhook_delivery(subject).await;
    fail_webhook_row(id).await;

    id
}

fn accounting_body(key: &str) -> String {
    json!({
        "event_id": key,
        "name": "hrms.payroll.cutoff.v4",
        "subject": "payroll:2026-12",
        "payload": { "period": "2026-12", "total": 16_250_000, "lines": [{ "name": "Sari Wijaya", "net": 9_000_000 }] },
    })
    .to_string()
}

async fn accounting_delivery(key: &str) -> u64 {
    here(async |tenant| {
        let outgoing = Outgoing {
            event_name: "hrms.payroll.cutoff.v4".to_owned(),
            idempotency_key: key.to_owned(),
            subject: "payroll:2026-12".to_owned(),
            body: accounting_body(key),
            correlation_id: Some("rantai".to_owned()),
        };
        let scope = TenantScope::of(&tenant);
        assert!(ports().deliveries().add(scope, &outgoing).await.unwrap());

        ports().deliveries().by_key(scope, key).await.unwrap().unwrap().id
    })
    .await
}

async fn fail_accounting_row(id: u64) {
    here(async |_| {
        update!(AccountingDelivery::query().filter(AccountingDelivery::id.eq(id)) {
            status: DeliveryStatus::Failed,
            attempts: 6,
            next_attempt_at: None::<Timestamp>,
            failed_at: Some(now()),
            last_error: Some(ACCOUNTING_ERROR.to_owned()),
        })
        .await
        .unwrap();
    })
    .await
}

async fn failed_accounting(key: &str) -> u64 {
    let id = accounting_delivery(key).await;
    fail_accounting_row(id).await;

    id
}

fn report(event_id: &str) -> NewInbox {
    NewInbox {
        consumer: "esign".to_owned(),
        provider: "simulasi".to_owned(),
        event_id: event_id.to_owned(),
        payload: json!({
            "tenant": tenant_id("maju-jaya"),
            "event": "signed",
            "reference": "surat-rahasia-9",
            "reason": "Sari Wijaya menolak",
        })
        .to_string(),
        correlation_id: "rantai".to_owned(),
    }
}

async fn inbox_event(event_id: &str) -> u64 {
    here(async |tenant| {
        inbox_ports()
            .inbox()
            .add(TenantScope::of(&tenant), &report(event_id), now())
            .await
            .unwrap()
            .expect("stored")
    })
    .await
}

async fn fail_inbox_row(id: u64) {
    here(async |_| {
        update!(InboxEventRow::query().filter(InboxEventRow::id.eq(id)) {
            status: "dead".to_owned(),
            attempts: 5,
            next_attempt_at: None::<Timestamp>,
            dead_at: Some(now()),
            error: Some(INBOX_ERROR.to_owned()),
        })
        .await
        .unwrap();
    })
    .await
}

async fn dead_inbox(event_id: &str) -> u64 {
    let id = inbox_event(event_id).await;
    fail_inbox_row(id).await;

    id
}

async fn email_delivery(key: &str) -> u64 {
    here(async |tenant| {
        let notice = Notice {
            key,
            title: "Cuti sakit Sari Wijaya menunggu",
            link: Some("/approvals"),
        };
        notifications::deliver(&tenant, "sub-sari", &notice).await.unwrap();

        EmailDelivery::query()
            .order_by(EmailDelivery::id.desc())
            .first()
            .await
            .unwrap()
            .expect("a delivery")
            .id
    })
    .await
}

async fn fail_email_row(id: u64) {
    here(async |_| {
        update!(EmailDelivery::query().filter(EmailDelivery::id.eq(id)) {
            status: "failed".to_owned(),
            attempts: 5,
            last_error: Some(EMAIL_ERROR.to_owned()),
        })
        .await
        .unwrap();
    })
    .await
}

async fn failed_email(key: &str) -> u64 {
    let id = email_delivery(key).await;
    fail_email_row(id).await;

    id
}

/// One failed item of each source, in the order of `Source::ALL`.
async fn one_of_each() -> [(Source, u64); 5] {
    [
        (Source::Outbox, failed_outbox("E-001").await),
        (Source::Webhook, failed_webhook("E-002").await),
        (Source::Accounting, failed_accounting(KEY).await),
        (Source::Inbox, dead_inbox("evt-1").await),
        (Source::Notification, failed_email("satu").await),
    ]
}

/// An item that waits or went: it is nobody's to send again.
async fn one_that_did_not_fail(source: Source) -> u64 {
    match source {
        Source::Outbox => publish(CREATED, "E-100", employee("E-100")).await,
        Source::Webhook => webhook_delivery("E-101").await,
        Source::Accounting => accounting_delivery("kunci-lain:2026-12:v1").await,
        Source::Inbox => inbox_event("evt-baru").await,
        Source::Notification => email_delivery("lain").await,
    }
}

// What a row says now: its status, its tries, its event id or key, and its body.

#[derive(Debug, PartialEq)]
struct Row {
    status: String,
    attempts: i32,
    reference: String,
    body: String,
}

async fn row(source: Source, id: u64) -> Row {
    here(async |_| match source {
        Source::Outbox => {
            let row = OutboxEvent::query()
                .filter(OutboxEvent::id.eq(id))
                .first()
                .await
                .unwrap()
                .unwrap();
            let status = match (row.published_at, row.failed_at) {
                (Some(_), _) => "published",
                (None, Some(_)) => "failed",
                (None, None) => "waiting",
            };
            assert!(row.failed_at.is_some() || row.next_attempt_at.is_none() || status == "waiting");

            Row {
                status: status.to_owned(),
                attempts: row.attempts,
                reference: row.event_id.clone(),
                body: row.payload.0.to_string(),
            }
        }
        Source::Webhook => {
            let row = WebhookDeliveryRow::query()
                .filter(WebhookDeliveryRow::id.eq(id))
                .first()
                .await
                .unwrap()
                .unwrap();

            Row {
                status: row.status,
                attempts: row.attempts,
                reference: row.event_id,
                body: row.body,
            }
        }
        Source::Accounting => {
            let row = AccountingDelivery::query()
                .filter(AccountingDelivery::id.eq(id))
                .first()
                .await
                .unwrap()
                .unwrap();

            Row {
                status: row.status.as_str().to_owned(),
                attempts: row.attempts,
                reference: row.idempotency_key,
                body: row.body,
            }
        }
        Source::Inbox => {
            let row = InboxEventRow::query()
                .filter(InboxEventRow::id.eq(id))
                .first()
                .await
                .unwrap()
                .unwrap();

            Row {
                status: row.status,
                attempts: row.attempts,
                reference: row.event_id,
                body: row.payload.into_inner(),
            }
        }
        Source::Notification => {
            let row = EmailDelivery::query()
                .filter(EmailDelivery::id.eq(id))
                .first()
                .await
                .unwrap()
                .unwrap();

            Row {
                status: row.status,
                attempts: row.attempts,
                reference: format!("notification:{}", row.notification_id),
                body: row.channel,
            }
        }
    })
    .await
}

fn failed_status(source: Source) -> &'static str {
    if source == Source::Inbox { "dead" } else { "failed" }
}

fn waiting_status(source: Source) -> &'static str {
    match source {
        Source::Outbox => "waiting",
        Source::Webhook | Source::Accounting => "pending",
        Source::Inbox => "received",
        Source::Notification => "queued",
    }
}

// The use cases, as a person of the company.

async fn list_as(sub: &str, source: Option<Source>) -> Result<Vec<DeadLetter>, DeadLetterRefusal> {
    here(async |tenant| {
        let actor = person(sub).await;
        manage_dead_letters::list(&dead_letter_ports(), &tenant, &actor, source)
            .await
            .unwrap()
    })
    .await
}

async fn list() -> Vec<DeadLetter> {
    list_as("sub-sari", None).await.expect("allowed")
}

async fn listed() -> Vec<(Source, u64)> {
    list().await.iter().map(|letter| (letter.source, letter.id)).collect()
}

async fn show_as(sub: &str, source: Source, id: u64) -> Result<(DeadLetter, Masked), DeadLetterRefusal> {
    here(async |tenant| {
        let actor = person(sub).await;
        manage_dead_letters::show(&dead_letter_ports(), &tenant, &actor, source, id)
            .await
            .unwrap()
    })
    .await
}

async fn resend_as(sub: &str, source: Source, id: u64) -> Result<(), DeadLetterRefusal> {
    here(async |tenant| {
        let actor = person(sub).await;
        manage_dead_letters::resend(&dead_letter_ports(), &tenant, &actor, source, id)
            .await
            .unwrap()
    })
    .await
}

async fn resend(source: Source, id: u64) -> Result<(), DeadLetterRefusal> {
    resend_as("sub-sari", source, id).await
}

async fn discard_as(sub: &str, source: Source, id: u64, reason: &str) -> Result<(), DeadLetterRefusal> {
    here(async |tenant| {
        let actor = person(sub).await;
        manage_dead_letters::discard(&dead_letter_ports(), &tenant, &actor, source, id, reason)
            .await
            .unwrap()
    })
    .await
}

async fn discard(source: Source, id: u64) -> Result<(), DeadLetterRefusal> {
    discard_as("sub-sari", source, id, "Penerimanya sudah tidak dipakai").await
}

async fn resend_many_as(sub: &str, source: Source, ids: &[u64]) -> Result<Bulk, DeadLetterRefusal> {
    here(async |tenant| {
        let actor = person(sub).await;
        manage_dead_letters::resend_many(&dead_letter_ports(), &tenant, &actor, source, ids)
            .await
            .unwrap()
    })
    .await
}

async fn actions() -> Vec<DeadLetterAction> {
    here(async |_| {
        DeadLetterAction::query()
            .order_by(DeadLetterAction::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

#[laravel::test(app = create)]
async fn lists_failed_items_of_all_five_sources_newest_first_with_source_and_reason(app: Application) {
    office(&app).await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await;
    // Failed in an order that is neither that of the sources nor of their numbers.
    let accounting = accounting_delivery(KEY).await;
    let outbox = publish(CREATED, "E-001", employee("E-001")).await;
    let email = email_delivery("satu").await;
    let webhook = webhook_delivery("E-002").await;
    let inbox = inbox_event("evt-1").await;
    for source in Source::ALL {
        one_that_did_not_fail(source).await;
    }
    assert!(list().await.is_empty());

    let order = [
        (Source::Accounting, accounting),
        (Source::Outbox, outbox),
        (Source::Notification, email),
        (Source::Webhook, webhook),
        (Source::Inbox, inbox),
    ];
    let mut at = Vec::new();
    for (source, id) in order {
        app.travel(1.minutes());
        at.push(here(async |_| now()).await);
        match source {
            Source::Outbox => fail_outbox_row(id).await,
            Source::Webhook => fail_webhook_row(id).await,
            Source::Accounting => fail_accounting_row(id).await,
            Source::Inbox => fail_inbox_row(id).await,
            Source::Notification => fail_email_row(id).await,
        }
    }

    let letters = list().await;

    let found: Vec<(Source, u64)> = letters.iter().map(|letter| (letter.source, letter.id)).collect();
    let mut newest_first = order;
    newest_first.reverse();
    assert_eq!(found, newest_first);
    at.reverse();
    for (letter, failed_at) in letters.iter().zip(at) {
        assert_eq!(
            letter.failed_at.as_second(),
            failed_at.as_second(),
            "{:?}",
            letter.source
        );
    }
    let said: Vec<(&str, Option<&str>, Option<&str>, u32)> = letters
        .iter()
        .map(|letter| {
            (
                letter.event.as_str(),
                letter.target.as_deref(),
                letter.error.as_deref(),
                letter.attempts,
            )
        })
        .collect();
    let subscription = subscription.id.to_string();
    assert_eq!(
        said,
        [
            ("webhook masuk", Some("esign"), Some(INBOX_ERROR), 5),
            (CREATED, Some(subscription.as_str()), Some(WEBHOOK_ERROR), 6),
            ("approvals", Some("email"), Some(EMAIL_ERROR), 5),
            (CREATED, None, Some(OUTBOX_ERROR), 10),
            ("hrms.payroll.cutoff.v4", None, Some(ACCOUNTING_ERROR), 6),
        ]
    );
    for letter in &letters {
        assert_eq!(letter.reference, row(letter.source, letter.id).await.reference);
    }
    for source in Source::ALL {
        let one = list_as("sub-sari", Some(source)).await.unwrap();
        assert_eq!(one.len(), 1, "{source:?}");
        assert_eq!(one[0].source, source);
    }
}

#[laravel::test(app = create)]
async fn each_source_gives_its_latest_failures_first(app: Application) {
    office(&app).await;
    let older = one_of_each().await;
    app.travel(1.minutes());
    let newer = [
        (Source::Outbox, failed_outbox("E-011").await),
        (Source::Webhook, failed_webhook("E-012").await),
        (Source::Accounting, failed_accounting("dua:2026-12:v1").await),
        (Source::Inbox, dead_inbox("evt-2").await),
        (Source::Notification, failed_email("dua").await),
    ];
    app.travel(1.minutes());
    let newest = [
        (Source::Outbox, failed_outbox("E-021").await),
        (Source::Webhook, failed_webhook("E-022").await),
        (Source::Accounting, failed_accounting("tiga:2026-12:v1").await),
        (Source::Inbox, dead_inbox("evt-3").await),
        (Source::Notification, failed_email("tiga").await),
    ];
    // The middle number fails again last, so that the order is by the time and by neither end of
    // the numbers.
    app.travel(1.minutes());
    for (source, id) in newer {
        match source {
            Source::Outbox => fail_outbox_row(id).await,
            Source::Webhook => fail_webhook_row(id).await,
            Source::Accounting => fail_accounting_row(id).await,
            Source::Inbox => fail_inbox_row(id).await,
            Source::Notification => fail_email_row(id).await,
        }
    }

    for (at, source) in Source::ALL.into_iter().enumerate() {
        let latest = here(async |tenant| {
            dead_letter_ports()
                .dead_letters(source)
                .failed(&tenant, 3)
                .await
                .unwrap()
        })
        .await;
        let ids: Vec<u64> = latest.iter().map(|letter| letter.id).collect();
        assert_eq!(ids, [newer[at].1, newest[at].1, older[at].1], "{source:?}");
    }
}

#[laravel::test(app = create)]
async fn the_list_stops_at_200_and_keeps_the_latest(app: Application) {
    office(&app).await;
    let first = publish(CREATED, "E-000", employee("E-000")).await;
    for number in 1..=200 {
        publish(CREATED, &format!("E-{number:03}"), employee("E")).await;
    }
    here(async |_| {
        update!(OutboxEvent::query().filter(OutboxEvent::id.gt(first)) { failed_at: Some(now()) })
            .await
            .unwrap();
    })
    .await;
    app.travel(1.minutes());
    // The oldest number, failed last.
    fail_outbox_row(first).await;
    app.travel(1.minutes());
    let email = failed_email("satu").await;

    let found = listed().await;

    assert_eq!(found.len(), 200);
    assert_eq!(found[0], (Source::Notification, email));
    assert_eq!(found[1], (Source::Outbox, first));
}

#[laravel::test(app = create)]
async fn resend_keeps_event_id_and_body_and_only_accepts_failed_status(app: Application) {
    office(&app).await;
    let made = one_of_each().await;

    for (source, id) in made {
        let before = row(source, id).await;
        assert_eq!(before.status, failed_status(source), "{source:?}");

        assert_eq!(resend(source, id).await, Ok(()), "{source:?}");

        let after = row(source, id).await;
        assert_eq!(after.status, waiting_status(source), "{source:?}");
        assert_eq!(after.attempts, 0, "{source:?}");
        assert_eq!(after.reference, before.reference, "{source:?}");
        assert_eq!(after.body, before.body, "{source:?}");
    }
    assert!(listed().await.is_empty());

    for source in Source::ALL {
        let waiting = one_that_did_not_fail(source).await;
        let before = row(source, waiting).await;
        assert_eq!(
            resend(source, waiting).await,
            Err(DeadLetterRefusal::NotFailed),
            "{source:?}"
        );
        assert_eq!(row(source, waiting).await, before, "{source:?}");
        assert_eq!(
            resend(source, 999_999).await,
            Err(DeadLetterRefusal::NotFailed),
            "{source:?}"
        );
    }
}

#[laravel::test(app = create)]
async fn a_resend_is_audited_by_the_source_it_belongs_to(app: Application) {
    office(&app).await;
    let made = one_of_each().await;
    let before = audits("integrations.").await.len();

    for (source, id) in made {
        let reference = row(source, id).await.reference;
        resend(source, id).await.unwrap();
        assert_eq!(resend(source, id).await, Err(DeadLetterRefusal::NotFailed));

        let written = audits("integrations.").await;
        let last = written.last().unwrap();
        match source {
            Source::Webhook => assert_eq!(last.action, "integrations.webhook_resent"),
            Source::Accounting => assert_eq!(last.action, "integrations.delivery_resent"),
            Source::Outbox | Source::Inbox | Source::Notification => {
                assert_eq!(last.action, "integrations.dead_letter_resent");
                assert_eq!(last.subject, Some(format!("{}:{id}", source.object())));
                let meta = last.meta.0.clone();
                assert_eq!(meta["source"], source.as_str());
                assert_eq!(meta["item"], id);
                assert_eq!(meta["reference"], reference);
                assert_eq!(meta.as_object().unwrap().len(), 4, "{meta}");
                assert!(meta["event"].is_string());
            }
        }
        assert_eq!(last.actor_sub.as_deref(), Some("sub-sari"));
    }

    // One each, and none for the second asking.
    assert_eq!(audits("integrations.").await.len(), before + 5);
}

#[laravel::test(app = create)]
async fn resend_twice_in_a_row_makes_one_delivery(app: Application) {
    office(&app).await;
    here(async |tenant| {
        let actor = person("sub-sari").await;
        let command = EndpointCommand {
            url: ACCOUNTING.to_owned(),
            signing_secret: Some(ACCOUNTING_SECRET.to_owned()),
            active: true,
        };
        manage_endpoint::save(&ports(), &tenant, &actor, command)
            .await
            .unwrap()
            .unwrap();
    })
    .await;
    let made = one_of_each().await;
    let fake = client::fake();

    for (source, id) in made {
        assert_eq!(resend(source, id).await, Ok(()), "{source:?}");
        assert_eq!(
            resend(source, id).await,
            Err(DeadLetterRefusal::NotFailed),
            "{source:?}"
        );
    }
    for _ in 0..2 {
        here(async |tenant| {
            deliver_webhooks::deliver_due(&webhook_ports_with(false, variables()), &tenant)
                .await
                .unwrap();
            deliver_events::deliver_due(&ports(), &tenant).await.unwrap();
        })
        .await;
    }

    for (url, body) in [
        (URL_A, row(Source::Webhook, made[1].1).await.body),
        (ACCOUNTING, row(Source::Accounting, made[2].1).await.body),
    ] {
        let sent: Vec<_> = fake.sent().into_iter().filter(|request| request.url() == url).collect();
        assert_eq!(sent.len(), 1, "{url}");
        assert_eq!(sent[0].body(), body.as_bytes(), "{url}");
    }
    let webhook = fake.sent().into_iter().find(|request| request.url() == URL_A).unwrap();
    assert_eq!(
        webhook.header("idempotency-key"),
        Some(row(Source::Webhook, made[1].1).await.reference.as_str())
    );
}

#[laravel::test(app = create)]
async fn a_dead_report_is_played_again_and_processed(app: Application) {
    office(&app).await;
    let id = dead_inbox("evt-1").await;
    let process =
        async || here(async |tenant| process_inbox::process_due(&inbox_ports(), &tenant).await.unwrap()).await;
    assert_eq!(process().await, Default::default());

    resend(Source::Inbox, id).await.unwrap();
    let done = process().await;

    // The signature consumer knows no letter by that reference: it is tried again, from the first.
    assert_eq!((done.retrying, done.dead), (1, 0));
    let after = row(Source::Inbox, id).await;
    assert_eq!((after.status.as_str(), after.attempts), ("failed", 1));
    let kept = here(async |_| {
        InboxEventRow::query()
            .filter(InboxEventRow::id.eq(id))
            .first()
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    assert!(kept.dead_at.is_none());
}

#[laravel::test(app = delivering)]
async fn outbox_resend_clears_failed_at_like_outbox_retry(app: Application) {
    office(&app).await;
    let by_the_queue = failed_outbox("E-001").await;
    let by_the_command = failed_outbox("E-002").await;
    let http = client::fake();

    resend(Source::Outbox, by_the_queue).await.unwrap();
    assert_eq!(events::retry_failed().await.unwrap(), 1);

    for id in [by_the_queue, by_the_command] {
        let kept = here(async |_| {
            OutboxEvent::query()
                .filter(OutboxEvent::id.eq(id))
                .first()
                .await
                .unwrap()
                .unwrap()
        })
        .await;
        assert_eq!(
            (kept.failed_at, kept.next_attempt_at, kept.attempts, kept.published_at),
            (None, None, 0, None)
        );
    }
    events::relay().await.unwrap();

    let sent = http.sent();
    let sent: Vec<_> = sent.iter().filter(|request| request.url() == GLOBAL).collect();
    assert_eq!(sent.len(), 2);
    let first = here(async |_| {
        OutboxEvent::query()
            .filter(OutboxEvent::id.eq(by_the_queue))
            .first()
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    assert_eq!(sent[0].body(), Envelope::of(&first).to_json().to_string().as_bytes());
    assert_eq!(sent[0].header("idempotency-key"), Some(first.event_id.as_str()));
}

#[laravel::test(app = create)]
async fn a_delivery_of_a_switched_off_subscription_is_not_sent_again_but_can_be_discarded(app: Application) {
    office(&app).await;
    let id = failed_webhook("E-001").await;
    let subscription = list().await[0].target.clone().unwrap().parse().unwrap();
    switch(subscription, false).await.unwrap();

    assert_eq!(resend(Source::Webhook, id).await, Err(DeadLetterRefusal::Inactive));
    assert_eq!(row(Source::Webhook, id).await.status, "failed");

    assert_eq!(discard(Source::Webhook, id).await, Ok(()));
    assert_eq!(row(Source::Webhook, id).await.status, "discarded");
}

#[laravel::test(app = create)]
async fn discard_requires_a_reason_marks_discarded_never_deletes_and_is_audited(app: Application) {
    office(&app).await;
    let made = one_of_each().await;
    let long = "é".repeat(501);

    for (source, id) in made {
        let before = row(source, id).await;
        for (reason, refusal) in [
            ("", DeadLetterRefusal::NoReason),
            ("  \n\t ", DeadLetterRefusal::NoReason),
            (long.as_str(), DeadLetterRefusal::ReasonTooLong),
        ] {
            assert_eq!(
                discard_as("sub-sari", source, id, reason).await,
                Err(refusal),
                "{source:?}"
            );
        }
        assert_eq!(row(source, id).await, before);
        assert!(listed().await.contains(&(source, id)));
    }
    assert!(actions().await.is_empty());
    assert!(audits("integrations.dead_letter").await.is_empty());

    let reason = "é".repeat(500);
    for (source, id) in made {
        let before = row(source, id).await;

        assert_eq!(
            discard_as("sub-sari", source, id, &format!("  {reason}  ")).await,
            Ok(()),
            "{source:?}"
        );

        // Nothing is deleted and nothing of what was to be sent is touched.
        let after = row(source, id).await;
        let status = if source == Source::Outbox {
            "failed"
        } else {
            "discarded"
        };
        assert_eq!(after.status, status, "{source:?}");
        assert_eq!(after.reference, before.reference, "{source:?}");
        assert_eq!(after.body, before.body, "{source:?}");
        assert!(!listed().await.contains(&(source, id)), "{source:?}");
        assert!(list_as("sub-sari", Some(source)).await.unwrap().is_empty());
        assert_eq!(show_as("sub-sari", source, id).await, Err(DeadLetterRefusal::NotFailed));

        let written = actions().await.pop().unwrap();
        assert_eq!(
            (written.source.as_str(), written.item_id, written.reference.as_str()),
            (source.as_str(), id, before.reference.as_str())
        );
        assert_eq!(written.reason, reason);
        assert_eq!(written.actor_sub, "sub-sari");
        assert_eq!(written.tenant_id, here(async |tenant| tenant.id).await);

        let audit = audits("integrations.dead_letter").await.pop().unwrap();
        assert_eq!(audit.action, "integrations.dead_letter_discarded");
        assert_eq!(audit.subject, Some(format!("{}:{id}", source.object())));
        assert_eq!(audit.actor_sub.as_deref(), Some("sub-sari"));
        let meta = audit.meta.0.clone();
        assert_eq!(meta.as_object().unwrap().len(), 4, "{meta}");
        assert_eq!(meta["source"], source.as_str());
        assert!(!meta.to_string().contains('é'), "the reason is not in the trail");

        assert_eq!(
            discard(source, id).await,
            Err(DeadLetterRefusal::NotFailed),
            "{source:?}"
        );
        assert_eq!(
            resend(source, id).await,
            Err(DeadLetterRefusal::NotFailed),
            "{source:?}"
        );
    }
    assert_eq!(actions().await.len(), 5);
    assert_eq!(audits("integrations.dead_letter").await.len(), 5);

    for source in Source::ALL {
        let waiting = one_that_did_not_fail(source).await;
        let before = row(source, waiting).await;
        assert_eq!(
            discard(source, waiting).await,
            Err(DeadLetterRefusal::NotFailed),
            "{source:?}"
        );
        assert_eq!(row(source, waiting).await, before);
    }
    assert_eq!(actions().await.len(), 5);
}

/// Items of different sources share numbers: setting one aside says nothing of the others.
#[laravel::test(app = create)]
async fn setting_one_aside_hides_no_item_of_another_source_with_the_same_number(app: Application) {
    office(&app).await;
    let email = failed_email("satu").await;
    let outbox = failed_outbox("E-001").await;
    assert_eq!(email, outbox, "the first of each table");

    discard(Source::Notification, email).await.unwrap();

    assert_eq!(listed().await, [(Source::Outbox, outbox)]);
    assert_eq!(events::retry_failed().await.unwrap(), 1);
}

#[laravel::test(app = delivering)]
async fn what_was_discarded_is_not_brought_back(app: Application) {
    office(&app).await;
    let made = one_of_each().await;
    for (source, id) in made {
        discard(source, id).await.unwrap();
    }
    // Events made for the other sources' items are behind the discarded one in the outbox.
    here(async |_| {
        update!(OutboxEvent::query().filter(OutboxEvent::failed_at.is_null()) { published_at: Some(now()) })
            .await
            .unwrap();
    })
    .await;
    let before = [
        row(Source::Outbox, made[0].1).await,
        row(Source::Webhook, made[1].1).await,
        row(Source::Accounting, made[2].1).await,
        row(Source::Inbox, made[3].1).await,
        row(Source::Notification, made[4].1).await,
    ];
    let fake = client::fake();

    // outbox:retry, by command and by function.
    assert_eq!(events::retry_failed().await.unwrap(), 0);
    app.command("outbox:retry")
        .await
        .assert_successful()
        .assert_output_contains("0 event diantrekan lagi.");
    app.command("outbox:status")
        .await
        .assert_successful()
        .assert_output_contains("maju-jaya: 0 menunggu, 0 disisihkan");
    events::relay().await.unwrap();
    here(async |tenant| {
        // Sending all emails again, as the notifications page does.
        assert_eq!(notifications::retry(&tenant, None).await.unwrap(), 0);
        assert!(!notifications::retry_delivery(&tenant, made[4].1).await.unwrap());
        assert!(notifications::failed(&tenant).await.unwrap().is_empty());
    })
    .await;
    notifications::send_waiting().await.unwrap();
    app.travel(1.days());
    here(async |tenant| {
        deliver_webhooks::deliver_due(&webhook_ports_with(false, variables()), &tenant)
            .await
            .unwrap();
        deliver_events::deliver_due(&ports(), &tenant).await.unwrap();
        assert_eq!(
            process_inbox::process_due(&inbox_ports(), &tenant).await.unwrap(),
            Default::default()
        );
        // The same key and the same report again make nothing new.
        let scope = TenantScope::of(&tenant);
        let again = Outgoing {
            event_name: "hrms.payroll.cutoff.v4".to_owned(),
            idempotency_key: KEY.to_owned(),
            subject: "payroll:2026-12".to_owned(),
            body: "{}".to_owned(),
            correlation_id: None,
        };
        assert!(!ports().deliveries().add(scope, &again).await.unwrap());
        assert!(!deliver_events::cancel(&ports(), scope, KEY).await.unwrap());
        assert!(
            inbox_ports()
                .inbox()
                .add(scope, &report("evt-1"), now())
                .await
                .unwrap()
                .is_none()
        );
    })
    .await;

    assert_eq!(
        [
            row(Source::Outbox, made[0].1).await,
            row(Source::Webhook, made[1].1).await,
            row(Source::Accounting, made[2].1).await,
            row(Source::Inbox, made[3].1).await,
            row(Source::Notification, made[4].1).await,
        ],
        before
    );
    assert!(listed().await.is_empty());
    let webhook = row(Source::Webhook, made[1].1).await;
    for request in fake.sent() {
        assert_ne!(request.header("idempotency-key"), Some(before[0].reference.as_str()));
        assert_ne!(request.header("idempotency-key"), Some(webhook.reference.as_str()));
        assert_ne!(request.url(), ACCOUNTING);
    }
}

#[laravel::test(app = create)]
async fn a_change_and_its_audit_are_written_together(app: Application) {
    office(&app).await;
    let made = one_of_each().await;

    for (source, id) in made {
        let before = row(source, id).await;
        break_audit("maju-jaya", true);
        let resent = here(async |tenant| {
            let actor = person("sub-sari").await;
            manage_dead_letters::resend(&dead_letter_ports(), &tenant, &actor, source, id)
                .await
                .is_err()
        })
        .await;
        let discarded = here(async |tenant| {
            let actor = person("sub-sari").await;
            manage_dead_letters::discard(&dead_letter_ports(), &tenant, &actor, source, id, "Tidak perlu")
                .await
                .is_err()
        })
        .await;
        break_audit("maju-jaya", false);

        assert!(resent && discarded, "{source:?}");
        assert_eq!(row(source, id).await, before, "{source:?}");
        assert!(listed().await.contains(&(source, id)), "{source:?}");
    }
    assert!(actions().await.is_empty());
}

#[test]
fn payload_masking_follows_the_event_catalog() {
    let shown = |event: &str, payload: Value| mask(event, &payload).value().clone();

    // Nothing of a person in an operational event, so what the catalog promises is shown.
    assert_eq!(
        shown(
            "hrms.ats.requisition_opened.v1",
            json!({ "requisition_id": 3, "number": "REQ-3", "status": "open", "headcount": 2 })
        ),
        json!({ "requisition_id": 3, "number": "REQ-3", "status": "open", "headcount": 2 })
    );
    // A personal event shows what points at a record and nothing of what happened to the person.
    assert_eq!(
        shown(
            "hrms.timeoff.approved.v1",
            json!({
                "request_id": 9, "employee_id": 7, "leave_type_id": 2,
                "starts_on": "2026-12-14", "ends_on": "2026-12-15", "days": 2
            })
        ),
        json!({
            "request_id": 9, "employee_id": 7, "leave_type_id": HIDDEN,
            "starts_on": HIDDEN, "ends_on": HIDDEN, "days": HIDDEN
        })
    );
    assert_eq!(
        shown(CREATED, employee("E-001")),
        json!({ "employee_id": 7, "employee_number": HIDDEN, "fields": HIDDEN })
    );
    // Identifiers that come in a list are identifiers too.
    assert_eq!(
        shown(
            "hrms.ats.interview_scheduled.v1",
            json!({ "interview_id": 1, "application_id": 2, "interviewer_ids": [4, 5] })
        ),
        json!({ "interview_id": 1, "application_id": 2, "interviewer_ids": [4, 5] })
    );
    // Money is never shown, and neither is what a person wrote.
    assert_eq!(
        shown(
            "hrms.payroll.cutoff_reopened.v1",
            json!({
                "period": "2026-12", "from_state": "locked", "from_version": 1, "to_version": 2,
                "reason": "Gaji Sari keliru"
            })
        ),
        json!({
            "period": "2026-12", "from_state": HIDDEN, "from_version": 1, "to_version": 2,
            "reason": HIDDEN
        })
    );
    assert_eq!(
        shown(
            "hrms.reimbursement.paid.v1",
            json!({ "claim_id": 4, "employee_id": 7, "amount": 250_000, "via": "transfer" })
        ),
        json!({ "claim_id": 4, "employee_id": 7, "amount": HIDDEN, "via": HIDDEN })
    );
    // A key the catalog does not promise is not there at all, even one that looks like an identifier,
    // and anything nested under a key that may be shown is withheld.
    assert_eq!(
        shown(
            "hrms.ats.requisition_opened.v1",
            json!({ "secret_id": 1, "note": "x", "status": { "name": "Sari" } })
        ),
        json!({ "status": HIDDEN })
    );
    // An identifier that is not one plain value or a list of them is hidden.
    assert_eq!(
        shown(CREATED, json!({ "employee_id": [{ "name": "Sari" }] })),
        json!({ "employee_id": HIDDEN })
    );
    // What the catalog does not know says nothing, not even which fields it has.
    for unknown in ["hrms.payroll.cutoff.v4", "webhook masuk"] {
        assert_eq!(
            shown(
                unknown,
                json!({ "id": 1, "period": "2026-12", "lines": [{ "name": "Sari" }] })
            ),
            json!({})
        );
    }
    for plain in [json!("Sari"), json!([1, 2]), json!(3), Value::Null] {
        assert_eq!(shown(CREATED, plain), json!(HIDDEN));
    }
    assert_eq!(
        mask_notice("email", "approvals", 4).value().clone(),
        json!({ "channel": "email", "kind": "approvals", "notification_id": 4 })
    );
}

#[test]
fn no_key_the_catalog_does_not_promise_is_ever_in_what_is_shown() {
    for entry in crate::shared::events::catalog::EVENTS {
        let mut payload = serde_json::Map::new();
        for key in entry.keys {
            payload.insert((*key).to_owned(), json!(1));
        }
        for extra in ["secret", "signature", "token", "x-hrms-signature", "catatan_internal"] {
            payload.insert(extra.to_owned(), json!("RAHASIA-9"));
        }

        let shown = mask(entry.name, &Value::Object(payload)).value().clone();

        let keys: Vec<&String> = shown.as_object().expect("an object").keys().collect();
        assert!(
            keys.iter().all(|key| entry.keys.contains(&key.as_str())),
            "{} shows {keys:?}",
            entry.name
        );
        assert!(!shown.to_string().contains("RAHASIA-9"), "{}", entry.name);
    }
}

#[laravel::test(app = create)]
async fn what_is_shown_of_an_item_is_masked(app: Application) {
    office(&app).await;
    let outbox = publish(
        "hrms.payroll.cutoff_reopened.v1",
        "payroll:2026-12",
        json!({
            "period": "2026-12", "from_state": "locked", "from_version": 1, "to_version": 2,
            "reason": "Gaji Sari Wijaya keliru"
        }),
    )
    .await;
    fail_outbox_row(outbox).await;
    let webhook = failed_webhook("E-RAHASIA").await;
    let accounting = failed_accounting(KEY).await;
    let inbox = dead_inbox("evt-1").await;
    let email = failed_email("satu").await;

    let mut seen = Vec::new();
    for (source, id) in [
        (Source::Outbox, outbox),
        (Source::Webhook, webhook),
        (Source::Accounting, accounting),
        (Source::Inbox, inbox),
        (Source::Notification, email),
    ] {
        let (letter, payload) = show_as("sub-sari", source, id).await.expect("shown");
        assert_eq!((letter.source, letter.id), (source, id));
        seen.push(payload.value().clone());
        let said = format!("{letter:?} {}", payload.value());
        for secret in [
            "Sari",
            "Wijaya",
            "E-RAHASIA",
            "surat-rahasia-9",
            "16250000",
            "9000000",
            SECRET,
            ACCOUNTING_SECRET,
        ] {
            assert!(!said.contains(secret), "{source:?} says {secret}: {said}");
        }
    }

    assert_eq!(
        seen[0],
        json!({ "period": "2026-12", "from_state": HIDDEN, "from_version": 1, "to_version": 2, "reason": HIDDEN })
    );
    assert_eq!(
        seen[1],
        json!({ "employee_id": 7, "employee_number": HIDDEN, "fields": HIDDEN })
    );
    assert_eq!(seen[2], json!({}));
    assert_eq!(seen[3], json!({}));
    assert_eq!(seen[4]["kind"], "approvals");
    assert_eq!(seen[4].as_object().unwrap().len(), 3);
}

#[laravel::test(app = create)]
async fn needs_integrations_manage_else_403(app: Application) {
    office(&app).await;
    let made = one_of_each().await;
    let audited = audits("integrations.").await.len();
    let refused = DeadLetterRefusal::NotAllowed;

    assert_eq!(list_as("sub-budi", None).await, Err(refused));
    for (source, id) in made {
        let before = row(source, id).await;
        assert_eq!(list_as("sub-budi", Some(source)).await, Err(refused));
        assert_eq!(show_as("sub-budi", source, id).await, Err(refused));
        assert_eq!(resend_as("sub-budi", source, id).await, Err(refused));
        assert_eq!(discard_as("sub-budi", source, id, "Tidak perlu").await, Err(refused));
        // The reason is not looked at before the person is.
        assert_eq!(discard_as("sub-budi", source, id, "").await, Err(refused));
        assert_eq!(resend_many_as("sub-budi", source, &[id]).await, Err(refused));
        assert_eq!(row(source, id).await, before, "{source:?}");
    }
    assert!(actions().await.is_empty());
    assert_eq!(audits("integrations.").await.len(), audited);
}

#[laravel::test(app = create)]
async fn bulk_resend_is_limited_to_100_one_source_at_a_time(app: Application) {
    office(&app).await;
    let first = failed_outbox("E-001").await;
    let second = failed_outbox("E-002").await;
    let email = failed_email("satu").await;
    let mut ids = vec![first, second];
    ids.extend(1000..1099);
    assert_eq!(ids.len(), 101);

    assert_eq!(
        resend_many_as("sub-sari", Source::Outbox, &ids).await,
        Err(DeadLetterRefusal::TooMany)
    );
    assert_eq!(
        resend_many_as("sub-sari", Source::Outbox, &[first; 101]).await,
        Err(DeadLetterRefusal::TooMany)
    );
    assert_eq!(row(Source::Outbox, first).await.status, "failed");

    ids.pop();
    let done = resend_many_as("sub-sari", Source::Outbox, &ids).await.unwrap();

    assert_eq!(done.resent, [first, second]);
    assert_eq!(done.refused.len(), 98);
    assert!(
        done.refused
            .iter()
            .all(|(id, why)| *id >= 1000 && *why == DeadLetterRefusal::NotFailed)
    );
    // Only the source that was asked for, though another has an item with the same number.
    assert_eq!(email, first);
    assert_eq!(row(Source::Notification, email).await.status, "failed");
    assert_eq!(audits("integrations.dead_letter_resent").await.len(), 2);

    // The same number twice is one item.
    let twice = resend_many_as("sub-sari", Source::Notification, &[email, email])
        .await
        .unwrap();
    assert_eq!(
        twice,
        Bulk {
            resent: vec![email],
            refused: vec![]
        }
    );
    assert_eq!(
        resend_many_as("sub-sari", Source::Outbox, &[]).await,
        Ok(Bulk::default())
    );
}

/// Rows of another organisation in this database, and what another organisation recorded here, are
/// nobody's business.
#[laravel::test(app = create)]
async fn isolation(app: Application) {
    office(&app).await;
    let made = one_of_each().await;

    // What another organisation set aside does not hide ours.
    here(async |tenant| {
        insert!(DeadLetterAction {
            tenant_id: tenant.id + 1000,
            source: "outbox".to_owned(),
            item_id: made[0].1,
            reference: "x".to_owned(),
            reason: "x".to_owned(),
            actor_sub: "x".to_owned(),
        })
        .await
        .unwrap();
    })
    .await;
    assert_eq!(listed().await.len(), 5);

    // Nothing of this organisation shows in another's database.
    let elsewhere = in_tenant("sentosa", async || {
        let tenant = Tenant::first_or_create(
            Tenant::sso_tenant_id.eq(tenant_id("sentosa")),
            insert!(Tenant {
                name: "sentosa".to_owned(),
                ..
            }),
        )
        .await
        .unwrap();
        let mut found = Vec::new();
        for source in Source::ALL {
            found.extend(
                dead_letter_ports()
                    .dead_letters(source)
                    .failed(&tenant, 10)
                    .await
                    .unwrap(),
            );
        }
        found
    })
    .await;
    assert!(elsewhere.is_empty());

    here(async |tenant| {
        let theirs = tenant.id + 1000;
        update!(OutboxEvent::query() { tenant_id: theirs }).await.unwrap();
        update!(WebhookDeliveryRow::query() { tenant_id: theirs })
            .await
            .unwrap();
        update!(AccountingDelivery::query() { tenant_id: theirs })
            .await
            .unwrap();
        update!(InboxEventRow::query() { tenant_id: theirs }).await.unwrap();
        update!(EmailDelivery::query() { tenant_id: theirs }).await.unwrap();
    })
    .await;

    assert!(listed().await.is_empty());
    for (source, id) in made {
        let before = row(source, id).await;
        let not = Err(DeadLetterRefusal::NotFailed);
        assert_eq!(show_as("sub-sari", source, id).await.map(|_| ()), not, "{source:?}");
        assert_eq!(resend(source, id).await, not, "{source:?}");
        assert_eq!(discard(source, id).await, not, "{source:?}");
        assert_eq!(row(source, id).await, before, "{source:?}");
    }
    assert_eq!(events::retry_failed().await.unwrap(), 0);
    assert_eq!(actions().await.len(), 1);
}
