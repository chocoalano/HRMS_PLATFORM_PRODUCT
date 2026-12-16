//! Whether the tenant's payroll figures BPJS, PPh 21 and THR, and the risk class of its JKK.

use serde_json::json;

use crate::domains::statutory::application::ports::{Journal, Ports};
use crate::domains::statutory::domain::repositories::StatutoryRepository;
use crate::domains::statutory::domain::{AuditAction, AuditEntry, Settings, StatutoryRefusal};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

pub async fn settings(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Settings> {
    ports.statutes().settings(scope).await
}

/// Saves the settings. It cannot be switched on while the table of rates is empty.
pub async fn save(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    settings: Settings,
) -> laravel::Result<Result<(), StatutoryRefusal>> {
    let scope = TenantScope::of(tenant);
    if !(1..=5).contains(&settings.risk_class) {
        return Ok(Err(StatutoryRefusal::BadRiskClass));
    }

    laravel::db::transaction(async |_| {
        if settings.enabled && ports.statutes().rates(scope).await?.is_empty() {
            return Ok(Err(StatutoryRefusal::NoRates));
        }
        let before = ports.statutes().settings(scope).await?;
        ports.statutes().save_settings(scope, settings).await?;
        let entry = AuditEntry {
            action: AuditAction::SettingsSaved,
            subject: "statutory:settings".to_owned(),
            meta: json!({
                "enabled": settings.enabled,
                "was_enabled": before.enabled,
                "risk_class": settings.risk_class,
            }),
        };
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(Ok(()))
    })
    .await
}
