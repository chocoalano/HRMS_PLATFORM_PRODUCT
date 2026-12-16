//! Integrations' unattended work, one tenant after another. One that can't be reached doesn't stop
//! the others.

use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::domains::integrations::application::ports::{Directory, Ports};
use crate::domains::integrations::application::services::deliver_events::{self, Delivered};
use crate::domains::integrations::ports;
use crate::shared::tenancy;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("integrations:deliver").every_minute();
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
