//! Where a tenant's events go: registering a receiver, changing it, switching it off and on, and
//! rotating the secret that signs for it. Only someone who manages integrations over the whole
//! company does any of it. A secret is taken in and never given back: not to a page, not to the
//! audit trail, which keeps the host of the address alone.

use serde_json::json;
use url::Url;

use crate::domains::integrations::application::commands::{SubscriptionChange, SubscriptionDraft};
use crate::domains::integrations::application::ports::{Bell, Journal, Operators, Variables, WebhookPorts};
use crate::domains::integrations::domain::patterns::{EVERYTHING, coverage, tidy};
use crate::domains::integrations::domain::policies::check_url;
use crate::domains::integrations::domain::repositories::SubscriptionRepository;
use crate::domains::integrations::domain::secret_ref::{SecretRef, tenant_prefix};
use crate::domains::integrations::domain::subscription::{MAX_SUBSCRIPTIONS, NAME_MAX, NewSubscription, Subscription};
use crate::domains::integrations::domain::{AuditAction, AuditEntry, SubscriptionRefusal};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, SubscriptionRefusal>>;

pub async fn list(ports: &impl WebhookPorts, tenant: &Tenant, actor: &User) -> Done<Vec<Subscription>> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(SubscriptionRefusal::NotAllowed));
    }

    Ok(Ok(ports.subscriptions().list(TenantScope::of(tenant)).await?))
}

pub async fn create(
    ports: &impl WebhookPorts,
    tenant: &Tenant,
    actor: &User,
    draft: SubscriptionDraft,
) -> Done<Subscription> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(SubscriptionRefusal::NotAllowed));
    }
    let asked = SubscriptionChange {
        name: draft.name,
        url: draft.url,
        patterns: draft.patterns,
        everything: draft.everything,
    };
    let checked = check(ports, &asked).and_then(|checked| Ok((checked, secret(ports, tenant, &draft.secret)?)));
    let (checked, secret) = match checked {
        Ok(passed) => passed,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let scope = TenantScope::of(tenant);
    let new = NewSubscription {
        name: checked.name,
        url: checked.url.to_string(),
        patterns: checked.patterns,
        secret,
        created_by_sub: actor.sub.clone(),
    };

    laravel::db::transaction(async |_| {
        if ports.subscriptions().count(scope).await? >= MAX_SUBSCRIPTIONS {
            return Ok(Err(SubscriptionRefusal::TooMany));
        }
        let id = ports.subscriptions().add(scope, &new).await?;

        saved(ports, tenant, actor, id, true).await
    })
    .await
}

pub async fn update(
    ports: &impl WebhookPorts,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    change: SubscriptionChange,
) -> Done<Subscription> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(SubscriptionRefusal::NotAllowed));
    }
    let checked = match check(ports, &change) {
        Ok(checked) => checked,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        if ports.subscriptions().find(scope, id).await?.is_none() {
            return Ok(Err(SubscriptionRefusal::UnknownSubscription));
        }
        ports
            .subscriptions()
            .change(scope, id, &checked.name, checked.url.as_str(), &checked.patterns)
            .await?;

        saved(ports, tenant, actor, id, false).await
    })
    .await
}

/// Switched off, nothing is sent and what happens is not for it; what already waits is held until it
/// is switched on again.
pub async fn set_active(
    ports: &impl WebhookPorts,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    active: bool,
) -> Done<Subscription> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(SubscriptionRefusal::NotAllowed));
    }
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        let Some(current) = ports.subscriptions().find(scope, id).await? else {
            return Ok(Err(SubscriptionRefusal::UnknownSubscription));
        };
        if current.active == active {
            return Ok(Ok(current));
        }
        ports.subscriptions().switch(scope, id, active).await?;
        let action = if active {
            AuditAction::SubscriptionActivated
        } else {
            AuditAction::SubscriptionDeactivated
        };
        let entry = AuditEntry {
            action,
            subject: subject(id),
            meta: json!({ "subscription": id }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        let changed = ports.subscriptions().find(scope, id).await?;

        Ok(changed.ok_or(SubscriptionRefusal::UnknownSubscription))
    })
    .await
}

/// Signs with a new secret from now; the old one signs beside it for a day.
pub async fn rotate_secret(
    ports: &impl WebhookPorts,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    input: String,
) -> Done<Subscription> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(SubscriptionRefusal::NotAllowed));
    }
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        let Some(current) = ports.subscriptions().find(scope, id).await? else {
            return Ok(Err(SubscriptionRefusal::UnknownSubscription));
        };
        let new = match secret(ports, tenant, &input) {
            Ok(new) => new,
            Err(refusal) => return Ok(Err(refusal)),
        };
        ports
            .subscriptions()
            .rotate(scope, id, &new, laravel::now().timestamp())
            .await?;
        let entry = AuditEntry {
            action: AuditAction::SubscriptionSecretRotated,
            subject: subject(id),
            meta: json!({
                "previous_kind": current.secret_kind,
                "ref_kind": new.kind(),
                "subscription": id,
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        // A reference that had to be replaced is, now: what was said of it is done with.
        if let Err(error) = ports.bell().settle(tenant, &stale_key(id)).await {
            laravel::report(error);
        }
        let changed = ports.subscriptions().find(scope, id).await?;

        Ok(changed.ok_or(SubscriptionRefusal::UnknownSubscription))
    })
    .await
}

/// What the bell says of a subscription whose reference no longer fits the tenant's prefix.
pub fn stale_key(id: u64) -> String {
    format!("webhook:{id}:secret")
}

struct Checked {
    name: String,
    url: Url,
    patterns: Vec<String>,
}

fn check(ports: &impl WebhookPorts, asked: &SubscriptionChange) -> Result<Checked, SubscriptionRefusal> {
    let name = asked.name.trim();
    if name.is_empty() || name.chars().count() > NAME_MAX {
        return Err(SubscriptionRefusal::BadName);
    }
    let url = check_url(&asked.url, ports.strict()).map_err(SubscriptionRefusal::BadUrl)?;
    let patterns = tidy(&asked.patterns).ok_or(SubscriptionRefusal::BadPattern)?;
    if !asked.everything && patterns.iter().any(|pattern| pattern == EVERYTHING) {
        return Err(SubscriptionRefusal::UnconfirmedEverything);
    }

    Ok(Checked {
        name: name.to_owned(),
        url,
        patterns,
    })
}

/// A reference that can sign now: a variable has to be the tenant's own, and there, and long enough.
fn secret(ports: &impl WebhookPorts, tenant: &Tenant, input: &str) -> Result<SecretRef, SubscriptionRefusal> {
    let prefix = tenant_prefix(&tenant.sso_tenant_id);
    let secret = SecretRef::parse(input, &prefix).map_err(SubscriptionRefusal::BadSecret)?;
    secret
        .resolve(&prefix, |name| ports.variables().variable(name))
        .map_err(SubscriptionRefusal::BadSecret)?;

    Ok(secret)
}

fn subject(id: u64) -> String {
    format!("webhook_subscription:{id}")
}

async fn saved(ports: &impl WebhookPorts, tenant: &Tenant, actor: &User, id: u64, created: bool) -> Done<Subscription> {
    let Some(kept) = ports.subscriptions().find(TenantScope::of(tenant), id).await? else {
        return Ok(Err(SubscriptionRefusal::UnknownSubscription));
    };
    let host = Url::parse(&kept.url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned));
    let entry = AuditEntry {
        action: AuditAction::SubscriptionSaved,
        subject: subject(id),
        meta: json!({
            "active": kept.active,
            "classes": coverage(&kept.patterns).classes,
            "created": created,
            "host": host,
            "patterns": kept.patterns,
            "ref_kind": kept.secret_kind,
            "subscription": id,
        }),
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;

    Ok(Ok(kept))
}
