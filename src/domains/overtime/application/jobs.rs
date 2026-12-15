//! Overtime's unattended work, one tenant after another. One that can't be reached doesn't stop the
//! others.

use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::domains::approvals::{Bell as _, Ports as _};
use crate::domains::overtime::application::ports::Ports as _;
use crate::domains::overtime::application::services::request_overtime;
use crate::domains::overtime::ports;
use crate::shared::tenancy;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("overtime:lapse-approvals").hourly();
    schedule.command("overtime:close-departed").hourly();
}

/// Approves what HR chose to let pass when nobody answers in time.
#[command("overtime:lapse-approvals")]
async fn lapse(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut answered, mut failed) = (0, false);
    for tenant in ports.approvals().bell().tenants().await? {
        match tenancy::run(&tenant, async || request_overtime::lapse(&ports, &tenant).await).await {
            Ok(count) => answered += count,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "lapsed overtime not approved: {error}");
            }
        }
    }
    console.line(format!("{answered} giliran lembur disetujui karena lewat batas."));

    Ok(u8::from(failed))
}

/// Closes what waits of those who left, or whose account may not sign in.
#[command("overtime:close-departed")]
async fn close_departed(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut closed, mut failed) = (0, false);
    for tenant in ports.approvals().bell().tenants().await? {
        match tenancy::run(&tenant, async || {
            request_overtime::close_departed(&ports, &tenant).await
        })
        .await
        {
            Ok(count) => closed += count,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "departed overtime not closed: {error}");
            }
        }
    }
    console.line(format!("{closed} pengajuan lembur ditutup."));

    Ok(u8::from(failed))
}
