//! What waits for each person inside the application, in the tenant's own database. Every function
//! works in the tenant in use.

pub mod deadlines;
mod email;
pub mod handlers;
mod record;
pub mod settings;
pub mod templates;

pub use email::{
    Failed, FailedDelivery, NotificationEmail, QueueState, Stats, discard_delivery, failed, failed_deliveries,
    failed_delivery, mail_configured, mailer_delivers, queue_state, retry, retry_delivery, send_waiting, stats,
};
pub use record::{Delivery, InAppNotification};

use laravel::db::Condition;
use laravel::model::{create, update};
use laravel::pagination::Paginator;

use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::Tenant;

pub struct Notice<'a> {
    /// What it is about: a person is told the same thing once.
    pub key: &'a str,
    pub title: &'a str,
    pub link: Option<&'a str>,
}

/// Leaves a notice for the person, unless they were already told.
pub async fn deliver(tenant: &Tenant, user_sub: &str, notice: &Notice<'_>) -> laravel::Result<()> {
    let told = InAppNotification::query()
        .filter(theirs(tenant, user_sub) & InAppNotification::key.eq(notice.key))
        .exists()
        .await?;
    if !told {
        let kept = create!(InAppNotification {
            tenant_id: tenant.id,
            user_sub: user_sub,
            key: notice.key,
            title: notice.title.chars().take(400).collect::<String>(),
            link: notice.link.map(str::to_owned),
        })
        .await?;
        // Whether it really goes is decided when it is about to.
        create!(Delivery {
            tenant_id: tenant.id,
            notification_id: kept.id,
            channel: "email",
            status: "queued",
            attempts: 0,
        })
        .await?;
    }

    Ok(())
}

/// Leaves the notice for everyone who holds the permission in the tenant, but for the accounts in
/// `except`.
pub async fn deliver_to_holders(
    tenant: &Tenant,
    permission: &str,
    except: &[u64],
    notice: &Notice<'_>,
) -> laravel::Result<()> {
    for holder in access::holders(tenant, permission).await? {
        if !except.contains(&holder.id) {
            deliver(tenant, &holder.sub, notice).await?;
        }
    }

    Ok(())
}

/// Who has a stake in a thing, and so is not asked to decide it.
pub struct Aside<'a> {
    pub sub: &'a str,
    pub account: Option<u64>,
}

impl Aside<'_> {
    pub fn holds(&self, user: &User) -> bool {
        user.sub == self.sub || Some(user.id) == self.account
    }
}

/// What is said instead, to whoever manages access, when nobody may act on a thing.
const STUCK: &str = "Belum ada yang bisa memutuskan, beri izin kepada orang lain. ";

/// Leaves the notice for those who hold the permission over the employee, but for those `aside`
/// picks out. With nobody left, whoever manages access is told that it is stuck, but never an
/// account in `unseen_by`.
pub async fn deliver_to_deciders(
    tenant: &Tenant,
    permission: &str,
    employee_id: u64,
    aside: impl Fn(&User) -> bool + Send + Sync,
    unseen_by: &[u64],
    notice: &Notice<'_>,
) -> laravel::Result<()> {
    let mut told = false;
    for holder in access::holders_over(tenant, permission, employee_id).await? {
        if !aside(&holder) {
            deliver(tenant, &holder.sub, notice).await?;
            told = true;
        }
    }
    if told {
        return Ok(());
    }

    deliver_stuck(tenant, unseen_by, notice).await
}

/// Tells whoever manages access, on the page where permissions are given, that nobody may act on
/// this. Accounts in `unseen_by` are not to learn of the thing at all.
pub async fn deliver_stuck(tenant: &Tenant, unseen_by: &[u64], notice: &Notice<'_>) -> laravel::Result<()> {
    let title = format!("{STUCK}{}", notice.title);
    let key = stuck_key(notice.key);
    let stuck = Notice {
        key: &key,
        title: &title,
        link: Some("/people"),
    };

    deliver_to_holders(tenant, permission::PERMISSIONS_MANAGE, unseen_by, &stuck).await
}

/// Marks what was told under this key, and what was said again about it, as read for everyone: there
/// is nothing left to do about it.
pub async fn settle(tenant: &Tenant, key: &str) -> laravel::Result<()> {
    for key in [key.to_owned(), format!("{key}:reminder"), format!("{key}:overdue")] {
        settle_said(tenant, &key).await?;
    }

    Ok(())
}

/// Marks what was told under this key, or under any key that begins with it and a colon, as read for
/// everyone. For a thing that is told of again under a new key each time it changes.
pub async fn settle_under(tenant: &Tenant, key: &str) -> laravel::Result<()> {
    let about = InAppNotification::key.eq(key) | InAppNotification::key.starts_with(format!("{key}:"));
    let waiting = InAppNotification::tenant_id.eq(tenant.id) & about & InAppNotification::read_at.is_null();
    update!(InAppNotification::query().filter(waiting) {
        read_at: Some(laravel::now().timestamp()),
    })
    .await?;

    Ok(())
}

/// Where it is said that nobody could decide a thing: apart from the asking itself, so that whoever
/// that reached is still asked once it is theirs to decide.
fn stuck_key(key: &str) -> String {
    format!("{key}:stuck")
}

/// Settles what was said under `key`, the asking and that it was stuck.
async fn settle_said(tenant: &Tenant, key: &str) -> laravel::Result<()> {
    settle_one(tenant, key).await?;
    settle_one(tenant, &stuck_key(key)).await
}

async fn settle_one(tenant: &Tenant, key: &str) -> laravel::Result<()> {
    let waiting = InAppNotification::tenant_id.eq(tenant.id)
        & InAppNotification::key.eq(key)
        & InAppNotification::read_at.is_null();
    update!(InAppNotification::query().filter(waiting) {
        read_at: Some(laravel::now().timestamp()),
    })
    .await?;

    Ok(())
}

/// Removes every notice whose key starts with `prefix`, with what was still to be sent of it: what
/// they named may no longer be kept.
pub async fn forget(tenant: &Tenant, prefix: &str) -> laravel::Result<()> {
    let about = InAppNotification::tenant_id.eq(tenant.id) & InAppNotification::key.starts_with(prefix);
    let ids: Vec<u64> = InAppNotification::query()
        .filter(about)
        .get()
        .await?
        .into_iter()
        .map(|notice| notice.id)
        .collect();
    if ids.is_empty() {
        return Ok(());
    }
    Delivery::query()
        .filter(Delivery::notification_id.is_in(ids.clone()))
        .delete()
        .await?;
    InAppNotification::query()
        .filter(InAppNotification::id.is_in(ids))
        .delete()
        .await?;

    Ok(())
}

/// Marks what this person was told under the key as read.
pub async fn seen(tenant: &Tenant, user_sub: &str, key: &str) -> laravel::Result<()> {
    let waiting = theirs(tenant, user_sub) & InAppNotification::key.eq(key) & InAppNotification::read_at.is_null();
    update!(InAppNotification::query().filter(waiting) {
        read_at: Some(laravel::now().timestamp()),
    })
    .await?;

    Ok(())
}

pub async fn unread(tenant: &Tenant, user_sub: &str) -> laravel::Result<u64> {
    InAppNotification::query()
        .filter(theirs(tenant, user_sub) & InAppNotification::read_at.is_null())
        .count()
        .await
}

/// The latest first.
pub async fn latest(
    tenant: &Tenant,
    user_sub: &str,
    per_page: u64,
    page: Option<u64>,
) -> laravel::Result<Paginator<InAppNotification>> {
    InAppNotification::query()
        .filter(theirs(tenant, user_sub))
        .order_by(InAppNotification::id.desc())
        .paginate(per_page)
        .page(page)
        .await
}

/// `false` when the person has no such notice.
pub async fn read(tenant: &Tenant, user_sub: &str, id: u64) -> laravel::Result<bool> {
    let one = theirs(tenant, user_sub) & InAppNotification::id.eq(id);
    let written = update!(InAppNotification::query().filter(one) {
        read_at: Some(laravel::now().timestamp()),
    })
    .await?;

    Ok(written > 0)
}

pub async fn read_all(tenant: &Tenant, user_sub: &str) -> laravel::Result<()> {
    let waiting = theirs(tenant, user_sub) & InAppNotification::read_at.is_null();
    update!(InAppNotification::query().filter(waiting) {
        read_at: Some(laravel::now().timestamp()),
    })
    .await?;

    Ok(())
}

/// The screen of the phone application that acts on a notice, when one does. What is finished
/// opens nothing.
pub fn opens(key: &str, link: Option<&str>) -> Option<&'static str> {
    // A decided change of profile is still worth opening: the reason for a refusal is there.
    if link == Some("/profile") {
        return Some("profile");
    }
    if key.ends_with(":done") || key.ends_with(":declined") {
        return None;
    }
    match link? {
        "/approvals" | "/attendance/approvals" => Some("approvals"),
        // A colleague is asked first; once they agree it waits for who approves.
        "/attendance/swaps" if key.ends_with(":agreed") => Some("approvals"),
        "/attendance/swaps" => Some("attendance"),
        "/announcements" => Some("announcements"),
        // A withdrawal of wages already earned: the person's own screen of the phone application. The
        // queue of finance (`/earned-wage/exceptions`) is for the web.
        link if link.starts_with("/earned-wage/withdrawals/") => Some("earned_wage"),
        _ => None,
    }
}

fn theirs(tenant: &Tenant, user_sub: &str) -> Condition {
    InAppNotification::tenant_id.eq(tenant.id) & InAppNotification::user_sub.eq(user_sub)
}

#[cfg(test)]
mod tests {
    mod api_tests;
    mod deadline_tests;
    mod email_tests;
    mod inbox_tests;
}
