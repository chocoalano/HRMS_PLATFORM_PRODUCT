//! Performance's unattended work, one tenant after another. One that can't be reached doesn't stop
//! the others.

use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::domains::organization::{Directory as _, Ports as _};
use crate::domains::performance::application::ports::Ports;
use crate::domains::performance::application::services::send_reminders;
use crate::domains::performance::ports;
use crate::shared::tenancy;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    // 07:30 in Jakarta, at the start of the day.
    schedule.command("performance:reminders").daily_at("00:30");
}

/// Reminds what the running performance cycles are waiting for.
#[command("performance:reminders")]
async fn reminders(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut said, mut failed) = (0, false);
    for tenant in ports.organization().directory().tenants().await? {
        match tenancy::run(&tenant, async || send_reminders::remind(&ports, &tenant).await).await {
            Ok(told) => said += told,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "performance reminders not sent: {error}");
            }
        }
    }
    console.line(format!("{said} pengingat kinerja."));

    Ok(u8::from(failed))
}
