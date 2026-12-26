//! The settings of analytics a tenant chose, and the code's where it chose none.

use serde_json::json;

use crate::domains::analytics::application::ports::Holders;
use crate::domains::analytics::application::ports::{Journal, Ports};
use crate::domains::analytics::domain::anomaly::AnomalyRefusal;
use crate::domains::analytics::domain::repositories::SettingsRepository;
use crate::domains::analytics::domain::{AccessWatch, AnalyticsRefusal, AuditAction, AuditEntry, Settings};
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

/// What the tenant set for watching access: the numbers of the anomaly rules, each within its limits, and
/// the working day an export is judged by.
pub async fn watch(ports: &impl Ports, scope: TenantScope) -> laravel::Result<AccessWatch> {
    ports.settings().watch(scope).await
}

/// Saves what is set for watching access. Whoever manages analytics may; the trail names what changed,
/// not what it changed to, and the same numbers again write nothing.
pub async fn save_watch(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    wanted: AccessWatch,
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
        let before = ports.settings().watch(scope).await?;
        let changed = before.changed(&wanted);
        if changed.is_empty() {
            return Ok(Ok(()));
        }

        ports.settings().save_watch(scope, &wanted).await?;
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
