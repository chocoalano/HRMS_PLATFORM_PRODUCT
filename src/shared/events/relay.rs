//! Delivers each tenant's outbox to the webhook. Delivery is at least once: a consumer tells the
//! repeats of an event apart by its id. In the same turn each event is passed on to the tenant's
//! subscriptions, with a mark of its own.

use laravel::cache;
use laravel::config::Section;
use laravel::config::app::Environment;
use laravel::console::{Console, command};
use laravel::http::client::{self, reqwest};
use laravel::model::update;
use laravel::schedule::{self, Schedule};
use laravel::time::ToSpan;

use super::fanout::spread;
use super::{CORRELATION_HEADER, Envelope, OUTBOX, OutboxEvent, discarded_ids, hmac_hex, retry_event};
use crate::shared::tenancy::{self, Tenant, TenantScope};

/// Events sent for one tenant in one run.
const BATCH: u64 = 100;
/// Failures after which an event is set aside.
const MAX_ATTEMPTS: i32 = 10;

/// Where events go.
#[derive(Clone, Section)]
pub struct Webhook {
    /// Empty: events wait in the outbox for it. Subscriptions are served all the same.
    #[env("HRMS_WEBHOOK_URL", default = "")]
    pub url: String,
    /// Signs each delivery, so the receiver knows it is ours.
    #[env("HRMS_WEBHOOK_SECRET", default = "")]
    pub secret: String,
}

#[derive(Debug, thiserror::Error)]
pub enum WebhookError {
    #[error("`HRMS_WEBHOOK_SECRET` needs 24 characters or more")]
    WeakSecret,
    #[error("in production `HRMS_WEBHOOK_URL` has to be an https address")]
    WeakTransport,
}

impl Webhook {
    pub fn check_for(&self, environment: &Environment) -> Result<(), WebhookError> {
        if self.url.is_empty() {
            return Ok(());
        }
        if self.secret.len() < 24 {
            return Err(WebhookError::WeakSecret);
        }
        if environment.is_production() && !self.url.starts_with("https://") {
            return Err(WebhookError::WeakTransport);
        }

        Ok(())
    }
}

#[derive(Debug, Default)]
pub struct Delivered {
    pub sent: u64,
    pub failed: u64,
}

/// Sends what is waiting in every tenant. One tenant that can't be reached doesn't stop the others.
pub async fn relay() -> laravel::Result<Delivered> {
    let webhook = laravel::config().section::<Webhook>().clone();
    let mut total = Delivered::default();

    for tenant in Tenant::query().order_by(Tenant::id.asc()).get().await? {
        // One relay at a time for a tenant, or two would send the same events.
        let turn = cache::lock(&format!("outbox:{}", tenant.sso_tenant_id), 5.minutes())?
            .get(async || tenancy::run(&tenant, async || turn_of(&tenant, &webhook).await).await)
            .await;
        match turn {
            Ok(Some(delivered)) => {
                total.sent += delivered.sent;
                total.failed += delivered.failed;
            }
            Ok(None) => {}
            Err(error) => tracing::warn!(tenant_id = %tenant.sso_tenant_id, "outbox not relayed: {error}"),
        }
    }

    Ok(total)
}

/// The webhook first, when there is one, and then whoever the tenant subscribed. Neither waits for
/// the other to succeed.
async fn turn_of(tenant: &Tenant, webhook: &Webhook) -> laravel::Result<Delivered> {
    let delivered = if webhook.url.is_empty() {
        Ok(Delivered::default())
    } else {
        deliver(webhook).await
    };
    if let Err(error) = spread(tenant).await {
        tracing::warn!(tenant_id = %tenant.sso_tenant_id, "events not passed to subscriptions: {error}");
    }

    delivered
}

/// Puts every event the relay gave up on back in line, and says how many there were.
pub async fn retry_failed() -> laravel::Result<u64> {
    let mut retried = 0;
    for tenant in Tenant::query().order_by(Tenant::id.asc()).get().await? {
        let turn = tenancy::run(&tenant, async || {
            let scope = TenantScope::of(&tenant);
            let failed = OutboxEvent::query()
                .filter(OutboxEvent::failed_at.is_not_null())
                .get()
                .await?;
            let mut count = 0;
            // One that a person set aside stays set aside.
            for event in failed {
                count += u64::from(retry_event(scope, event.id).await?);
            }

            Ok(count)
        })
        .await;
        match turn {
            Ok(count) => retried += count,
            Err(error) => tracing::warn!(tenant_id = %tenant.sso_tenant_id, "outbox not retried: {error}"),
        }
    }

    Ok(retried)
}

/// Events leave in the order they were written: one that can't go holds back those after it, until
/// it goes or is set aside.
async fn deliver(webhook: &Webhook) -> laravel::Result<Delivered> {
    let mut delivered = Delivered::default();
    let waiting = OutboxEvent::query()
        .filter(OutboxEvent::published_at.is_null() & OutboxEvent::failed_at.is_null())
        .order_by(OutboxEvent::id.asc())
        .limit(BATCH)
        .get()
        .await?;

    for event in waiting {
        let now = laravel::now().timestamp();
        if event.next_attempt_at.is_some_and(|due| due > now) {
            break;
        }
        let row = OutboxEvent::query().filter(OutboxEvent::id.eq(event.id));
        match send(webhook, &event).await {
            Ok(()) => {
                update!(row {
                    published_at: Some(now),
                    last_error: None
                })
                .await?;
                delivered.sent += 1;
            }
            Err(reason) => {
                let attempts = event.attempts + 1;
                let given_up = attempts >= MAX_ATTEMPTS;
                // One minute, then twice as long each time, up to an hour.
                let wait = (1_i64 << (attempts - 1).clamp(0, 6)).min(60);
                update!(row {
                    attempts: attempts,
                    last_error: Some(reason),
                    next_attempt_at: Some(now + wait.minutes()),
                    failed_at: given_up.then_some(now),
                })
                .await?;
                delivered.failed += 1;
                if !given_up {
                    break;
                }
            }
        }
    }

    Ok(delivered)
}

/// The signature covers the time and the body exactly as sent. What goes wrong is told without the
/// address, which may hold a token.
async fn send(webhook: &Webhook, event: &OutboxEvent) -> Result<(), String> {
    let body = Envelope::of(event).to_json().to_string();
    let timestamp = laravel::now().timestamp().as_second().to_string();
    let signature = hmac_hex(&webhook.secret, format!("{timestamp}.{body}").as_bytes());

    let mut request = client::post(&webhook.url)
        // A redirect would send the event somewhere nobody configured.
        .configure_transport(|transport| transport.redirect(reqwest::redirect::Policy::none()))
        .header("x-hrms-event", &event.name)
        .header("x-hrms-timestamp", &timestamp)
        .header("x-hrms-signature", format!("sha256={signature}"))
        .header("idempotency-key", &event.event_id)
        .timeout(10.seconds());
    if let Some(id) = &event.correlation_id {
        request = request.header(CORRELATION_HEADER, id);
    }

    match request.body(body, "application/json").await {
        Ok(response) if response.successful() => Ok(()),
        Ok(response) => Err(format!("the receiver answered HTTP {}", response.status().as_u16())),
        Err(_) => Err("the receiver could not be reached".to_owned()),
    }
}

#[command("outbox:relay")]
async fn relay_now(console: &mut Console) -> laravel::Result<()> {
    let delivered = relay().await?;
    console.line(format!("{} terkirim, {} gagal.", delivered.sent, delivered.failed));

    Ok(())
}

/// What waits, what holds a tenant's outbox back and why, and what was set aside. Fails when
/// something was set aside or a tenant can't be read, so that a monitor notices.
#[command("outbox:status")]
async fn status(console: &mut Console) -> laravel::Result<u8> {
    let mut trouble = false;
    for tenant in Tenant::query().order_by(Tenant::id.asc()).get().await? {
        let label = tenant.slug.clone().unwrap_or_else(|| tenant.name.clone());
        match tenancy::run(&tenant, async || backlog(TenantScope::of(&tenant)).await).await {
            Ok(backlog) => {
                trouble |= !backlog.set_aside.is_empty();
                console.line(format!(
                    "{label}: {} menunggu, {} disisihkan",
                    backlog.waiting,
                    backlog.set_aside.len()
                ));
                let lines = [
                    ("tertahan", backlog.held.as_slice()),
                    ("disisihkan", &backlog.set_aside),
                ];
                for (state, events) in lines {
                    for event in events {
                        console.line(format!(
                            "  {state} {} {}: {} percobaan, {}",
                            event.event_id,
                            event.name,
                            event.attempts,
                            event.last_error.as_deref().unwrap_or("tanpa keterangan")
                        ));
                    }
                }
            }
            Err(error) => {
                trouble = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "outbox not read: {error}");
                console.line(format!("{label}: tidak terbaca, rinciannya ada di log"));
            }
        }
    }

    Ok(u8::from(trouble))
}

struct Backlog {
    waiting: u64,
    /// The event that has failed and holds back those after it.
    held: Option<OutboxEvent>,
    set_aside: Vec<OutboxEvent>,
}

async fn backlog(scope: TenantScope) -> laravel::Result<Backlog> {
    let pending = OutboxEvent::published_at.is_null() & OutboxEvent::failed_at.is_null();
    let waiting = OutboxEvent::query().filter(pending.clone()).count().await?;
    let held = OutboxEvent::query()
        .filter(pending & OutboxEvent::attempts.gt(0))
        .order_by(OutboxEvent::id.asc())
        .first()
        .await?;
    // What a person discarded no longer waits for anyone.
    let discarded = discarded_ids(scope, OUTBOX).await?;
    let set_aside = OutboxEvent::query()
        .filter(OutboxEvent::failed_at.is_not_null() & OutboxEvent::id.is_not_in(discarded))
        .order_by(OutboxEvent::id.asc())
        .get()
        .await?;

    Ok(Backlog {
        waiting,
        held,
        set_aside,
    })
}

#[command("outbox:retry")]
async fn retry_now(console: &mut Console) -> laravel::Result<()> {
    let retried = retry_failed().await?;
    console.line(format!("{retried} event diantrekan lagi."));

    Ok(())
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("outbox:relay").every_minute();
}
