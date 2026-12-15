use laravel::db::Json;
use laravel::model::{create, model};
use laravel::str;
use laravel::time::Timestamp;
use serde_json::Value;

use super::correlation_id;
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;

/// One event waiting for, or delivered by, the relay.
#[model]
pub struct OutboxEvent {
    pub id: u64,
    pub event_id: String,
    pub tenant_id: u64,
    pub tenant_public_id: String,
    pub name: String,
    pub subject: String,
    pub payload: Json<Value>,
    pub correlation_id: Option<String>,
    pub actor_sub: Option<String>,
    #[default]
    pub occurred_at: Timestamp,
    pub published_at: Option<Timestamp>,
    /// Deliveries that failed so far.
    #[default]
    pub attempts: i32,
    /// Not tried again before this.
    pub next_attempt_at: Option<Timestamp>,
    /// Set when the relay gave up; `outbox:retry` clears it.
    pub failed_at: Option<Timestamp>,
    pub last_error: Option<String>,
}

/// Leaves an event in the outbox of the tenant in scope. Call it in the transaction that makes the
/// change it tells of.
pub async fn publish(
    tenant: &Tenant,
    actor: Option<&User>,
    name: &str,
    subject: &str,
    payload: Value,
) -> laravel::Result<()> {
    create!(OutboxEvent {
        event_id: str::uuid().to_string(),
        tenant_id: tenant.id,
        tenant_public_id: tenant.sso_tenant_id.clone(),
        name: name.to_owned(),
        subject: subject.to_owned(),
        payload: Json(payload),
        correlation_id: Some(correlation_id()),
        actor_sub: actor.map(|user| user.sub.clone()),
    })
    .await?;

    Ok(())
}
