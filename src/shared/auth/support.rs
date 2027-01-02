//! The orders the platform's support staff call with. An order is a token the platform signed for
//! one operation on one tenant: five minutes at most, and taken once. Nothing here is an access
//! token, and nothing a caller sends chooses the tenant, the operation or the parameters.

use std::fmt;

use laravel::axum::extract::FromRequestParts;
use laravel::axum::http::request::Parts;
use laravel::context;
use laravel::db;
use laravel::http::{Next, Request, Response, middleware};
use laravel::model::{create, model, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sso_sas::{Expect, SsoConfig, verify_signed};

use crate::shared::audit::{SUPPORT_CONTEXT, VIA};
use crate::shared::auth::User;
use crate::shared::errors::api_error;
use crate::shared::events::resume_correlation;
use crate::shared::tenancy::{self, Tenant};

/// The start of the permission an order carries for the one operation it names. It is no name of
/// `permission::ALL`: no role holds it and a person cannot be given it.
pub const OPERATE: &str = "support.operate";

const ORDER: Expect = Expect {
    typ: "support+jwt",
    longest_life_seconds: 300,
};
const LONGEST_SUB: usize = 100;
const LONGEST_NAME: usize = 120;
const LONGEST_TICKET: usize = 120;
const LONGEST_REASON: usize = 1_000;
const LONGEST_JTI: usize = 64;
const LONGEST_OPERATION: usize = 64;

/// One order that was taken, and how it ended. It is written before anything is done, so that an
/// order the business refused is as spent as one that worked.
#[model(table = "support_calls")]
pub struct SupportCallLog {
    pub id: u64,
    pub tenant_id: u64,
    pub jti: String,
    pub operation: String,
    pub actor_sub: String,
    pub ticket: String,
    /// The platform's row for the order, which is also how the two trails are read together.
    pub run_id: u64,
    /// The platform's id of the agreement of a second person the order carried, and who gave it.
    /// Both, or neither: the table holds them together, and holds an agreement once per tenant.
    pub approval_id: Option<u64>,
    pub approver_sub: Option<String>,
    pub status: CallStatus,
    pub http_status: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CallStatus {
    Started,
    Done,
    Refused,
    Failed,
}

impl CallStatus {
    fn of(http_status: u16) -> Self {
        match http_status {
            200..=299 => Self::Done,
            400..=499 => Self::Refused,
            _ => Self::Failed,
        }
    }
}

/// An order that was taken, as a handler receives it: who ordered what for which tenant. It exists
/// only behind [`verify_support_call`].
#[derive(Clone)]
pub struct SupportCall {
    pub tenant: Tenant,
    /// The account that stands for the operator in the audit trail. It is no member of the tenant.
    pub actor: User,
    pub operation: String,
    pub ticket: String,
    pub reason: String,
    /// The agreement of a second person, when the platform asked for one, and who gave it.
    pub approval: Option<u64>,
    pub approver: Option<String>,
    /// The platform's row for the order.
    pub run: u64,
    pub jti: String,
    pub params_sha256: String,
    /// What the platform signed. It is kept to pass on to the platform, and is never shown.
    pub token: String,
}

impl fmt::Debug for SupportCall {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SupportCall")
            .field("tenant", &self.tenant.sso_tenant_id)
            .field("actor", &self.actor.sub)
            .field("operation", &self.operation)
            .field("ticket", &self.ticket)
            .field("approval", &self.approval)
            .field("approver", &self.approver)
            .field("run", &self.run)
            .field("jti", &self.jti)
            .finish_non_exhaustive()
    }
}

impl SupportCall {
    /// What the order is allowed to do, by name.
    pub fn permission(&self) -> String {
        format!("{OPERATE}:{}", self.operation)
    }

    /// Whether the order was signed for this operation, and so may run it and no other.
    pub fn permits(&self, operation: &str) -> bool {
        self.operation == operation
    }

    /// Whether these are the parameters the platform signed for.
    pub fn params_match(&self, params: &Value) -> bool {
        params_sha256(params) == self.params_sha256
    }
}

impl<S: Send + Sync> FromRequestParts<S> for SupportCall {
    type Rejection = laravel::Error;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Self>()
            .cloned()
            .ok_or_else(|| laravel::abort_with(500, "`SupportCall` needs `verify_support_call` on the route"))
    }
}

/// The SHA-256 of the parameters as canonical JSON, in lower-case hexadecimal: keys in order, no
/// space anywhere. The platform works out the same before it signs.
pub fn params_sha256(params: &Value) -> String {
    let mut canonical = String::new();
    write_canonical(params, &mut canonical);

    Sha256::digest(canonical.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (position, key) in keys.into_iter().enumerate() {
                if position > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                write_canonical(&map[key], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (position, item) in items.iter().enumerate() {
                if position > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        scalar => out.push_str(&scalar.to_string()),
    }
}

/// Admits an order of the platform's support staff, and nothing else: the signature, the operation
/// of the route, the tenant of the body, the tenant's database and the one use of the order, in that
/// order. Every reason to doubt the signature is answered alike.
#[middleware]
pub async fn verify_support_call(mut request: Request, next: Next) -> laravel::Result<Response> {
    let Some(token) = request.bearer_token().map(str::to_owned) else {
        return Ok(invalid());
    };
    let config = laravel::config();
    let claims = match verify_signed(&token, config.section::<SsoConfig>(), &ORDER).await {
        Ok(Some(claims)) => claims,
        Ok(None) => return Ok(invalid()),
        Err(error) => {
            laravel::report(error);

            return Ok(api_error(
                503,
                "platform_unavailable",
                "Platform SSO belum bisa dihubungi. Coba lagi.",
            ));
        }
    };
    let Some(order) = Order::of(&claims) else {
        return Ok(invalid());
    };

    let named_by_the_route = request.path().rsplit('/').next().unwrap_or_default();
    if order.operation != named_by_the_route {
        return Ok(api_error(
            403,
            "operation_mismatch",
            "Perintah ini untuk operasi lain daripada yang dipanggil.",
        ));
    }
    request.load_input().await?;
    let body: Value = request.json().unwrap_or_default();
    let named_by_the_body = body["tenant"].as_str().map(str::to_ascii_lowercase);
    if named_by_the_body.as_deref() != Some(order.tenant.as_str()) {
        return Ok(api_error(
            403,
            "tenant_mismatch",
            "Perintah ini untuk tenant lain daripada yang disebut badan permintaan.",
        ));
    }
    let Some(tenant) = Tenant::first_where(Tenant::sso_tenant_id.eq(order.tenant.as_str())).await? else {
        return Ok(api_error(
            404,
            "tenant_unknown",
            &format!("Tenant ini belum dikenal {}.", laravel::config().app.name),
        ));
    };

    let local = tenant.clone();
    let served = tenancy::run(&tenant, async move || serve(order, token, local, request, next).await).await;

    match served {
        Err(error) if error.status().as_u16() == 503 && tenancy::is_busy(&error) => {
            Ok(api_error(503, "tenant_busy", tenancy::BUSY))
        }
        Err(error) if error.status().as_u16() == 503 => Ok(api_error(
            503,
            "tenant_not_ready",
            "Organisasi sedang disiapkan. Coba lagi sebentar.",
        )),
        answer => answer,
    }
}

/// Spends the order, finds who it stands for, and lets the handler run as them.
async fn serve(
    order: Order,
    token: String,
    tenant: Tenant,
    mut request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let spent = create!(SupportCallLog {
        tenant_id: tenant.id,
        jti: order.jti.clone(),
        operation: order.operation.clone(),
        actor_sub: order.sub.clone(),
        ticket: order.ticket.clone(),
        run_id: order.run,
        approval_id: order.approval,
        approver_sub: order.approver.clone(),
        status: CallStatus::Started,
    })
    .await;
    let log = match spent {
        Ok(log) => log,
        Err(error) if db::is_unique_violation(&error) => return why_not_spent(&order, tenant.id).await,
        Err(error) => return Err(error),
    };

    let response = match actor_of(&order).await? {
        Some(actor) => {
            let call = SupportCall {
                tenant,
                actor,
                operation: order.operation,
                ticket: order.ticket,
                reason: order.reason,
                approval: order.approval,
                approver: order.approver,
                run: order.run,
                jti: order.jti,
                params_sha256: order.params_sha256,
                token,
            };
            mark(&call);
            request.extensions_mut().insert(call);

            next.run(request).await
        }
        None => api_error(403, "actor_forbidden", "Akun dukungan ini tidak boleh dipakai."),
    };

    let http_status = response.status().as_u16();
    let finished = update!(SupportCallLog::query().filter(SupportCallLog::id.eq(log.id)) {
        status: CallStatus::of(http_status),
        http_status: Some(i32::from(http_status)),
    })
    .await;
    if let Err(error) = finished {
        laravel::report(error);
    }

    Ok(response)
}

/// Which of the two unique keys of the book an order ran into: its own `jti`, which means it was
/// read before, or the agreement it carries, which another order has used already.
async fn why_not_spent(order: &Order, tenant_id: u64) -> laravel::Result<Response> {
    let read_before = SupportCallLog::query()
        .filter(SupportCallLog::tenant_id.eq(tenant_id) & SupportCallLog::jti.eq(order.jti.as_str()))
        .exists()
        .await?;

    Ok(if read_before {
        api_error(409, "token_used", "Perintah ini sudah pernah dipakai.")
    } else {
        api_error(
            409,
            "approval_used",
            "Persetujuan untuk perintah ini sudah dipakai oleh perintah lain.",
        )
    })
}

/// What every entry of the audit trail written during this call says about it, and the id the
/// two trails share.
fn mark(call: &SupportCall) {
    context::add_hidden(
        SUPPORT_CONTEXT,
        json!({
            "via": VIA,
            "operation": call.operation,
            "ticket": call.ticket,
            "reason": call.reason,
            "approval": call.approval,
            "approver": call.approver,
            "run": call.run,
            "jti": call.jti,
        }),
    );
    resume_correlation(&format!("sup-{}", call.run));
}

/// The account standing for the operator, made on first sight and never changed after. It has no
/// password, no verified address, no place among the tenant's people and no link to an employee.
/// `None` when the account of this `sub` may not act.
async fn actor_of(order: &Order) -> laravel::Result<Option<User>> {
    let found = User::first_where(User::sub.eq(order.sub.as_str())).await?;
    let user = match found {
        Some(user) => user,
        None => {
            let made = create!(User {
                sub: order.sub.clone(),
                name: order.name.clone(),
                email: format!("support-{}@dukungan.invalid", order.sub),
                email_verified: false,
            })
            .await;
            match made {
                Ok(user) => user,
                // The same operator's other call got there first.
                Err(error) if db::is_unique_violation(&error) => User::first_where(User::sub.eq(order.sub.as_str()))
                    .await?
                    .ok_or(error)?,
                Err(error) => return Err(error),
            }
        }
    };

    Ok((!user.suspended && user.deleted_at.is_none()).then_some(user))
}

fn invalid() -> Response {
    api_error(
        401,
        "support_token_invalid",
        "Perintah dukungan tidak ada, tidak berlaku, atau bukan untuk aplikasi ini.",
    )
}

/// The claims of an order that the platform always writes. One that lacks any, or holds one of
/// another shape, is no order of the platform's.
struct Order {
    sub: String,
    name: String,
    tenant: String,
    operation: String,
    ticket: String,
    reason: String,
    params_sha256: String,
    approval: Option<u64>,
    /// Who gave the agreement: named when there is one, and only then.
    approver: Option<String>,
    run: u64,
    jti: String,
}

impl Order {
    fn of(claims: &Value) -> Option<Self> {
        let text = |name: &str, longest: usize| {
            claims[name]
                .as_str()
                .map(str::trim)
                .filter(|value| !value.is_empty() && value.chars().count() <= longest)
                .map(str::to_owned)
        };
        let plain = |value: &String| {
            value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
        };
        let hash = claims["params_sha256"]
            .as_str()
            .filter(|hash| hash.len() == 64 && hash.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')))?
            .to_owned();
        let approval = match claims.get("approval")? {
            Value::Null => None,
            other => Some(other.as_u64().filter(|id| *id > 0)?),
        };
        // An agreement names who gave it, and where there is none nobody is named. A claim that is
        // not there is as good as `null`, so that an order that needs no agreement does not depend on it.
        let approver = match (approval, claims.get("approver")) {
            (Some(_), _) => Some(text("approver", LONGEST_SUB).filter(plain)?),
            (None, None | Some(Value::Null)) => None,
            (None, Some(_)) => return None,
        };
        let sub = text("sub", LONGEST_SUB).filter(plain)?;
        // Whoever runs an order does not also agree to it: two people, or it is no agreement.
        if approver
            .as_deref()
            .is_some_and(|approver| approver.eq_ignore_ascii_case(&sub))
        {
            return None;
        }

        Some(Self {
            sub,
            name: text("name", LONGEST_NAME)?,
            tenant: text("tenant", 36)?.to_ascii_lowercase(),
            operation: text("operation", LONGEST_OPERATION).filter(|name| is_operation_name(name))?,
            ticket: text("ticket", LONGEST_TICKET)?,
            reason: text("reason", LONGEST_REASON)?,
            params_sha256: hash,
            approval,
            approver,
            run: claims["run"].as_u64().filter(|run| *run > 0)?,
            jti: text("jti", LONGEST_JTI).filter(plain)?,
        })
    }
}

/// `[a-z_]+(\.[a-z_]+)*`.
fn is_operation_name(name: &str) -> bool {
    name.split('.')
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_lowercase() || byte == b'_'))
}
