//! The settings of analytics a tenant chose, and the code's where it chose none.

use serde_json::json;

use crate::domains::analytics::application::ports::Holders;
use crate::domains::analytics::application::ports::{Journal, Ports};
use crate::domains::analytics::domain::anomaly::{AnomalyRefusal, Thresholds};
use crate::domains::analytics::domain::repositories::SettingsRepository;
use crate::domains::analytics::domain::{AnalyticsRefusal, AuditAction, AuditEntry, Settings};
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::{Tenant, TenantScope};

pub async fn settings(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Settings> {
    ports.settings().get(scope).await
}

/// Saves the settings. The trail names what changed, not what it changed to; the same settings again
/// write nothing.
pub async fn save(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    settings: Settings,
) -> laravel::Result<Result<(), AnalyticsRefusal>> {
    let scope = TenantScope::of(tenant);
    if let Err(refusal) = settings.check() {
        return Ok(Err(refusal));
    }

    laravel::db::transaction(async |_| {
        let before = ports.settings().get(scope).await?;
        let changed = before.changed(&settings);
        if changed.is_empty() {
            return Ok(Ok(()));
        }

        ports.settings().save(scope, &settings).await?;
        let entry = AuditEntry {
            action: AuditAction::SettingsSaved,
            subject: "analytics:settings".to_owned(),
            meta: json!({ "changed": changed }),
        };
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// The numbers of the anomaly rules the tenant set, each within its limits.
pub async fn thresholds(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Thresholds> {
    ports.settings().thresholds(scope).await
}

/// Saves the numbers of the anomaly rules. Whoever manages analytics may; the trail names what changed,
/// not what it changed to, and the same numbers again write nothing.
pub async fn save_thresholds(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    wanted: Thresholds,
) -> laravel::Result<Result<(), AnomalyRefusal>> {
    if !ports
        .holders()
        .holding(tenant, permission::ANALYTICS_MANAGE)
        .await?
        .contains(&actor.sub)
    {
        return Ok(Err(AnomalyRefusal::NotAllowed));
    }
    if let Err(refusal) = wanted.check() {
        return Ok(Err(refusal));
    }
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        let before = ports.settings().thresholds(scope).await?;
        let changed = before.changed(&wanted);
        if changed.is_empty() {
            return Ok(Ok(()));
        }

        ports.settings().save_thresholds(scope, &wanted).await?;
        let entry = AuditEntry {
            action: AuditAction::SettingsSaved,
            subject: "analytics:settings".to_owned(),
            meta: json!({ "changed": changed }),
        };
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(Ok(()))
    })
    .await
}
