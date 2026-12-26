//! Analytics' unattended work. A job carries names and nothing about what its person may see: the view
//! is worked out again when the job runs.

use laravel::console::{Console, command};
use laravel::queue::{Queueable, job};
use laravel::schedule::{self, Schedule};
use serde::{Deserialize, Serialize};

use crate::domains::analytics::application::ports::{Accounts as _, Ports};
use crate::domains::analytics::application::services::{run_reports, scan_access};
use crate::domains::analytics::domain::run::Run;
use crate::domains::analytics::ports;
use crate::shared::events::{correlation_id, resume_correlation};
use crate::shared::tenancy::{self, Tenant};
use laravel::time::Timestamp;

/// Makes the file of one run of a report.
#[derive(Clone, Queueable, Serialize, Deserialize)]
pub struct RunReportJob {
    /// The platform's id of the tenant, whatever the local rows number it.
    pub tenant_public_id: String,
    /// The request this was queued by.
    pub correlation_id: String,
    /// Whose view the run reads through, as the platform names them.
    pub requested_by_sub: String,
    pub run_id: String,
    /// The same however often the job is tried: a run that is not queued is not done again.
    pub idempotency_key: String,
}

#[job(name = "analytics:run-report", tries = 1, timeout = 600.seconds())]
impl RunReportJob {
    pub async fn handle(self) -> laravel::Result<()> {
        resume_correlation(&self.correlation_id);
        let ports = ports();
        let tenant = ports.accounts().tenant(&self.tenant_public_id).await?;

        tenancy::run(&tenant, async || {
            run_reports::execute(&ports, &tenant, &self.run_id, &self.requested_by_sub).await
        })
        .await
    }
}

impl RunReportJob {
    pub fn new(tenant: &Tenant, run: &Run, requested_by_sub: &str) -> Self {
        Self {
            tenant_public_id: tenant.sso_tenant_id.clone(),
            correlation_id: correlation_id(),
            requested_by_sub: requested_by_sub.to_owned(),
            run_id: run.public_id.clone(),
            idempotency_key: format!("run:{}", run.public_id),
        }
    }
}

/// Looks for unusual access in one tenant.
#[derive(Clone, Queueable, Serialize, Deserialize)]
pub struct ScanTenantJob {
    /// The platform's id of the tenant, whatever the local rows number it.
    pub tenant_public_id: String,
    /// The scan this was queued by.
    pub correlation_id: String,
    /// The same for every try of one quarter of an hour: what a scan keeps, it keeps once.
    pub idempotency_key: String,
}

#[job(name = "analytics:scan-tenant", tries = 1, timeout = 300.seconds())]
impl ScanTenantJob {
    pub async fn handle(self) -> laravel::Result<()> {
        resume_correlation(&self.correlation_id);
        let ports = ports();
        let tenant = ports.accounts().tenant(&self.tenant_public_id).await?;

        tenancy::run(&tenant, async || {
            scan_access::scan(&ports, &tenant, laravel::now().timestamp())
                .await
                .map(|_| ())
        })
        .await
    }
}

impl ScanTenantJob {
    pub fn new(tenant: &Tenant, at: Timestamp) -> Self {
        Self {
            tenant_public_id: tenant.sso_tenant_id.clone(),
            correlation_id: correlation_id(),
            idempotency_key: format!("scan:{}:{}", tenant.sso_tenant_id, at.as_second() / (15 * 60)),
        }
    }
}

/// Queues a scan for every tenant known here, one job each, so that one that fails stops no other.
/// Returns how many were queued and whether any could not be.
pub async fn queue_scans(ports: &impl Ports, at: Timestamp) -> laravel::Result<(u32, bool)> {
    let (mut queued, mut failed) = (0, false);
    for tenant in ports.accounts().tenants().await? {
        match ScanTenantJob::new(&tenant, at).dispatch().await {
            Ok(_) => queued += 1,
            Err(error) => {
                failed = true;
                laravel::report(error);
            }
        }
    }

    Ok((queued, failed))
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    // In the small hours in Indonesia, after the files were backed up.
    schedule.command("analytics:purge-outputs").daily_at("19:45");
    schedule.command("analytics:scan-access").every_fifteen_minutes();
    schedule.command("analytics:sweep-runs").every_five_minutes();
}

/// Gives up the runs whose job is gone, in every tenant. One that can't be reached doesn't stop the others.
#[command("analytics:sweep-runs")]
async fn sweep_runs(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut swept, mut failed) = (0, false);
    for tenant in ports.accounts().tenants().await? {
        match tenancy::run(&tenant, async || run_reports::sweep_stuck(&ports, &tenant).await).await {
            Ok(count) => swept += count,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "stuck runs not swept: {error}");
            }
        }
    }
    console.line(format!("{swept} run yang macet dihentikan."));

    Ok(u8::from(failed))
}

/// Queues the look for unusual access in every tenant.
#[command("analytics:scan-access")]
async fn scan_access_command(console: &mut Console) -> laravel::Result<u8> {
    let (queued, failed) = queue_scans(&ports(), laravel::now().timestamp()).await?;
    console.line(format!("{queued} pemindaian akses diantrekan."));

    Ok(u8::from(failed))
}

/// Removes the files of runs whose time is up, in every tenant. One that can't be reached doesn't stop
/// the others.
#[command("analytics:purge-outputs")]
async fn purge_outputs(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut purged, mut failed) = (0, false);
    for tenant in ports.accounts().tenants().await? {
        match tenancy::run(&tenant, async || run_reports::purge_outputs(&ports, &tenant).await).await {
            Ok(count) => purged += count,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "report outputs not purged: {error}");
            }
        }
    }
    console.line(format!("{purged} keluaran laporan dihapus."));

    Ok(u8::from(failed))
}
