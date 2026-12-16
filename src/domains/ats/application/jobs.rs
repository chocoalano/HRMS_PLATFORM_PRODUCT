//! Recruitment's unattended work, one tenant after another. One that can't be reached doesn't stop
//! the others.

use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::domains::ats::application::ports::Ports;
use crate::domains::ats::application::services::manage_offers;
use crate::domains::ats::ports;
use crate::domains::organization::{Directory as _, Ports as _};
use crate::shared::tenancy;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    // 00:30 in Jakarta: an offer's last day is over there, and in the rest of the country too.
    schedule.command("ats:offers-due").daily_at("17:30");
}

/// Ends the offers whose last day has passed and reminds of those about to.
#[command("ats:offers-due")]
async fn offers_due(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut expired, mut reminded, mut failed) = (0, 0, false);
    for tenant in ports.organization().directory().tenants().await? {
        let done = tenancy::run(&tenant, async || {
            let expired = manage_offers::expire_due(&ports, &tenant).await?;
            let reminded = manage_offers::remind_due(&ports, &tenant).await?;
            Ok::<_, laravel::Error>((expired, reminded))
        })
        .await;
        match done {
            Ok((ended, told)) => {
                expired += ended;
                reminded += told;
            }
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "offers not looked at: {error}");
            }
        }
    }
    console.line(format!("{expired} offer kedaluwarsa, {reminded} pengingat dikirim."));

    Ok(u8::from(failed))
}
