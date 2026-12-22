//! The terms of earned wage access and its switch. Off until someone who may declares that the
//! company holds the licence and the agreement with the provider; the declaration is kept with who
//! made it and when, and the provider's secret is sealed and never read back to a page.

use serde_json::json;

use crate::domains::earned_wage::application::commands::PolicyCommand;
use crate::domains::earned_wage::application::ports::{Journal, Ports};
use crate::domains::earned_wage::domain::policies::check_policy;
use crate::domains::earned_wage::domain::repositories::{EarnedWageRepository, PolicySave};
use crate::domains::earned_wage::domain::{
    AuditAction, AuditEntry, DECLARATION, EarnedWageRefusal, Policy, ProviderKind,
};
use crate::domains::integrations::{check_url, secret_ok};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, EarnedWageRefusal>>;

pub async fn policy(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Policy> {
    ports.earned_wage().policy(scope).await
}

pub async fn save(ports: &impl Ports, tenant: &Tenant, actor: &User, command: PolicyCommand) -> Done<Policy> {
    let scope = TenantScope::of(tenant);
    let secret = command
        .secret
        .as_deref()
        .map(str::trim)
        .filter(|secret| !secret.is_empty())
        .map(str::to_owned);
    if secret.as_deref().is_some_and(|secret| !secret_ok(secret)) {
        return Ok(Err(EarnedWageRefusal::WeakSecret));
    }
    let url = command
        .provider_url
        .as_deref()
        .map(str::trim)
        .filter(|url| !url.is_empty());
    let url = match (command.provider, url) {
        (ProviderKind::HttpV1, None) => return Ok(Err(EarnedWageRefusal::NeedsUrl)),
        (_, None) => None,
        (_, Some(url)) => match check_url(url, ports.strict()) {
            Ok(url) => Some(url),
            Err(refusal) => return Ok(Err(EarnedWageRefusal::BadUrl(refusal))),
        },
    };

    laravel::db::transaction(async |_| {
        let held = ports.earned_wage().policy(scope).await?;
        if command.provider == ProviderKind::HttpV1 && secret.is_none() && !held.has_secret {
            return Ok(Err(EarnedWageRefusal::WeakSecret));
        }
        let mut next = Policy {
            enabled: command.enabled,
            provider: command.provider,
            provider_url: url.as_ref().map(|url| url.as_str().to_owned()),
            has_secret: held.has_secret || secret.is_some(),
            sandbox: command.sandbox,
            percent_cap: command.percent_cap,
            min_amount: command.min_amount,
            max_amount: command.max_amount,
            max_per_period: command.max_per_period,
            min_service_months: command.min_service_months,
            fee_kind: command.fee_kind,
            fee_value: command.fee_value,
            fee_bearer: command.fee_bearer,
            terms_text: command.terms_text.trim().to_owned(),
            terms_version: held.terms_version,
            declared_by_sub: held.declared_by_sub.clone(),
            declared_at: held.declared_at,
            declaration_version: held.declaration_version.clone(),
        };
        if let Err(refusal) = check_policy(&next) {
            return Ok(Err(refusal));
        }
        // The declaration is about the agreement with a provider, so another one needs it anew.
        let elsewhere = next.provider == ProviderKind::HttpV1
            && (held.provider != ProviderKind::HttpV1 || held.provider_url != next.provider_url);
        let declaring = next.enabled && (!held.enabled || elsewhere);
        if declaring && !command.declared {
            return Ok(Err(EarnedWageRefusal::NeedsDeclaration));
        }
        // Nobody can have agreed before it was first switched on, so what is set until then is not a
        // change of what was agreed to.
        let terms_changed = held.declared_at.is_some() && held.changes_terms(&next);
        if terms_changed {
            next.terms_version = held.terms_version + 1;
        }
        if declaring {
            next.declared_by_sub = Some(actor.sub.clone());
            next.declared_at = Some(laravel::now().timestamp());
            next.declaration_version = Some(DECLARATION.to_owned());
        }
        ports
            .earned_wage()
            .save_policy(
                scope,
                &PolicySave {
                    policy: next.clone(),
                    secret: secret.clone(),
                },
            )
            .await?;
        let entry = AuditEntry {
            action: AuditAction::PolicySaved,
            subject: "earned_wage:policy".to_owned(),
            meta: json!({
                "enabled": next.enabled,
                "provider": next.provider.as_str(),
                "host": url.as_ref().and_then(|url| url.host_str()),
                "secret_changed": secret.is_some(),
                "percent_cap": next.percent_cap,
                "min_amount": next.min_amount,
                "max_amount": next.max_amount,
                "max_per_period": next.max_per_period,
                "min_service_months": next.min_service_months,
                "fee_kind": next.fee_kind.as_str(),
                "fee_value": next.fee_value,
                "fee_bearer": next.fee_bearer.as_str(),
                "terms_version": next.terms_version,
                "terms_changed": terms_changed,
                "declared": declaring.then_some(DECLARATION),
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(next))
    })
    .await
}
