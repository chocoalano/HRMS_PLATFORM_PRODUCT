//! Selfies are kept long enough to settle a question about a punch, and no longer.

use laravel::time::ToSpan;
use serde_json::json;

use crate::domains::attendance::application::ports::{Journal, Ports, PrivateFiles};
use crate::domains::attendance::domain::repositories::PunchRepository;
use crate::domains::attendance::domain::{AuditAction, AuditEntry};
use crate::shared::tenancy::{Tenant, TenantScope};

const KEPT_DAYS: i64 = 90;

/// Removes the pictures of punches older than that. The punches stay. Returns how many.
pub async fn run(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let before = laravel::now().timestamp().checked_sub((KEPT_DAYS * 24).hours())?;
    let old = ports.punches().with_selfie_before(scope, before).await?;
    let mut removed = 0;
    for punch in old {
        let Some(path) = &punch.selfie_path else { continue };
        // The file first: a punch still naming a file that is gone is tried again tomorrow.
        ports.files().remove(path).await?;
        ports.punches().selfie_removed(scope, punch.id).await?;
        removed += 1;
    }
    if removed > 0 {
        let entry = AuditEntry {
            action: AuditAction::SelfiesPurged,
            subject: "attendance:selfies".to_owned(),
            meta: json!({ "removed": removed }),
        };
        ports.journal().audit(tenant, None, entry).await?;
    }

    Ok(removed)
}
