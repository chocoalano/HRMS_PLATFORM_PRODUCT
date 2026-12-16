//! Where the accounting system listens, and whether it answers.

use serde_json::json;

use crate::domains::integrations::application::commands::EndpointCommand;
use crate::domains::integrations::application::ports::{Call, Journal, Ports, Receiver};
use crate::domains::integrations::domain::policies::{SECRET_MAX, SECRET_MIN, check_url, signature};
use crate::domains::integrations::domain::repositories::EndpointRepository;
use crate::domains::integrations::domain::{AuditAction, AuditEntry, Endpoint, IntegrationRefusal, Outcome};
use crate::shared::auth::User;
use crate::shared::events::correlation_id;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, IntegrationRefusal>>;

pub const PING: &str = "hrms.integrations.ping.v1";

pub async fn endpoint(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Option<Endpoint>> {
    ports.endpoints().endpoint(scope).await
}

/// Saves the address, whether it is in use, and a new secret when one is given. The secret is
/// sealed in the database and never leaves it again except to sign: not to a page, not to the audit
/// trail, which keeps the host alone.
pub async fn save(ports: &impl Ports, tenant: &Tenant, actor: &User, command: EndpointCommand) -> Done<Endpoint> {
    let url = match check_url(&command.url, ports.strict()) {
        Ok(url) => url,
        Err(refusal) => return Ok(Err(IntegrationRefusal::BadUrl(refusal))),
    };
    let secret = command
        .signing_secret
        .map(|secret| secret.trim().to_owned())
        .filter(|secret| !secret.is_empty());
    if secret
        .as_ref()
        .is_some_and(|secret| !(SECRET_MIN..=SECRET_MAX).contains(&secret.chars().count()))
    {
        return Ok(Err(IntegrationRefusal::WeakSecret));
    }
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        if secret.is_none() && ports.endpoints().endpoint(scope).await?.is_none() {
            return Ok(Err(IntegrationRefusal::WeakSecret));
        }
        let created = ports
            .endpoints()
            .save(scope, url.as_str(), secret.as_deref(), command.active)
            .await?;
        let entry = AuditEntry {
            action: AuditAction::EndpointSaved,
            subject: "integrations:accounting".to_owned(),
            meta: json!({
                "host": url.host_str(),
                "active": command.active,
                "secret_changed": secret.is_some(),
                "created": created,
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        let saved = ports.endpoints().endpoint(scope).await?;

        Ok(saved.ok_or(IntegrationRefusal::NoEndpoint))
    })
    .await
}

/// Sends a signed ping to the endpoint, active or not, and keeps how it went. Once, with no retry.
pub async fn test(ports: &impl Ports, tenant: &Tenant, actor: &User) -> Done<Outcome> {
    let scope = TenantScope::of(tenant);
    let Some(target) = ports.endpoints().target(scope, false).await? else {
        return Ok(Err(IntegrationRefusal::NoEndpoint));
    };
    let key = format!("ping:{}", laravel::str::uuid());
    let now = laravel::now().timestamp();
    let body = json!({
        "event_id": laravel::str::uuid().to_string(),
        "name": PING,
        "tenant_id": tenant.sso_tenant_id,
        "subject": "ping",
        "occurred_at": now.to_string(),
        "correlation_id": correlation_id(),
        "payload": {},
    })
    .to_string();
    let timestamp = now.as_second().to_string();
    let signed = signature(&target.secret, &timestamp, body.as_bytes());
    let correlation = correlation_id();
    let outcome = ports
        .receiver()
        .send(
            &target,
            &Call {
                event: PING,
                key: &key,
                body: &body,
                timestamp: &timestamp,
                signature: &signed,
                correlation_id: Some(&correlation),
            },
        )
        .await;

    laravel::db::transaction(async |_| {
        ports.endpoints().tested(scope, now, outcome.status()).await?;
        let entry = AuditEntry {
            action: AuditAction::EndpointTested,
            subject: "integrations:accounting".to_owned(),
            meta: json!({ "accepted": outcome.is_accepted(), "status": outcome.status() }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(())
    })
    .await?;

    Ok(Ok(outcome))
}
