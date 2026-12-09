use laravel::db::Json;
use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;
use serde_json::Value;

use crate::models::{Tenant, User};

/// An append-only record of an import, export, permission change or account link.
#[model]
pub struct AuditEvent {
    pub id: u64,
    pub tenant_id: u64,
    pub actor_user_id: Option<u64>,
    pub action: String,
    pub subject: Option<String>,
    #[default]
    pub meta: Json<Value>,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub tenant: BelongsTo<Tenant>,
    #[belongs_to(foreign_key = "actor_user_id")]
    pub actor: BelongsTo<Option<User>>,
}
