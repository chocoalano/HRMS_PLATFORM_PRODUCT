//! How long the other approval queues may wait: whoever decides is told again at half the time,
//! and once more when it has passed. Nothing is approved by silence here. Leave and overtime keep
//! their own rules. Every function works in the tenant in use.

use std::collections::HashMap;

use laravel::db;
use laravel::model::create;
use laravel::time::ToSpan;
use serde_json::json;

use super::record::ApprovalLimit;
use super::{InAppNotification, settle_said, stuck_key};
use crate::shared::audit;
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;

pub const QUEUES: [&str; 5] = ["correction", "swap", "profile_change", "employment", "reporting_line"];
/// Thirty days.
pub const MAX_HOURS: u16 = 720;

/// The hours each queue with a limit may wait.
pub async fn limits(tenant: &Tenant) -> laravel::Result<HashMap<String, u16>> {
    Ok(ApprovalLimit::query()
        .filter(ApprovalLimit::tenant_id.eq(tenant.id))
        .get()
        .await?
        .into_iter()
        .filter_map(|row| Some((row.queue, u16::try_from(row.hours).ok()?)))
        .collect())
}

/// Sets or lifts the limit of a queue, with who did it in the trail.
pub async fn save(tenant: &Tenant, actor: Option<&User>, queue: &str, hours: Option<u16>) -> laravel::Result<()> {
    db::transaction(async |_| {
        ApprovalLimit::query()
            .filter(ApprovalLimit::tenant_id.eq(tenant.id) & ApprovalLimit::queue.eq(queue))
            .delete()
            .await?;
        if let Some(hours) = hours {
            create!(ApprovalLimit {
                tenant_id: tenant.id,
                queue: queue,
                hours: i32::from(hours),
            })
            .await?;
        }

        audit::record(
            tenant,
            actor,
            "approvals.limit_saved",
            &format!("approval_limit:{queue}"),
            json!({ "hours": hours }),
        )
        .await
    })
    .await
}

/// Something to be said again, because a queue's time has partly or wholly gone.
pub struct Again {
    pub key: String,
    words: &'static str,
}

impl Again {
    /// What to say of what was first said as `title`.
    pub fn title(&self, title: &str) -> String {
        format!("{}: {title}", self.words)
    }
}

/// What the queue's time says about what was told under `key`: nothing yet, that half of it has
/// gone, or all of it. The time runs from when it was first told. Whoever may decide now is for
/// the queue's owner to work out.
pub async fn due(tenant: &Tenant, queue: &str, key: &str) -> laravel::Result<Option<Again>> {
    let Some(&hours) = limits(tenant).await?.get(queue) else {
        return Ok(None);
    };
    let first = InAppNotification::query()
        .filter(InAppNotification::tenant_id.eq(tenant.id))
        // The time runs while nobody can decide, too.
        .filter(InAppNotification::key.is_in(vec![key.to_owned(), stuck_key(key)]))
        .order_by(InAppNotification::id.asc())
        .first()
        .await?;
    let Some(since) = first.map(|one| one.created_at) else {
        return Ok(None);
    };
    let now = laravel::now().timestamp();
    let minutes = i64::from(hours) * 60;
    let (stage, words) = if now >= since.checked_add(minutes.minutes())? {
        settle_said(tenant, &format!("{key}:reminder")).await?;
        ("overdue", "Lewat batas waktu")
    } else if now >= since.checked_add((minutes / 2).minutes())? {
        ("reminder", "Pengingat")
    } else {
        return Ok(None);
    };

    Ok(Some(Again {
        key: format!("{key}:{stage}"),
        words,
    }))
}
