use laravel::db::Json;
use laravel::model::create;

use crate::models::{AuditEvent, Tenant, User};

/// Appends one event to a tenant's audit trail. `actor` is `None` for what the system does on its
/// own. `subject` names what the event is about, such as `user:7` or `import:3`.
pub async fn record(
    tenant: &Tenant,
    actor: Option<&User>,
    action: &str,
    subject: &str,
    meta: serde_json::Value,
) -> laravel::Result<()> {
    create!(AuditEvent {
        tenant_id: tenant.id,
        actor_user_id: actor.map(|user| user.id),
        action: action.to_owned(),
        subject: subject.to_owned(),
        meta: Json(meta),
    })
    .await?;

    Ok(())
}
