//! Work done by the queue worker. A job carries its tenant: nothing about the request that queued
//! it is in scope when it runs.

use laravel::console::{Console, command};
use laravel::queue::{Queueable, job};
use laravel::schedule::{self, Schedule};
use laravel::str;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::domains::employees::application::ports::{Answer, AppAccess, Ports};
use crate::domains::employees::application::services::{
    change_profile, export_identities, manage_access, manage_employment, purge_former, send_reminders, start_incoming,
};
use crate::domains::employees::domain::AccessStatus;
use crate::domains::employees::domain::repositories::{AccessRepository, AccountDirectory, EmployeeRepository};
use crate::domains::employees::ports;
use crate::shared::events::{correlation_id, resume_correlation};
use crate::shared::tenancy::{self, Tenant, TenantScope};

/// Takes an employee's access away at the platform, by their account and by the address they were
/// invited at.
#[derive(Clone, Queueable, Serialize, Deserialize)]
pub struct RevokeAccess {
    pub tenant_id: u64,
    pub employee_id: u64,
    pub sub: Option<String>,
    pub email: Option<String>,
    /// The `sub` of whoever pressed the button, for the platform's record.
    pub actor: String,
    /// Whether the employee's row shows how this went. It doesn't for a withdrawn invitation.
    pub tracked: bool,
    // The three below are missing from jobs queued before they were added...
    /// The platform's id of the tenant, whatever the local rows number it.
    #[serde(default)]
    pub tenant_public_id: Option<String>,
    /// The request this was queued by.
    #[serde(default)]
    pub correlation_id: Option<String>,
    /// Names this intent to the platform, the same however often it is tried.
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

// The name jobs already queued were stored under.
#[job(name = "app::jobs::RevokeAccess", tries = 12, backoff = [10.seconds(), 1.minutes(), 5.minutes(), 15.minutes(), 1.hours()], timeout = 60.seconds())]
impl RevokeAccess {
    pub async fn handle(self) -> laravel::Result<()> {
        let ports = ports();
        let tenant = self.resume(&ports).await?;

        tenancy::run(&tenant, async || self.revoke(&ports, &tenant).await).await
    }

    /// Out of tries: the page offers the button again.
    pub async fn failed(self, _error: &laravel::Error) -> laravel::Result<()> {
        let ports = ports();
        let tenant = self.resume(&ports).await?;

        tenancy::run(&tenant, async || self.give_up(&ports).await).await
    }
}

impl RevokeAccess {
    /// A revocation to queue, carrying all a worker needs to know.
    pub fn new(
        tenant: &Tenant,
        employee_id: u64,
        sub: Option<String>,
        email: Option<String>,
        actor: &str,
        tracked: bool,
    ) -> Self {
        Self {
            tenant_id: tenant.id,
            employee_id,
            sub,
            email,
            actor: actor.to_owned(),
            tracked,
            tenant_public_id: Some(tenant.sso_tenant_id.clone()),
            correlation_id: Some(correlation_id()),
            idempotency_key: Some(format!("revoke:{}", str::uuid())),
        }
    }

    /// Takes up what the job carries, and finds the tenant it is about.
    async fn resume(&self, ports: &impl Ports) -> laravel::Result<Tenant> {
        if let Some(id) = &self.correlation_id {
            resume_correlation(id);
        }

        match &self.tenant_public_id {
            Some(id) => ports.accounts().tenant_by_public_id(id).await,
            None => ports.accounts().tenant(self.tenant_id).await,
        }
    }

    /// Marks the access as not taken away. Call it inside `tenancy::run`.
    pub async fn give_up(&self, ports: &impl Ports) -> laravel::Result<()> {
        let tenant = self.resume(ports).await?;

        self.not_done(ports, &tenant, "Belum berhasil dicabut. Coba cabut lagi.")
            .await
    }

    async fn revoke(&self, ports: &impl Ports, tenant: &Tenant) -> laravel::Result<()> {
        let scope = TenantScope::of(tenant);
        // Someone invited the employee again since: that decision is the newer one.
        if self.tracked && !ports.access().is_revoking(scope, self.employee_id).await? {
            return Ok(());
        }
        let (sub, email) = manage_access::not_held_by_others(
            ports,
            scope,
            self.employee_id,
            self.sub.as_deref(),
            self.email.as_deref(),
        )
        .await?;
        let mut people: Vec<(&str, Value)> = Vec::new();
        if let Some(sub) = sub {
            people.push(("sub", json!({ "sub": sub, "actor": self.actor })));
        }
        if let Some(email) = email {
            people.push(("email", json!({ "email": email, "actor": self.actor })));
        }
        // All of it belongs to someone still here: there is nothing of this employee's to report.
        if people.is_empty() {
            return self.forget(ports, scope).await;
        }

        for (kind, person) in &people {
            // Each person asked for is a request of its own, so each has its own key.
            let key = self.idempotency_key.as_ref().map(|key| format!("{key}:{kind}"));
            let answer = ports
                .platform()
                .call(tenant, "app-access/revocations", person, key.as_deref())
                .await?;
            match answer {
                Answer::Accepted(_) => {}
                Answer::Refused { status, code, message } => {
                    // Trying again changes nothing about these.
                    if matches!(status, 403 | 422) {
                        let why = if code == "protected" {
                            "Pemilik atau admin: cabut aksesnya di console SSO.".to_owned()
                        } else {
                            format!("Cabut di console SSO. {message}")
                        };
                        return self.not_done(ports, tenant, &why).await;
                    }
                    return Err(laravel::abort_with(503, message));
                }
            }
        }

        self.done(ports, scope).await
    }

    async fn done(&self, ports: &impl Ports, scope: TenantScope) -> laravel::Result<()> {
        if !self.tracked {
            return Ok(());
        }
        // What was withdrawn was an invitation to an address the employee no longer has.
        let employee = ports.employees().find(scope, self.employee_id).await?;
        if employee.is_some_and(|employee| {
            !employee.status.has_left() && employee.user_id.is_none() && employee.email != self.email
        }) {
            return self.forget(ports, scope).await;
        }

        ports.access().revoked(scope, self.employee_id).await
    }

    async fn forget(&self, ports: &impl Ports, scope: TenantScope) -> laravel::Result<()> {
        if self.tracked {
            ports.access().forget_revoking(scope, self.employee_id).await?;
        }

        Ok(())
    }

    /// A withdrawn invitation has no row left, so one is made: otherwise nothing would show that the
    /// old address can still get in.
    async fn not_done(&self, ports: &impl Ports, tenant: &Tenant, why: &str) -> laravel::Result<()> {
        let scope = TenantScope::of(tenant);
        if self.tracked {
            ports
                .access()
                .revoke_failed(scope, self.employee_id, why.to_owned())
                .await?;
        } else if let Some(email) = &self.email
            && !ports.access().exists(scope, self.employee_id).await?
        {
            let why = format!("Undangan ke {email} belum dicabut. {why}");
            manage_access::record(
                ports,
                scope,
                self.employee_id,
                email,
                AccessStatus::RevokeFailed,
                Some(&why),
                None,
            )
            .await?;
        }

        Ok(())
    }
}

/// Brings records up to the employment changes whose day has come, in every tenant. One tenant that
/// can't be reached doesn't stop the others.
#[command("employment:apply")]
async fn apply_employment(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut applied, mut failed) = (0, false);
    for tenant in ports.accounts().tenants().await? {
        match tenancy::run(&tenant, async || manage_employment::apply_due(&ports, &tenant).await).await {
            Ok(count) => applied += count,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "employment changes not applied: {error}");
            }
        }
    }
    console.line(format!("{applied} perubahan diterapkan."));

    Ok(u8::from(failed))
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("profile:close-departed").hourly();
    schedule.command("employees:chase").hourly();
    // Soon after the day begins, so that the record is right by the time anyone opens it.
    schedule.command("employment:apply").daily_at("00:10");
    // Hourly, so that a first day begins soon after midnight in every company's zone.
    schedule.command("employees:start").hourly();
    // Before the workday, and after the day's changes have been applied.
    schedule.command("hr:remind").daily_at("07:00");
    // In the small hours in Indonesia, after the files were backed up.
    schedule.command("employees:retention").daily_at("19:15");
}

/// Sets to work those whose first day has come, in every tenant.
#[command("employees:start")]
async fn start_employees(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut started, mut failed) = (0, false);
    for tenant in ports.accounts().tenants().await? {
        match tenancy::run(&tenant, async || start_incoming::due(&ports, &tenant).await).await {
            Ok(count) => started += count,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "new employees not started: {error}");
            }
        }
    }
    console.line(format!("{started} karyawan mulai bekerja."));

    Ok(u8::from(failed))
}

/// Emails what is about to run out to those who may act on it, in every tenant.
#[command("hr:remind")]
async fn remind(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut listed, mut failed) = (0, false);
    for tenant in ports.accounts().tenants().await? {
        match tenancy::run(&tenant, async || send_reminders::run(&ports, &tenant).await).await {
            Ok(count) => listed += count,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "reminders not sent: {error}");
            }
        }
    }
    console.line(format!("{listed} pengingat dikirim."));

    Ok(u8::from(failed))
}

/// Removes what is past its keeping of those who left, where a limit was chosen.
#[command("employees:retention")]
async fn retention(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut purged, mut failed) = (0, false);
    for tenant in ports.accounts().tenants().await? {
        match tenancy::run(&tenant, async || purge_former::run(&ports, &tenant).await).await {
            Ok(count) => purged += count,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "employee retention not applied: {error}");
            }
        }
    }
    console.line(format!("Data {purged} mantan karyawan dihapus."));

    Ok(u8::from(failed))
}

/// Closes profile changes asked by those who left, or whose account may not sign in.
#[command("profile:close-departed")]
async fn close_departed(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let (mut closed, mut failed) = (0, false);
    for tenant in ports.accounts().tenants().await? {
        match tenancy::run(&tenant, async || change_profile::close_departed(&ports, &tenant).await).await {
            Ok(count) => closed += count,
            Err(error) => {
                failed = true;
                tracing::warn!(tenant_id = %tenant.sso_tenant_id, "departed profile changes not closed: {error}");
            }
        }
    }
    console.line(format!("{closed} pengajuan perubahan data ditutup."));

    Ok(u8::from(failed))
}

/// Asks those who may decide only since about what waits, and brings up again profile and
/// employment changes that have waited past their limit.
#[command("employees:chase")]
async fn chase(console: &mut Console) -> laravel::Result<u8> {
    let ports = ports();
    let mut failed = false;
    for tenant in ports.accounts().tenants().await? {
        let chased = tenancy::run(&tenant, async || {
            change_profile::chase(&ports, &tenant).await?;
            manage_employment::chase(&ports, &tenant).await?;
            export_identities::chase(&ports, &tenant).await
        })
        .await;
        if let Err(error) = chased {
            failed = true;
            tracing::warn!(tenant_id = %tenant.sso_tenant_id, "waiting changes not chased: {error}");
        }
    }
    console.line("Batas waktu perubahan data diperiksa.");

    Ok(u8::from(failed))
}
