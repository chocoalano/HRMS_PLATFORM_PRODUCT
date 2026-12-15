//! How long the other approval queues may wait: whoever was told is told again at half the time,
//! and once more when it has passed. Nothing is approved by silence here. Leave and overtime keep
//! their own rules. Every function works in the tenant in use.

use std::collections::HashMap;

use laravel::db;
use laravel::model::create;
use laravel::time::ToSpan;
use serde_json::json;

use super::record::ApprovalLimit;
use super::{InAppNotification, Notice, deliver, settle_one};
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

/// Tells those who were told under `key` again, when the queue's time for it says so. The time runs
/// from when they were first told.
pub async fn chase(tenant: &Tenant, queue: &str, key: &str) -> laravel::Result<()> {
    let Some(&hours) = limits(tenant).await?.get(queue) else {
        return Ok(());
    };
    let told = InAppNotification::query()
        .filter(InAppNotification::tenant_id.eq(tenant.id) & InAppNotification::key.eq(key))
        .order_by(InAppNotification::id.asc())
        .get()
        .await?;
    let Some(since) = told.iter().map(|one| one.created_at).min() else {
        return Ok(());
    };
    let now = laravel::now().timestamp();
    let minutes = i64::from(hours) * 60;
    let (stage, words) = if now >= since.checked_add(minutes.minutes())? {
        settle_one(tenant, &format!("{key}:reminder")).await?;
        ("overdue", "Lewat batas waktu")
    } else if now >= since.checked_add((minutes / 2).minutes())? {
        ("reminder", "Pengingat")
    } else {
        return Ok(());
    };
    for one in &told {
        let notice = Notice {
            key: &format!("{key}:{stage}"),
            title: &format!("{words}: {}", one.title),
            link: one.link.as_deref(),
        };
        deliver(tenant, &one.user_sub, &notice).await?;
    }

    Ok(())
}
