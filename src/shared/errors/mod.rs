//! Application errors and how they are answered. Pages use the framework's own; the API has one
//! shape for its refusals.

use laravel::axum::body::to_bytes;
use laravel::http::{Next, Request, Response, middleware};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::shared::events::correlation_id;

/// A refusal as the API answers it: a code to act on, words to read, and the id to quote when
/// asking about it.
pub fn api_error(status: u16, code: &str, message: &str) -> Response {
    Json(json!({
        "error": { "code": code, "message": message },
        "correlation_id": correlation_id(),
    }))
    .into_response()
    .with_status(status)
    .with_header("cache-control", "no-store")
}

/// What the API answers to a read.
pub fn api_data(data: impl serde::Serialize) -> Response {
    Json(json!({ "data": data, "correlation_id": correlation_id() }))
        .into_response()
        .with_header("cache-control", "no-store")
}

/// Puts every refusal of an API route into the one shape, whoever raised it: the framework's
/// validation, a permission check, a missing row or the rate limit.
#[middleware]
pub async fn api_errors(request: Request, next: Next) -> Response {
    let response = next.run(request).await;
    let status = response.status().as_u16();
    if status < 400 {
        return response;
    }

    let mut parts = response.into_http().into_parts();
    let bytes = to_bytes(parts.1, 1024 * 1024).await.unwrap_or_default();
    let body: Value = serde_json::from_slice(&bytes).unwrap_or_default();
    // Already in the shape.
    if body["error"]["code"].is_string() {
        parts.0.headers.remove("content-length");
        let response = laravel::axum::http::Response::from_parts(parts.0, laravel::axum::body::Body::from(bytes));

        return Response::from_http(response);
    }

    let code = match status {
        401 => "unauthenticated",
        403 => "forbidden",
        404 => "not_found",
        409 => "conflict",
        410 => "gone",
        422 => "validation_failed",
        429 => "rate_limited",
        503 => "unavailable",
        400..500 => "bad_request",
        _ => "server_error",
    };
    let message = match status {
        403 => "Anda tidak punya izin untuk ini.",
        404 => "Data tidak ditemukan.",
        429 => "Terlalu banyak permintaan. Coba lagi sebentar.",
        500.. => "Terjadi kesalahan di server.",
        _ => body["message"].as_str().unwrap_or("Permintaan ditolak."),
    };
    let mut refusal = if body["errors"].is_object() {
        with_fields(status, code, message, &body["errors"])
    } else {
        api_error(status, code, message)
    };
    if let Some(wait) = parts.0.headers.get("retry-after") {
        refusal.headers_mut().insert("retry-after", wait.clone());
    }

    refusal
}

/// A refusal that says which fields are wrong.
pub fn with_fields(status: u16, code: &str, message: &str, fields: &Value) -> Response {
    Json(json!({
        "error": { "code": code, "message": message, "fields": fields },
        "correlation_id": correlation_id(),
    }))
    .into_response()
    .with_status(status)
    .with_header("cache-control", "no-store")
}
