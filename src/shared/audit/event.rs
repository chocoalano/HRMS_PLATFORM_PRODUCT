use laravel::db::Json;
use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;
use serde_json::Value;

use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;

/// An append-only record of an import, export, permission change or account link.
#[model]
pub struct AuditEvent {
    pub id: u64,
    pub tenant_id: u64,
    pub actor_user_id: Option<u64>,
    /// The platform's id of the actor.
    pub actor_sub: Option<String>,
    pub action: String,
    pub subject: Option<String>,
    #[default]
    pub meta: Json<Value>,
    /// The request, or the job, that caused it.
    pub correlation_id: Option<String>,
    /// The one request that made it happen.
    pub causation_id: Option<String>,
    /// Keyed fingerprints of the record before and after the change.
    pub before_hash: Option<String>,
    pub after_hash: Option<String>,
    /// What the one who looked at, or took, confidential data said it was for. Empty where the access
    /// does not ask.
    #[default]
    pub purpose: Option<String>,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub tenant: BelongsTo<Tenant>,
    #[belongs_to(foreign_key = "actor_user_id")]
    pub actor: BelongsTo<Option<User>>,
}
