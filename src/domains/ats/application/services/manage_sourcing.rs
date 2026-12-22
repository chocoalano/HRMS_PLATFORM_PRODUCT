//! Writing down where a requisition was published and what a source cost. Nothing is sent anywhere.

use laravel::db;
use laravel::time::civil::Date;
use serde_json::{Value, json};

use crate::domains::ats::application::commands::{Posting, Spending};
use crate::domains::ats::application::ports::{Journal, Ports};
use crate::domains::ats::domain::repositories::{RequisitionRepository, SourcingRepository};
use crate::domains::ats::domain::{
    AuditAction, AuditEntry, ChannelPost, NewChannelPost, NewSourceCost, SourcingRefusal, channel_link, channel_name,
    source_cost,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{self, Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, SourcingRefusal>>;

async fn audit(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    action: AuditAction,
    subject: String,
    meta: Value,
) -> laravel::Result<()> {
    let entry = AuditEntry { action, subject, meta };

    ports.journal().audit(tenant, Some(user), entry).await
}

/// The publications of one requisition, the newest first.
pub async fn posts(ports: &impl Ports, scope: TenantScope, requisition_id: u64) -> laravel::Result<Vec<ChannelPost>> {
    ports.sourcing().posts(scope, requisition_id).await
}

/// Writes down one publication. A form sent twice writes one.
pub async fn post(ports: &impl Ports, tenant: &Tenant, user: &User, requisition_id: u64, asked: Posting) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let (channel, link) = match (channel_name(&asked.channel), channel_link(asked.link.as_deref())) {
        (Ok(channel), Ok(link)) => (channel, link),
        (Err(refusal), _) | (_, Err(refusal)) => return Ok(Err(refusal)),
    };
    if asked.posted_on > tenancy::today() {
        return Ok(Err(SourcingRefusal::BadDate));
    }

    db::transaction(async |_| {
        ports.requisitions().lock(scope, requisition_id).await?;
        if ports.requisitions().find(scope, requisition_id).await?.is_none() {
            return Ok(Err(SourcingRefusal::Unknown));
        }
        let new = NewChannelPost {
            requisition_id,
            channel: channel.clone(),
            link: link.clone(),
            posted_on: asked.posted_on,
            created_by_sub: user.sub.clone(),
            client_key: asked.client_key.clone(),
        };
        let Some(id) = ports.sourcing().add_post(scope, new).await? else {
            return Ok(Ok(()));
        };
        let subject = format!("ats_requisition:{requisition_id}");
        let meta = json!({ "requisition_id": requisition_id, "post_id": id });
        audit(ports, tenant, user, AuditAction::ChannelPosted, subject, meta).await?;

        Ok(Ok(()))
    })
    .await
}

pub async fn remove_post(ports: &impl Ports, tenant: &Tenant, user: &User, requisition_id: u64, id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        if !ports.sourcing().remove_post(scope, requisition_id, id).await? {
            return Ok(Err(SourcingRefusal::Unknown));
        }
        let subject = format!("ats_requisition:{requisition_id}");
        let meta = json!({ "requisition_id": requisition_id, "post_id": id });
        audit(ports, tenant, user, AuditAction::ChannelPostRemoved, subject, meta).await?;

        Ok(Ok(()))
    })
    .await
}

/// Writes down what a source cost. A form sent twice writes it once.
pub async fn spend(ports: &impl Ports, tenant: &Tenant, user: &User, asked: Spending) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let spent_on: Date = asked.spent_on;
    let note = match source_cost(asked.amount, spent_on, &asked.note, tenancy::today()) {
        Ok(note) => note,
        Err(refusal) => return Ok(Err(refusal)),
    };

    db::transaction(async |_| {
        let new = NewSourceCost {
            source: asked.source,
            amount: asked.amount,
            spent_on,
            note: note.clone(),
            recorded_by_sub: user.sub.clone(),
            client_key: asked.client_key.clone(),
        };
        let Some(id) = ports.sourcing().add_cost(scope, new).await? else {
            return Ok(Ok(()));
        };
        let meta = json!({ "cost_id": id, "source": asked.source.as_str() });
        let subject = format!("ats_source_cost:{id}");
        audit(ports, tenant, user, AuditAction::SourceCostRecorded, subject, meta).await?;

        Ok(Ok(()))
    })
    .await
}

pub async fn remove_cost(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        if !ports.sourcing().remove_cost(scope, id).await? {
            return Ok(Err(SourcingRefusal::Unknown));
        }
        let subject = format!("ats_source_cost:{id}");
        let meta = json!({ "cost_id": id });
        audit(ports, tenant, user, AuditAction::SourceCostRemoved, subject, meta).await?;

        Ok(Ok(()))
    })
    .await
}
