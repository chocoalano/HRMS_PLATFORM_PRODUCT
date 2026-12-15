//! Leave's unattended work, one tenant after another. One that can't be reached doesn't stop the
//! others.

use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::domains::leave::application::ports::{Directory, Ports};
use crate::domains::leave::application::services::{accrue_leave, request_leave};
use crate::domains::leave::ports;
use crate::shared::tenancy;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    // 00:30 in Jakarta.
    schedule.command("leave:accrue").daily_at("17:30");
    schedule.command("leave:lapse-approvals").hourly();
    schedule.command("leave:close-departed").hourly();
}

/// Gives automatic quotas and takes away days whose time has passed.
#[command("leave:accrue")]
async fn accrue(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut written, mut failed) = (0, false);
    for tenant in ports.directory().tenants().await? {
        match tenancy::run(&tenant, async || accrue_leave::run(&ports, &tenant, None).await).await {
            Ok(count) => written += count,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "leave quotas not moved: {error}");
            }
        }
    }
    console.line(format!("{written} pergerakan saldo cuti dicatat."));

    Ok(u8::from(failed))
}

/// Approves what HR chose to let pass when nobody answers in time.
#[command("leave:lapse-approvals")]
async fn lapse(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut answered, mut failed) = (0, false);
    for tenant in ports.directory().tenants().await? {
        match tenancy::run(&tenant, async || request_leave::lapse(&ports, &tenant).await).await {
            Ok(count) => answered += count,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "lapsed leave not approved: {error}");
            }
        }
    }
    console.line(format!("{answered} giliran cuti disetujui karena lewat batas."));

    Ok(u8::from(failed))
}

/// Closes what waits of those who left, or whose account may not sign in.
#[command("leave:close-departed")]
async fn close_departed(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut closed, mut failed) = (0, false);
    for tenant in ports.directory().tenants().await? {
        match tenancy::run(&tenant, async || request_leave::close_departed(&ports, &tenant).await).await {
            Ok(count) => closed += count,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "departed leave not closed: {error}");
            }
        }
    }
    console.line(format!("{closed} pengajuan cuti ditutup."));

    Ok(u8::from(failed))
}
