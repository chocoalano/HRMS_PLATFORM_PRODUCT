//! What goes of those who left, once someone has said how long to keep it: their identity numbers
//! and their files. The person, their work history, their pay and the audit trail stay.

use laravel::db;
use laravel::time::ToSpan;
use serde_json::json;

use crate::domains::employees::application::ports::{Files, Journal, Ports};
use crate::domains::employees::domain::repositories::{
    DocumentRepository, IdentityRepository, ProfileChangeRepository,
};
use crate::domains::employees::domain::{AuditAction, AuditEntry};
use crate::domains::organization::{People as _, Ports as _};
use crate::shared::auth::User;
use crate::shared::tenancy::{self, Tenant, TenantScope, retention};

const SUBJECT: &str = "former_employees";

/// Fewer years would delete what a claim after leaving may still need.
pub const MINIMUM_YEARS: u32 = 5;

pub async fn years(scope: TenantScope) -> laravel::Result<Option<u32>> {
    retention::years(scope, SUBJECT).await
}

pub async fn keep(ports: &impl Ports, tenant: &Tenant, actor: &User, years: Option<u32>) -> laravel::Result<()> {
    db::transaction(async |_| {
        retention::keep_for(TenantScope::of(tenant), SUBJECT, years).await?;
        let entry = AuditEntry {
            action: AuditAction::RetentionChanged,
            subject: "employees:former".to_owned(),
            meta: json!({ "years": years }),
            before: None,
            after: None,
        };
        ports.journal().audit(tenant, Some(actor), entry).await
    })
    .await
}

/// Returns how many people had something removed.
pub async fn run(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let Some(years) = years(scope).await? else {
        return Ok(0);
    };
    let before = tenancy::today().checked_sub(i64::from(years).years())?;
    let mut purged = 0;
    for person in ports.organization().people().all(scope).await? {
        // Without a day on record there is nothing to count from, so it all stays.
        if !person.has_left || !person.left_on.is_some_and(|left| left < before) {
            continue;
        }
        let mut removed = false;
        for document in ports.documents().every_of(scope, person.id).await? {
            // The file first: a row still naming a file that is gone is tried again tomorrow.
            ports.files().remove(&document.details.path).await?;
            ports.documents().erase(scope, document.id).await?;
            removed = true;
        }
        for request in ports.profile_changes().every_of(scope, person.id).await? {
            if let Some(evidence) = &request.evidence {
                ports.files().remove(&evidence.path).await?;
            }
            ports.profile_changes().erase(scope, request.id).await?;
            removed = true;
        }
        removed |= ports.identities().remove(scope, person.id).await?;
        purged += usize::from(removed);
    }
    if purged > 0 {
        let entry = AuditEntry {
            action: AuditAction::RecordsPurged,
            subject: "employees:former".to_owned(),
            meta: json!({ "people": purged, "left_before": before.to_string() }),
            before: None,
            after: None,
        };
        ports.journal().audit(tenant, None, entry).await?;
    }

    Ok(purged)
}
