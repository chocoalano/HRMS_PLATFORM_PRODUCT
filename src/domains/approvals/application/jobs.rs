//! The daily reminder and the hourly deadlines, one tenant after another. One that can't be reached
//! doesn't stop the others.

use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::domains::approvals::application::ports::{Bell, Ports};
use crate::domains::approvals::application::services::run_approvals;
use crate::domains::approvals::ports;
use crate::shared::tenancy;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    // 07:00 in Jakarta.
    schedule.command("approvals:remind").daily_at("00:00");
    schedule.command("approvals:deadlines").hourly();
}

/// Tells whoever can answer a waiting request, when that has changed since it was asked.
#[command("approvals:remind")]
async fn remind(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let mut failed = false;
    for tenant in ports.bell().tenants().await? {
        if let Err(error) = tenancy::run(&tenant, async || run_approvals::remind(&ports, &tenant).await).await {
            failed = true;
            tracing::warn!(tenant_id = %tenant.sso_tenant_id, "approval reminders not sent: {error}");
        }
    }
    console.line("Pengingat persetujuan selesai.");

    Ok(u8::from(failed))
}

/// Reminds at half the time and tells HR of what is late.
#[command("approvals:deadlines")]
async fn deadlines(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let mut failed = false;
    for tenant in ports.bell().tenants().await? {
        if let Err(error) = tenancy::run(&tenant, async || run_approvals::chase(&ports, &tenant).await).await {
            failed = true;
            tracing::warn!(tenant_id = %tenant.sso_tenant_id, "approval deadlines not chased: {error}");
        }
    }
    console.line("Batas waktu persetujuan diperiksa.");

    Ok(u8::from(failed))
}
