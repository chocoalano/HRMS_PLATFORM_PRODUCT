//! Attendance's unattended work, one tenant after another. One that can't be reached doesn't stop
//! the others.

use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::domains::attendance::application::ports::{Outreach, Ports};
use crate::domains::attendance::application::services::{
    purge_old, purge_selfies, review_requests, send_alerts, swap_shifts,
};
use crate::domains::attendance::ports;
use crate::shared::tenancy;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("attendance:alert").every_fifteen_minutes();
    schedule.command("attendance:close-departed").hourly();
    schedule.command("attendance:chase").hourly();
    schedule.command("attendance:purge-selfies").daily_at("01:00");
    // In the small hours in Indonesia, after the files were backed up.
    schedule.command("attendance:retention").daily_at("19:00");
}

/// Tells who has not clocked in, and their manager.
#[command("attendance:alert")]
async fn alert(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut told, mut failed) = (0, false);
    for tenant in ports.outreach().tenants().await? {
        match tenancy::run(&tenant, async || send_alerts::run(&ports, &tenant).await).await {
            Ok(count) => told += count,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "attendance alerts not sent: {error}");
            }
        }
    }
    console.line(format!("{told} pengingat absen dikirim."));

    Ok(u8::from(failed))
}

/// Removes selfies past their keeping.
#[command("attendance:purge-selfies")]
async fn purge(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut removed, mut failed) = (0, false);
    for tenant in ports.outreach().tenants().await? {
        match tenancy::run(&tenant, async || purge_selfies::run(&ports, &tenant).await).await {
            Ok(count) => removed += count,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "selfies not purged: {error}");
            }
        }
    }
    console.line(format!("{removed} selfie dihapus."));

    Ok(u8::from(failed))
}

/// Removes old evidence, and punches past what was chosen to be kept.
#[command("attendance:retention")]
async fn retention(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut evidence, mut punches, mut failed) = (0, 0, false);
    for tenant in ports.outreach().tenants().await? {
        match tenancy::run(&tenant, async || purge_old::run(&ports, &tenant).await).await {
            Ok((files, rows)) => {
                evidence += files;
                punches += rows;
            }
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "attendance retention not applied: {error}");
            }
        }
    }
    console.line(format!("{evidence} bukti koreksi dan {punches} absen lama dihapus."));

    Ok(u8::from(failed))
}

/// Closes what waits of those who left, or whose account may not sign in.
#[command("attendance:close-departed")]
async fn close_departed(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut closed, mut failed) = (0, false);
    for tenant in ports.outreach().tenants().await? {
        match tenancy::run(&tenant, async || swap_shifts::close_departed(&ports, &tenant).await).await {
            Ok(count) => closed += count,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "departed swaps not closed: {error}");
            }
        }
    }
    console.line(format!("{closed} tukar shift ditutup."));

    Ok(u8::from(failed))
}

/// Brings up again corrections and swaps that have waited past their limit.
#[command("attendance:chase")]
async fn chase(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let mut failed = false;
    for tenant in ports.outreach().tenants().await? {
        let chased = tenancy::run(&tenant, async || {
            review_requests::chase(&ports, &tenant).await?;
            swap_shifts::chase(&ports, &tenant).await
        })
        .await;
        if let Err(error) = chased {
            failed = true;
            tracing::warn!(tenant_id = %tenant.sso_tenant_id, "attendance requests not chased: {error}");
        }
    }
    console.line("Batas waktu absensi diperiksa.");

    Ok(u8::from(failed))
}
