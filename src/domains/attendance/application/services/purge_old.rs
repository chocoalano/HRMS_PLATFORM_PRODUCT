//! What attendance lets go of besides selfies: the evidence of decided corrections after 90 days,
//! and old punches once someone has said how long they are kept.

use laravel::db;
use laravel::time::ToSpan;
use serde_json::json;

use crate::domains::attendance::application::ports::{Journal, Ports, PrivateFiles};
use crate::domains::attendance::domain::repositories::{CorrectionRepository, PunchRepository};
use crate::domains::attendance::domain::{AuditAction, AuditEntry};
use crate::shared::auth::User;
use crate::shared::tenancy::{self, Tenant, TenantScope, retention};

const SUBJECT: &str = "punches";
const EVIDENCE_DAYS: i64 = 90;

/// Fewer years would delete what a dispute about pay may still need.
pub const MINIMUM_YEARS: u32 = 2;

pub async fn punch_years(scope: TenantScope) -> laravel::Result<Option<u32>> {
    retention::years(scope, SUBJECT).await
}

pub async fn keep_punches(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    years: Option<u32>,
) -> laravel::Result<()> {
    db::transaction(async |_| {
        retention::keep_for(TenantScope::of(tenant), SUBJECT, years).await?;
        let entry = AuditEntry {
            action: AuditAction::RetentionChanged,
            subject: "attendance:punches".to_owned(),
            meta: json!({ "years": years }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await
    })
    .await
}

/// Returns how many pieces of evidence and how many punches went.
pub async fn run(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<(usize, usize)> {
    Ok((evidence(ports, tenant).await?, punches(ports, tenant).await?))
}

async fn evidence(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let before = laravel::now().timestamp().checked_sub((EVIDENCE_DAYS * 24).hours())?;
    let mut removed = 0;
    for correction in ports.corrections().with_evidence_before(scope, before).await? {
        let Some(path) = &correction.evidence_path else {
            continue;
        };
        ports.files().remove(path).await?;
        ports.corrections().evidence_removed(scope, correction.id).await?;
        removed += 1;
    }
    if removed > 0 {
        let entry = AuditEntry {
            action: AuditAction::EvidencePurged,
            subject: "attendance:evidence".to_owned(),
            meta: json!({ "removed": removed }),
        };
        ports.journal().audit(tenant, None, entry).await?;
    }

    Ok(removed)
}

async fn punches(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let Some(years) = punch_years(scope).await? else {
        return Ok(0);
    };
    let before = tenancy::today().checked_sub(i64::from(years).years())?;
    let old = ports.punches().dated_before(scope, before).await?;
    if old.is_empty() {
        return Ok(0);
    }
    for punch in &old {
        if let Some(path) = &punch.selfie_path {
            ports.files().remove(path).await?;
        }
    }
    ports.punches().remove_dated_before(scope, before).await?;
    let entry = AuditEntry {
        action: AuditAction::PunchesPurged,
        subject: "attendance:punches".to_owned(),
        meta: json!({ "removed": old.len(), "before": before.to_string() }),
    };
    ports.journal().audit(tenant, None, entry).await?;

    Ok(old.len())
}
