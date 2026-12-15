//! A write that another system may send again after losing the answer: it is done once, and the
//! repeat is given the answer the first one got.

use laravel::axum::http::HeaderMap;
use laravel::db;
use laravel::model::{create, model, update};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use super::{correlation_id, hmac_hex};
use crate::shared::errors::api_error;
use crate::shared::tenancy::Tenant;

/// One key a caller used, and what was answered once the work behind it was done.
#[model(table = "idempotency_keys")]
pub struct IdempotencyKey {
    pub id: u64,
    pub tenant_id: u64,
    pub user_sub: String,
    pub key: String,
    pub fingerprint: String,
    pub status: Option<i32>,
    pub body: Option<db::Json<Value>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What a write answers.
pub struct Answer {
    pub status: u16,
    pub body: Value,
}

/// What the request asked, so that a key cannot be reused for something else.
pub fn fingerprint(request: &str, content: &[u8]) -> String {
    let config = laravel::config();
    let key = config.app.key.as_deref().expect("the application has a key");
    let mut message = format!("{request}\n").into_bytes();
    message.extend_from_slice(content);

    hmac_hex(key, &message)
}

/// The `Idempotency-Key` every API write carries, or `None` when it is missing or not usable.
pub fn key_of(headers: &HeaderMap) -> Option<String> {
    let key = headers.get("idempotency-key")?.to_str().ok()?.trim();

    (16..=255).contains(&key.len()).then(|| key.to_owned())
}

/// The refusal for a write that carries none.
pub fn no_key() -> Response {
    api_error(
        422,
        "idempotency_key_required",
        "Sertakan header Idempotency-Key sepanjang 16 sampai 255 karakter.",
    )
}

/// The answer of a write refused for what one field says. It leaves the key free.
pub fn refused(field: &str, message: impl Into<String>) -> Answer {
    let mut fields = serde_json::Map::new();
    fields.insert(field.to_owned(), json!([message.into()]));

    Answer {
        status: 422,
        body: json!({
            "error": { "code": "validation_failed", "message": "Periksa isian yang dikirim.", "fields": fields },
            "correlation_id": correlation_id(),
        }),
    }
}

/// Does the work once for this caller and key. Call it inside `tenancy::run` for the tenant, with a
/// key of 16 to 255 characters. Only a success is kept: work that was refused or failed changed
/// nothing, so the corrected request may be sent under the same key.
pub async fn once(
    tenant: &Tenant,
    sub: &str,
    key: &str,
    fingerprint: String,
    work: impl AsyncFnOnce() -> laravel::Result<Answer>,
) -> laravel::Result<Response> {
    let held = IdempotencyKey::tenant_id.eq(tenant.id) & IdempotencyKey::user_sub.eq(sub) & IdempotencyKey::key.eq(key);
    let claim = create!(IdempotencyKey {
        tenant_id: tenant.id,
        user_sub: sub.to_owned(),
        key: key.to_owned(),
        fingerprint: fingerprint.clone(),
    })
    .await;
    let claim = match claim {
        Ok(claim) => claim,
        Err(error) if db::is_unique_violation(&error) => {
            let Some(earlier) = IdempotencyKey::query().filter(held).first().await? else {
                return Ok(busy());
            };
            if earlier.fingerprint != fingerprint {
                return Ok(api_error(
                    409,
                    "idempotency_conflict",
                    "Idempotency-Key ini sudah dipakai untuk permintaan lain.",
                ));
            }
            match (earlier.status, &earlier.body) {
                (Some(status), Some(body)) => {
                    let answer = Answer {
                        status: status.try_into().unwrap_or(200),
                        body: body.0.clone(),
                    };
                    return Ok(respond(answer).with_header("idempotent-replayed", "true"));
                }
                // Whoever claimed it is still working, or stopped halfway long ago.
                _ if earlier.created_at > laravel::now().timestamp() - 10.minutes() => {
                    return Ok(busy());
                }
                _ => earlier,
            }
        }
        Err(error) => return Err(error),
    };

    let release = || IdempotencyKey::query().filter(IdempotencyKey::id.eq(claim.id)).delete();
    match work().await {
        Ok(answer) if answer.status >= 300 => {
            release().await?;

            Ok(respond(answer))
        }
        Ok(answer) => {
            let status = i32::from(answer.status);
            update!(IdempotencyKey::query().filter(IdempotencyKey::id.eq(claim.id)) {
                status: Some(status),
                body: Some(db::Json(answer.body.clone())),
            })
            .await?;

            Ok(respond(answer))
        }
        Err(error) => {
            release().await?;

            Err(error)
        }
    }
}

/// The answer of a write that was done.
pub fn done(status: u16, data: impl serde::Serialize) -> Answer {
    Answer {
        status,
        body: json!({ "data": data, "correlation_id": correlation_id() }),
    }
}

/// The whole of an API write: the key it has to carry, what it asks for (`asked` naming the call
/// and its fields, `content` any file), and the work done once for them.
pub async fn guarded(
    tenant: &Tenant,
    sub: &str,
    headers: &HeaderMap,
    asked: &str,
    content: &[u8],
    work: impl AsyncFnOnce() -> laravel::Result<Answer>,
) -> laravel::Result<Response> {
    let Some(key) = key_of(headers) else {
        return Ok(no_key());
    };

    once(tenant, sub, &key, fingerprint(asked, content), work).await
}

fn respond(answer: Answer) -> Response {
    Json(answer.body)
        .into_response()
        .with_status(answer.status)
        .with_header("cache-control", "no-store")
}

fn busy() -> Response {
    api_error(
        409,
        "request_in_progress",
        "Permintaan dengan Idempotency-Key ini masih diproses. Coba lagi sebentar.",
    )
}
