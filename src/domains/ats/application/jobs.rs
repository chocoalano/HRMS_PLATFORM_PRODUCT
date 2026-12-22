//! Recruitment's unattended work, one tenant after another. One that can't be reached doesn't stop
//! the others.

use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::domains::ats::application::ports::Ports;
use crate::domains::ats::application::services::{
    manage_interviews, manage_offers, manage_onboarding, manage_retention,
};
use crate::domains::ats::ports;
use crate::domains::organization::{Directory as _, Ports as _};
use crate::shared::tenancy;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    // 00:30 in Jakarta: an offer's last day is over there, and in the rest of the country too.
    schedule.command("ats:offers-due").daily_at("17:30");
    // 07:15 in Jakarta, when whoever owns a task is about to start the day.
    schedule.command("ats:onboarding-due").daily_at("00:15");
    // 08:00 in Jakarta, the morning after an interview.
    schedule.command("ats:scorecards-due").daily_at("01:00");
    // 01:00 in Jakarta: a record's last day is over.
    schedule.command("ats:retention").daily_at("18:00");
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

/// Reminds of the onboarding tasks about to be due, and brings up those that are late.
#[command("ats:onboarding-due")]
async fn onboarding_due(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut reminded, mut escalated, mut failed) = (0, 0, false);
    for tenant in ports.organization().directory().tenants().await? {
        match tenancy::run(&tenant, async || manage_onboarding::chase_due(&ports, &tenant).await).await {
            Ok((told, late)) => {
                reminded += told;
                escalated += late;
            }
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "onboarding tasks not looked at: {error}");
            }
        }
    }
    console.line(format!("{reminded} pengingat, {escalated} tugas terlambat."));

    Ok(u8::from(failed))
}

/// Reminds, once, those who have not scored an interview they held.
#[command("ats:scorecards-due")]
async fn scorecards_due(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut reminded, mut failed) = (0, false);
    for tenant in ports.organization().directory().tenants().await? {
        match tenancy::run(&tenant, async || {
            manage_interviews::remind_scorecards(&ports, &tenant).await
        })
        .await
        {
            Ok(told) => reminded += told,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "scorecards not looked at: {error}");
            }
        }
    }
    console.line(format!("{reminded} pengingat scorecard."));

    Ok(u8::from(failed))
}

/// Removes the candidate data whose time is over, or that a candidate asked to have removed.
#[command("ats:retention")]
async fn retention(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut purged, mut anonymized, mut deleted, mut failed) = (0, 0, 0, false);
    for tenant in ports.organization().directory().tenants().await? {
        match tenancy::run(&tenant, async || manage_retention::run_due(&ports, &tenant).await).await {
            Ok(removed) => {
                purged += removed.purged;
                anonymized += removed.anonymized;
                deleted += removed.deleted;
                failed |= removed.failed > 0;
            }
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "retention not run: {error}");
            }
        }
    }
    console.line(format!(
        "{anonymized} kandidat dianonimkan, {deleted} dihapus, {purged} berkas karyawan baru dibersihkan."
    ));

    Ok(u8::from(failed))
}
