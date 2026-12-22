//! The queue of what failed: the outbox, the subscribers, the accounting system, what was sent in,
//! and the emails of notices, in one list. A person who manages integrations over the whole company
//! looks at an item with its body masked, sends it again as it was, or sets it aside with a reason.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use serde_json::json;

use crate::domains::integrations::application::ports::{DeadLetterPorts, Journal, Operators};
use crate::domains::integrations::domain::{
    AuditAction, AuditEntry, BULK_MAX, DeadLetter, DeadLetterRefusal, LIST_MAX, Masked, REASON_MAX, Source,
};
use crate::shared::auth::User;
use crate::shared::events::Discard;
use crate::shared::tenancy::Tenant;

type Done<T> = laravel::Result<Result<T, DeadLetterRefusal>>;

/// What became of each item of a call that sent several again.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Bulk {
    pub resent: Vec<u64>,
    pub refused: Vec<(u64, DeadLetterRefusal)>,
}

/// What waits, of one source or of all, the latest failure first.
pub async fn list(
    ports: &impl DeadLetterPorts,
    tenant: &Tenant,
    actor: &User,
    source: Option<Source>,
) -> Done<Vec<DeadLetter>> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(DeadLetterRefusal::NotAllowed));
    }
    let mut letters = Vec::new();
    for one in Source::ALL
        .into_iter()
        .filter(|one| source.is_none_or(|only| only == *one))
    {
        letters.extend(ports.dead_letters(one).failed(tenant, LIST_MAX).await?);
    }
    letters.sort_by_key(|letter| Reverse((letter.failed_at, letter.id)));
    letters.truncate(LIST_MAX as usize);

    Ok(Ok(letters))
}

pub async fn show(
    ports: &impl DeadLetterPorts,
    tenant: &Tenant,
    actor: &User,
    source: Source,
    id: u64,
) -> Done<(DeadLetter, Masked)> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(DeadLetterRefusal::NotAllowed));
    }
    let found = ports.dead_letters(source).find(tenant, id).await?;

    Ok(found.ok_or(DeadLetterRefusal::NotFailed))
}

/// Sends one again, with the body and the event id it had and its tries counted anew.
pub async fn resend(ports: &impl DeadLetterPorts, tenant: &Tenant, actor: &User, source: Source, id: u64) -> Done<()> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(DeadLetterRefusal::NotAllowed));
    }

    send_again(ports, tenant, actor, source, id).await
}

/// Sets one aside for good. It is marked, never deleted.
pub async fn discard(
    ports: &impl DeadLetterPorts,
    tenant: &Tenant,
    actor: &User,
    source: Source,
    id: u64,
    reason: &str,
) -> Done<()> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(DeadLetterRefusal::NotAllowed));
    }
    let reason = reason.trim();
    if reason.is_empty() {
        return Ok(Err(DeadLetterRefusal::NoReason));
    }
    if reason.chars().count() > REASON_MAX {
        return Ok(Err(DeadLetterRefusal::ReasonTooLong));
    }
    let by = Discard {
        reason: reason.to_owned(),
        actor_sub: actor.sub.clone(),
    };

    laravel::db::transaction(async |_| {
        let Some(letter) = ports.dead_letters(source).discard(tenant, id, &by).await? else {
            return Ok(Err(DeadLetterRefusal::NotFailed));
        };
        let entry = entry(AuditAction::DeadLetterDiscarded, &letter);
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Sends several of one source again, each on its own.
pub async fn resend_many(
    ports: &impl DeadLetterPorts,
    tenant: &Tenant,
    actor: &User,
    source: Source,
    ids: &[u64],
) -> Done<Bulk> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(DeadLetterRefusal::NotAllowed));
    }
    if ids.len() > BULK_MAX {
        return Ok(Err(DeadLetterRefusal::TooMany));
    }
    let mut done = Bulk::default();
    let mut asked = BTreeSet::new();
    for &id in ids {
        if !asked.insert(id) {
            continue;
        }
        match send_again(ports, tenant, actor, source, id).await? {
            Ok(()) => done.resent.push(id),
            Err(refusal) => done.refused.push((id, refusal)),
        }
    }

    Ok(Ok(done))
}

/// For a person already found to be allowed.
async fn send_again(ports: &impl DeadLetterPorts, tenant: &Tenant, actor: &User, source: Source, id: u64) -> Done<()> {
    laravel::db::transaction(async |_| {
        let queue = ports.dead_letters(source);
        let Some((letter, _)) = queue.find(tenant, id).await? else {
            return Ok(Err(DeadLetterRefusal::NotFailed));
        };
        if let Err(refusal) = queue.resend(tenant, actor, id).await? {
            return Ok(Err(refusal));
        }
        // The subscribers' and the accounting system's own use cases have written it down already.
        if !matches!(source, Source::Webhook | Source::Accounting) {
            let entry = entry(AuditAction::DeadLetterResent, &letter);
            ports.journal().audit(tenant, Some(actor), entry).await?;
        }

        Ok(Ok(()))
    })
    .await
}

/// The reason for setting an item aside stays beside the item, not in the trail.
fn entry(action: AuditAction, letter: &DeadLetter) -> AuditEntry {
    AuditEntry {
        action,
        subject: format!("{}:{}", letter.source.object(), letter.id),
        meta: json!({
            "event": letter.event,
            "item": letter.id,
            "reference": letter.reference,
            "source": letter.source.as_str(),
        }),
    }
}
