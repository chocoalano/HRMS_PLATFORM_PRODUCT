//! Organization's unattended work, one tenant after another. One that can't be reached doesn't
//! stop the others.

use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::domains::organization::application::ports::{Directory, Ports};
use crate::domains::organization::application::services::{manage_announcements, manage_reporting};
use crate::domains::organization::ports;
use crate::shared::tenancy;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("announcements:publish-due").every_minute();
    schedule.command("organization:chase").hourly();
}

/// Publishes the announcements whose time has come.
#[command("announcements:publish-due")]
async fn publish_due(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut published, mut failed) = (0, false);
    for tenant in ports.directory().tenants().await? {
        match tenancy::run(&tenant, async || {
            manage_announcements::publish_due(&ports, &tenant).await
        })
        .await
        {
            Ok(count) => published += count,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "scheduled announcements not published: {error}");
            }
        }
    }
    console.line(format!("{published} pengumuman terjadwal diterbitkan."));

    Ok(u8::from(failed))
}

/// Brings up again reporting line changes that have waited past their limit.
#[command("organization:chase")]
async fn chase(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let mut failed = false;
    for tenant in ports.directory().tenants().await? {
        let chased = tenancy::run(&tenant, async || manage_reporting::chase(&ports, &tenant).await).await;
        if let Err(error) = chased {
            failed = true;
            tracing::warn!(tenant_id = %tenant.sso_tenant_id, "waiting reporting lines not chased: {error}");
        }
    }
    console.line("Batas waktu garis pelaporan diperiksa.");

    Ok(u8::from(failed))
}
