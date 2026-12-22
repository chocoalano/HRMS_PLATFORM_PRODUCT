//! Cash advances' unattended work, one tenant after another. One that can't be reached doesn't stop
//! the others.

use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::domains::approvals::{Bell as _, Ports as _};
use crate::domains::cash_advance::application::ports::Ports as _;
use crate::domains::cash_advance::application::services::request_cash_advance;
use crate::domains::cash_advance::ports;
use crate::shared::tenancy;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("cash-advances:close-departed").hourly();
}

/// Closes what was asked or agreed for those who left, before anything is paid out.
#[command("cash-advances:close-departed")]
async fn close_departed(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut closed, mut failed) = (0, false);
    for tenant in ports.approvals().bell().tenants().await? {
        match tenancy::run(&tenant, async || {
            request_cash_advance::close_departed(&ports, &tenant).await
        })
        .await
        {
            Ok(count) => closed += count,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "departed cash advances not closed: {error}");
            }
        }
    }
    console.line(format!("{closed} pengajuan kasbon ditutup."));

    Ok(u8::from(failed))
}
