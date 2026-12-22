//! Keeping the trail: notes beside rows, how long each kind is kept, legal holds, and the report of
//! what is past its time. Nothing here removes a row of the trail: the report counts, and removing is
//! for the person who administers the database, by a written procedure. Each act and its entry in the
//! trail are one transaction, so that neither is kept without the other.

use serde_json::json;

use crate::domains::analytics::application::commands::{Correct, PlaceHold, ReleaseHold, SetRetention};
use crate::domains::analytics::application::ports::{Holders, Journal, Ports};
use crate::domains::analytics::domain::events::{AuditAction, AuditEntry};
use crate::domains::analytics::domain::governance::{
    self, AuditRefusal, Correction, Disposable, DisposableReport, Hold, NewCorrection, NewHold, Retention,
};
use crate::domains::analytics::domain::repositories::{AuditReader, GovernanceRepository};
use crate::domains::analytics::domain::taxonomy;
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, AuditRefusal>>;

async fn holds_permission(ports: &impl Ports, tenant: &Tenant, actor: &User, wanted: &str) -> laravel::Result<bool> {
    Ok(ports.holders().holding(tenant, wanted).await?.contains(&actor.sub))
}

/// Writes a note beside a row. The row is not touched.
pub async fn correct(ports: &impl Ports, tenant: &Tenant, actor: &User, command: Correct) -> Done<Correction> {
    if !holds_permission(ports, tenant, actor, permission::AUDIT_MANAGE).await? {
        return Ok(Err(AuditRefusal::NotAllowed));
    }
    let reason = match governance::reason(&command.reason) {
        Ok(reason) => reason,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        if ports.trail().find(scope, command.audit_event_id).await?.is_none() {
            return Ok(Err(AuditRefusal::NotFound));
        }
        let written = ports
            .governance()
            .add_correction(
                scope,
                NewCorrection {
                    audit_event_id: command.audit_event_id,
                    kind: command.kind,
                    reason: reason.clone(),
                    by_sub: actor.sub.clone(),
                },
            )
            .await?;
        let entry = AuditEntry {
            action: AuditAction::CorrectionRecorded,
            subject: format!("audit_event:{}", command.audit_event_id),
            meta: json!({ "audit_event_id": command.audit_event_id, "kind": command.kind.as_str() }),
        };
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(Ok(written))
    })
    .await
}

/// The rules of retention; those who watch the trail may read them.
pub async fn rules(ports: &impl Ports, tenant: &Tenant, actor: &User) -> Done<Vec<Retention>> {
    if !holds_permission(ports, tenant, actor, permission::AUDIT_VIEW).await? {
        return Ok(Err(AuditRefusal::NotAllowed));
    }

    Ok(Ok(ports.governance().rules(TenantScope::of(tenant)).await?))
}

/// How long the rows of a category are kept. The same again writes nothing.
pub async fn set_retention(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    command: SetRetention,
) -> Done<Retention> {
    if !holds_permission(ports, tenant, actor, permission::AUDIT_MANAGE).await? {
        return Ok(Err(AuditRefusal::NotAllowed));
    }
    let years = match governance::years(command.years) {
        Ok(years) => years,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        // Two first rules at once would both find none; the second waits and changes the first's.
        ports.governance().lock(scope).await?;
        let had = ports
            .governance()
            .rules(scope)
            .await?
            .into_iter()
            .find(|rule| rule.category == command.category);
        if let Some(rule) = had.as_ref().filter(|rule| rule.years == years) {
            return Ok(Ok(rule.clone()));
        }

        ports
            .governance()
            .save_rule(scope, command.category, years, &actor.sub)
            .await?;
        let entry = AuditEntry {
            action: AuditAction::RetentionSet,
            subject: format!("audit_retention:{}", command.category.as_str()),
            meta: json!({
                "category": command.category.as_str(),
                "years": years,
                "previous": had.as_ref().map(|rule| rule.years),
            }),
        };
        ports.journal().audit(tenant, actor, entry).await?;
        let kept = ports
            .governance()
            .rules(scope)
            .await?
            .into_iter()
            .find(|rule| rule.category == command.category)
            .ok_or_else(|| laravel::Error::msg("the rule that was just saved is not there"))?;

        Ok(Ok(kept))
    })
    .await
}

/// The legal holds, the newest first; the released ones too when asked for.
pub async fn holds(ports: &impl Ports, tenant: &Tenant, actor: &User, released: bool) -> Done<Vec<Hold>> {
    if !holds_permission(ports, tenant, actor, permission::AUDIT_VIEW).await? {
        return Ok(Err(AuditRefusal::NotAllowed));
    }

    Ok(Ok(ports.governance().holds(TenantScope::of(tenant), released).await?))
}

/// Keeps what the scope names out of the report of what could be disposed of.
pub async fn place_hold(ports: &impl Ports, tenant: &Tenant, actor: &User, command: PlaceHold) -> Done<Hold> {
    if !holds_permission(ports, tenant, actor, permission::AUDIT_MANAGE).await? {
        return Ok(Err(AuditRefusal::NotAllowed));
    }
    let reason = match governance::reason(&command.reason) {
        Ok(reason) => reason,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let held = match governance::scope(command.scope) {
        Ok(held) => held,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let scope = TenantScope::of(tenant);
    let kind = held.kind();

    laravel::db::transaction(async |_| {
        let placed = ports
            .governance()
            .add_hold(
                scope,
                NewHold {
                    scope: held.clone(),
                    reason: reason.clone(),
                    placed_by_sub: actor.sub.clone(),
                },
            )
            .await?;
        let entry = AuditEntry {
            action: AuditAction::LegalHoldPlaced,
            subject: format!("audit_hold:{}", placed.id),
            meta: json!({ "hold_id": placed.id, "scope": kind }),
        };
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(Ok(placed))
    })
    .await
}

/// Lets go of a hold, with the reason, once. The hold stays on record as released.
pub async fn release_hold(ports: &impl Ports, tenant: &Tenant, actor: &User, command: ReleaseHold) -> Done<Hold> {
    if !holds_permission(ports, tenant, actor, permission::AUDIT_MANAGE).await? {
        return Ok(Err(AuditRefusal::NotAllowed));
    }
    let reason = match governance::reason(&command.reason) {
        Ok(reason) => reason,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        let Some(held) = ports.governance().find_hold(scope, command.hold_id).await? else {
            return Ok(Err(AuditRefusal::NotFound));
        };
        if held.released.is_some() {
            return Ok(Err(AuditRefusal::AlreadyReleased));
        }
        let at = laravel::now().timestamp();
        // Two at once: the one that finds the hold still in force releases it, the other is told.
        if !ports
            .governance()
            .release_hold(scope, held.id, &actor.sub, &reason, at)
            .await?
        {
            return Ok(Err(AuditRefusal::AlreadyReleased));
        }
        let entry = AuditEntry {
            action: AuditAction::LegalHoldReleased,
            subject: format!("audit_hold:{}", held.id),
            meta: json!({ "hold_id": held.id, "scope": held.scope.kind() }),
        };
        ports.journal().audit(tenant, actor, entry).await?;
        let released = ports
            .governance()
            .find_hold(scope, held.id)
            .await?
            .ok_or_else(|| laravel::Error::msg("the hold that was just released is not there"))?;

        Ok(Ok(released))
    })
    .await
}

/// How many rows are past the time their kind is kept and held by nothing, per category and month.
/// A kind with no rule is never counted, and an action nobody classified has no kind. It counts; the
/// rows stay.
pub async fn disposable_report(ports: &impl Ports, tenant: &Tenant, actor: &User) -> Done<DisposableReport> {
    if !holds_permission(ports, tenant, actor, permission::AUDIT_VIEW).await? {
        return Ok(Err(AuditRefusal::NotAllowed));
    }
    let scope = TenantScope::of(tenant);
    let as_of = laravel::now().timestamp();
    let rules = ports.governance().rules(scope).await?;
    let mut months = Vec::new();
    for rule in &rules {
        let actions = taxonomy::actions_of(rule.category);
        let counted = ports
            .governance()
            .disposable(scope, &actions, rule.years, as_of)
            .await?;
        months.extend(counted.into_iter().map(|(month, count)| Disposable {
            category: rule.category,
            month,
            count,
        }));
    }
    let total = months.iter().map(|line| line.count).sum();

    Ok(Ok(DisposableReport {
        rules,
        months,
        total,
        as_of,
    }))
}
