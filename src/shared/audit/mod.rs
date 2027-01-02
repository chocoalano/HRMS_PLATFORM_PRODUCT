//! The append-only audit trail of each tenant.

mod event;

pub use event::AuditEvent;

use std::collections::BTreeMap;

use laravel::context;
use laravel::db::Json;
use laravel::model::create;
use serde_json::{Value, json};

use crate::shared::auth::User;
use crate::shared::events::{causation_id, correlation_id, hmac_hex};
use crate::shared::tenancy::Tenant;

/// The most a purpose says; what is longer is cut at that, so that a long one cannot stop the entry.
pub const PURPOSE_LENGTH: usize = 200;

/// The context key under which a call of the platform's support staff is known for as long as it runs.
/// Only the middleware that admits such a call sets it.
pub const SUPPORT_CONTEXT: &str = "support_call";
/// What an entry written during such a call says it came through.
pub const VIA: &str = "dukungan platform";

/// Appends one event to a tenant's audit trail. `actor` is `None` for what the system does on its
/// own. `subject` names what the event is about, such as `user:7` or `import:3`.
pub async fn record(
    tenant: &Tenant,
    actor: Option<&User>,
    action: &str,
    subject: &str,
    meta: Value,
) -> laravel::Result<()> {
    record_change(tenant, actor, action, subject, meta, None, None).await
}

/// `record` for a change to a record: `before` and `after` are the record as it was and as it is.
/// Only a fingerprint of each is kept, so the trail can show what changed hands without holding it.
pub async fn record_change(
    tenant: &Tenant,
    actor: Option<&User>,
    action: &str,
    subject: &str,
    meta: Value,
    before: Option<&Value>,
    after: Option<&Value>,
) -> laravel::Result<()> {
    append(tenant, actor, action, subject, None, meta, before, after).await
}

/// `record` for looking at, or taking, what is confidential: what it was for goes in a column of its
/// own, so that the reader of the trail can ask for it. A blank purpose is none. The trail reads such
/// an entry as an access or an export by its action (see `analytics::domain::taxonomy`); nothing here
/// decides that.
pub async fn record_access(
    tenant: &Tenant,
    actor: Option<&User>,
    action: &str,
    subject: &str,
    purpose: Option<&str>,
    meta: Value,
) -> laravel::Result<()> {
    let purpose = purpose
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| text.chars().take(PURPOSE_LENGTH).collect::<String>());

    append(tenant, actor, action, subject, purpose, meta, None, None).await
}

#[allow(clippy::too_many_arguments)]
async fn append(
    tenant: &Tenant,
    actor: Option<&User>,
    action: &str,
    subject: &str,
    purpose: Option<String>,
    meta: Value,
    before: Option<&Value>,
    after: Option<&Value>,
) -> laravel::Result<()> {
    create!(AuditEvent {
        tenant_id: tenant.id,
        actor_user_id: actor.map(|user| user.id),
        actor_sub: actor.map(|user| user.sub.clone()),
        action: action.to_owned(),
        subject: subject.to_owned(),
        meta: Json(with_support_marker(meta)),
        correlation_id: Some(correlation_id()),
        causation_id: causation_id(),
        before_hash: before.map(|value| fingerprint(tenant, value)),
        after_hash: after.map(|value| fingerprint(tenant, value)),
        purpose: purpose,
    })
    .await?;

    Ok(())
}

/// The most of the reason a marked entry keeps.
const MARKED_REASON_LENGTH: usize = 500;

/// What an entry written during a call of the platform's support staff says of it, in `meta.support`.
/// It comes only from the context the middleware that admits such a call sets, never from anything the
/// caller sent, so every way of writing an entry is marked alike.
fn with_support_marker(meta: Value) -> Value {
    let Some(mut call) = context::get_hidden::<Value>(SUPPORT_CONTEXT) else {
        return meta;
    };
    if let Some(reason) = call["reason"].as_str() {
        call["reason"] = Value::String(reason.chars().take(MARKED_REASON_LENGTH).collect());
    }

    match meta {
        Value::Object(mut fields) => {
            fields.insert("support".to_owned(), call);
            Value::Object(fields)
        }
        Value::Null => json!({ "support": call }),
        other => json!({ "detail": other, "support": call }),
    }
}

/// Different in every tenant, and not to be worked back to a value without the application's key.
/// Rotating the key leaves older fingerprints comparable only among themselves.
fn fingerprint(tenant: &Tenant, value: &Value) -> String {
    let config = laravel::config();
    let key = config.app.key.as_deref().expect("the application has a key");
    let message = format!("audit:{}:{}", tenant.sso_tenant_id, sorted(value));

    hmac_hex(key, message.as_bytes())
}

/// The same record gives the same text however its fields were put together.
fn sorted(value: &Value) -> Value {
    match value {
        Value::Object(fields) => {
            let ordered: BTreeMap<&String, Value> = fields.iter().map(|(name, value)| (name, sorted(value))).collect();
            Value::Object(ordered.into_iter().map(|(name, value)| (name.clone(), value)).collect())
        }
        Value::Array(items) => Value::Array(items.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    mod support_marker_tests;
    mod trail_tests;
}
