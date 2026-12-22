//! Learning's unattended work, one tenant after another. One that can't be reached doesn't stop the
//! others.

use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::domains::lms::application::ports::Ports;
use crate::domains::lms::application::services::{assign_courses, chase_learning};
use crate::domains::lms::ports;
use crate::domains::organization::{Directory as _, Ports as _};
use crate::shared::tenancy;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    // 07:45 in Jakarta, after people who start today have been made active.
    schedule.command("lms:assign").daily_at("00:45");
    // 08:00 in Jakarta, once the day's assignments are made.
    schedule.command("lms:daily").daily_at("01:00");
}

/// Assigns courses to whoever their rules have come to take in.
#[command("lms:assign")]
async fn assign(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut assigned, mut failed) = (0, false);
    for tenant in ports.organization().directory().tenants().await? {
        match tenancy::run(&tenant, async || assign_courses::apply_all(&ports, &tenant).await).await {
            Ok(enrolled) => assigned += enrolled,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "courses not assigned: {error}");
            }
        }
    }
    console.line(format!("{assigned} penugasan kursus."));

    Ok(u8::from(failed))
}

/// Ends quiz attempts that ran out, assigns courses again before certificates run out, reminds
/// what is due and tells managers and L&D what is late.
#[command("lms:daily")]
async fn daily(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut total, mut failed) = (chase_learning::Chased::default(), false);
    for tenant in ports.organization().directory().tenants().await? {
        match tenancy::run(&tenant, async || chase_learning::run(&ports, &tenant).await).await {
            Ok(done) => {
                total.expired += done.expired;
                total.renewed += done.renewed;
                total.reminded += done.reminded;
                total.escalated += done.escalated;
            }
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "learning not followed up: {error}");
            }
        }
    }
    console.line(format!(
        "{} percobaan kuis kedaluwarsa, {} sertifikasi ulang, {} pengingat, {} eskalasi.",
        total.expired, total.renewed, total.reminded, total.escalated
    ));

    Ok(u8::from(failed))
}
