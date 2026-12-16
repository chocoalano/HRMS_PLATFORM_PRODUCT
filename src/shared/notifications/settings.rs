//! What is emailed: the kinds a company chose and its closing text, and each person's own switch.
//! Every function works in the tenant in use.

use laravel::db;
use laravel::model::{create, update};
use serde_json::json;

use super::record::{NotificationPreference, NotificationSetting};
use crate::shared::audit;
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;

pub const KINDS: [&str; 5] = ["approvals", "decisions", "announcements", "attendance", "other"];
const USUAL: [&str; 3] = ["approvals", "decisions", "announcements"];

pub struct Company {
    pub kinds: Vec<String>,
    pub closing: Option<String>,
}

/// Which kind a notice is, by where it leads.
pub fn kind_of(link: Option<&str>) -> &'static str {
    match link.unwrap_or_default() {
        // `/employees` itself is where a turn nobody may answer is sent.
        "/approvals" | "/attendance/approvals" | "/employment-approvals" | "/profile-changes" | "/people"
        // Where a turn nobody could answer used to be sent.
        | "/employees" => "approvals",
        "/dashboard" | "/profile" | "/employment-approvals#decided" => "decisions",
        "/announcements" => "announcements",
        link if link.starts_with("/attendance") => "attendance",
        _ => "other",
    }
}

pub async fn company(tenant: &Tenant) -> laravel::Result<Company> {
    let kept = NotificationSetting::query()
        .filter(NotificationSetting::tenant_id.eq(tenant.id))
        .first()
        .await?;

    Ok(match kept {
        Some(row) => Company {
            kinds: serde_json::from_str(&row.email_kinds)?,
            closing: row.closing,
        },
        None => Company {
            kinds: USUAL.map(str::to_owned).to_vec(),
            closing: None,
        },
    })
}

/// Keeps the company's choice, with who made it in the trail.
pub async fn save_company(tenant: &Tenant, actor: &User, chosen: &Company) -> laravel::Result<()> {
    db::transaction(async |_| {
        write_company(tenant, chosen).await?;
        audit::record(
            tenant,
            Some(actor),
            "notifications.settings_changed",
            "notification_settings",
            json!({ "kinds": chosen.kinds }),
        )
        .await
    })
    .await
}

async fn write_company(tenant: &Tenant, chosen: &Company) -> laravel::Result<()> {
    let kinds = serde_json::to_string(&chosen.kinds)?;
    let theirs = NotificationSetting::tenant_id.eq(tenant.id);
    if NotificationSetting::query().filter(theirs.clone()).exists().await? {
        update!(NotificationSetting::query().filter(theirs) {
            email_kinds: kinds,
            closing: chosen.closing.clone(),
        })
        .await?;
    } else {
        create!(NotificationSetting {
            tenant_id: tenant.id,
            email_kinds: kinds,
            closing: chosen.closing.clone(),
        })
        .await?;
    }

    Ok(())
}

pub async fn wants_email(tenant: &Tenant, user_sub: &str) -> laravel::Result<bool> {
    let kept = NotificationPreference::query()
        .filter(NotificationPreference::tenant_id.eq(tenant.id) & NotificationPreference::user_sub.eq(user_sub))
        .first()
        .await?;

    Ok(kept.is_none_or(|row| row.email))
}

pub async fn choose_email(tenant: &Tenant, user_sub: &str, email: bool) -> laravel::Result<()> {
    let theirs = NotificationPreference::tenant_id.eq(tenant.id) & NotificationPreference::user_sub.eq(user_sub);
    if NotificationPreference::query().filter(theirs.clone()).exists().await? {
        update!(NotificationPreference::query().filter(theirs) {
            email: email,
        })
        .await?;
    } else {
        create!(NotificationPreference {
            tenant_id: tenant.id,
            user_sub: user_sub,
            email: email,
        })
        .await?;
    }

    Ok(())
}
