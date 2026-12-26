//! Integrations' unattended work, one tenant after another. One that can't be reached doesn't stop
//! the others.

use laravel::console::{Console, command};
use laravel::queue::{Queueable, job};
use laravel::schedule::{self, Schedule};
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};

use crate::domains::integrations::application::ports::{Directory, InboxPorts, Ports};
use crate::domains::integrations::application::services::deliver_events::{self, Delivered};
use crate::domains::integrations::application::services::deliver_webhooks;
use crate::domains::integrations::application::services::manage_incidents;
use crate::domains::integrations::application::services::process_inbox::{self, Processed};
use crate::domains::integrations::application::services::purge_old;
use crate::domains::integrations::domain::retention::Purged;
use crate::domains::integrations::{inbox_ports, incident_ports, ports, retention_ports, webhook_ports};
use crate::shared::events::resume_correlation;
use crate::shared::tenancy::{self, Tenant};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    // A run waiting on slow receivers is not joined by the next one. One that died lets go soon.
    schedule
        .command("integrations:deliver")
        .every_minute()
        .without_overlapping_for(10.minutes());
    schedule
        .command("integrations:deliver-webhooks")
        .every_minute()
        .without_overlapping_for(10.minutes());
    schedule
        .command("integrations:process-inbox")
        .every_minute()
        .without_overlapping_for(10.minutes());
    schedule
        .command("integrations:watch-incidents")
        .every_five_minutes()
        .without_overlapping_for(10.minutes());
    // In the small hours in Indonesia, after the analytics outputs were let go of.
    schedule
        .command("integrations:purge-old")
        .daily_at("20:00")
        .without_overlapping_for(60.minutes());
}

/// Sends every delivery to the accounting systems that is due: the first try, a try again after a
/// failure, or one a person asked for.
#[command("integrations:deliver")]
async fn deliver(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut total, mut failed) = (Delivered::default(), false);
    for tenant in ports.directory().tenants().await? {
        match tenancy::run(&tenant, async || deliver_events::deliver_due(&ports, &tenant).await).await {
            Ok(done) => {
                total.accepted += done.accepted;
                total.retrying += done.retrying;
                total.failed += done.failed;
            }
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "accounting deliveries not sent: {error}");
            }
        }
    }
    console.line(format!(
        "{} diterima, {} dicoba lagi nanti, {} masuk antrean gagal.",
        total.accepted, total.retrying, total.failed
    ));

    Ok(u8::from(failed))
}

/// Sends every webhook delivery that is due, tenant by tenant.
#[command("integrations:deliver-webhooks")]
async fn deliver_webhook_queue(console: &mut Console) -> laravel::Result<u8> {
    let (directory, ports) = (ports(), webhook_ports());
    let (mut total, mut failed) = (Delivered::default(), false);
    for tenant in directory.directory().tenants().await? {
        match tenancy::run(&tenant, async || deliver_webhooks::deliver_due(&ports, &tenant).await).await {
            Ok(done) => {
                total.accepted += done.accepted;
                total.retrying += done.retrying;
                total.failed += done.failed;
            }
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "webhooks not sent: {error}");
            }
        }
    }
    console.line(format!(
        "{} webhook diterima, {} dicoba lagi nanti, {} gagal.",
        total.accepted, total.retrying, total.failed
    ));

    Ok(u8::from(failed))
}

/// Processes one event of one tenant's inbox. Nobody asked for it: the system acts.
#[derive(Clone, Queueable, Serialize, Deserialize)]
pub struct ProcessInboxJob {
    /// The platform's id of the tenant, whatever the local rows number it.
    pub tenant_public_id: String,
    /// The request the report came in by.
    pub correlation_id: String,
    pub event: u64,
    /// The same however often the job is queued: an event is claimed by one run at a time.
    pub idempotency_key: String,
}

#[job(name = "integrations:process-inbox-event", tries = 1, timeout = 120.seconds())]
impl ProcessInboxJob {
    pub async fn handle(self) -> laravel::Result<()> {
        resume_correlation(&self.correlation_id);
        let ports = inbox_ports();
        let Some(tenant) = ports.directory().tenant(&self.tenant_public_id).await? else {
            return Ok(());
        };

        tenancy::run(&tenant, async || {
            process_inbox::process(&ports, &tenant, self.event).await.map(|_| ())
        })
        .await
    }
}

impl ProcessInboxJob {
    pub fn new(tenant: &Tenant, event: u64, correlation_id: &str) -> Self {
        Self {
            tenant_public_id: tenant.sso_tenant_id.clone(),
            correlation_id: correlation_id.to_owned(),
            event,
            idempotency_key: format!("inbox:{}:{event}", tenant.sso_tenant_id),
        }
    }
}

/// Processes every inbox event that is due, tenant by tenant.
#[command("integrations:process-inbox")]
async fn process_inbox_queue(console: &mut Console) -> laravel::Result<u8> {
    let ports = inbox_ports();
    let (mut total, mut failed) = (Processed::default(), false);
    for tenant in ports.directory().tenants().await? {
        match tenancy::run(&tenant, async || process_inbox::process_due(&ports, &tenant).await).await {
            Ok(done) => {
                total.processed += done.processed;
                total.retrying += done.retrying;
                total.dead += done.dead;
            }
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "inbox not processed: {error}");
            }
        }
    }
    console.line(format!(
        "{} diproses, {} dicoba lagi nanti, {} mati.",
        total.processed, total.retrying, total.dead
    ));

    Ok(u8::from(failed))
}

/// Opens the incident that the queue of failed items calls for and tells the managers of every
/// clock of the service level that has run out, tenant by tenant.
#[command("integrations:watch-incidents")]
async fn watch_incidents(console: &mut Console) -> laravel::Result<u8> {
    let (directory, ports) = (ports(), incident_ports());
    let (mut opened, mut overrun, mut failed) = (0_u32, 0_u32, false);
    for tenant in directory.directory().tenants().await? {
        match tenancy::run(&tenant, async || manage_incidents::watch(&ports, &tenant).await).await {
            Ok(done) => {
                opened += u32::from(done.opened.is_some());
                overrun += done.overrun;
            }
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "incidents not watched: {error}");
            }
        }
    }
    console.line(format!("{opened} insiden dibuka, {overrun} target terlewati."));

    Ok(u8::from(failed))
}

/// Lets go of what the integrations keep once it is over and old, tenant by tenant. One that can't be
/// reached doesn't stop the others.
#[command("integrations:purge-old")]
async fn purge_old_records(console: &mut Console) -> laravel::Result<u8> {
    let (directory, ports) = (ports(), retention_ports());
    let (mut total, mut failed) = (Purged::default(), false);
    for tenant in directory.directory().tenants().await? {
        let now = laravel::now().timestamp();
        match tenancy::run(&tenant, async || purge_old::purge(&ports, &tenant, now).await).await {
            Ok(done) => total.add(done),
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "integration records not purged: {error}");
            }
        }
    }
    console.line(format!(
        "{} pengiriman webhook, {} webhook masuk, {} catatan antrean gagal, {} rekonsiliasi, {} insiden dibuang.",
        total.webhook_deliveries,
        total.inbox_events,
        total.dead_letter_actions,
        total.reconciliation_runs,
        total.resolved_incidents
    ));

    Ok(u8::from(failed))
}
