//! Sends what waits to be emailed. A delivery is a row beside its notice, so a failure is tried
//! again later and, when it keeps failing, waits for someone in HR.

use laravel::cache;
use laravel::console::{Console, command};
use laravel::mail::{self, Address, Mailable};
use laravel::model::update;
use laravel::schedule::{self, Schedule};
use laravel::time::ToSpan;
use serde::Serialize;

use super::record::{Delivery, InAppNotification};
use super::settings::{self, Company, kind_of};
use super::templates::{self, Template};
use crate::shared::auth::{User, access};
use crate::shared::tenancy::{self, Tenant, TenantScope};

/// Deliveries looked at for one tenant in one run.
const BATCH: u64 = 100;
/// Failures after which a delivery waits for HR.
const MAX_ATTEMPTS: i32 = 5;
/// The failures shown at once.
const SHOWN: u64 = 50;
pub const STATS_DAYS: i64 = 90;

#[derive(Clone, Mailable)]
#[mail(subject = "{subject}", view = "mail.notification")]
pub struct NotificationEmail {
    pub subject: String,
    /// What the company writes above the notice.
    pub intro: Option<String>,
    pub title: String,
    pub name: String,
    pub tenant: String,
    pub url: Option<String>,
    pub closing: Option<String>,
}

/// A delivery that was given up on, for whoever sends it again.
#[derive(Serialize)]
pub struct Failed {
    pub id: u64,
    pub name: String,
    pub title: String,
    pub error: Option<String>,
    pub attempts: i32,
}

/// What happened to the notices of the last [`STATS_DAYS`] days.
#[derive(Serialize)]
pub struct Stats {
    pub notices: u64,
    pub read: u64,
    pub queued: u64,
    pub sent: u64,
    pub failed: u64,
    pub suppressed: u64,
}

#[derive(Default)]
pub struct Sent {
    pub sent: u64,
    pub failed: u64,
}

enum Outcome {
    Sent,
    Held(&'static str),
    Failed,
}

/// Sends what waits in every tenant. One tenant that can't be reached doesn't stop the others.
pub async fn send_waiting() -> laravel::Result<Sent> {
    let mut total = Sent::default();
    for tenant in Tenant::query().order_by(Tenant::id.asc()).get().await? {
        // One sender at a time for a tenant, or two would send the same email.
        let turn = cache::lock(&format!("notification-email:{}", tenant.sso_tenant_id), 5.minutes())?
            .get(async || tenancy::run(&tenant, async || send_for(&tenant).await).await)
            .await;
        match turn {
            Ok(Some(sent)) => {
                total.sent += sent.sent;
                total.failed += sent.failed;
            }
            Ok(None) => {}
            Err(error) => tracing::warn!(tenant_id = %tenant.sso_tenant_id, "notices not emailed: {error}"),
        }
    }

    Ok(total)
}

async fn send_for(tenant: &Tenant) -> laravel::Result<Sent> {
    let now = laravel::now().timestamp();
    let due = Delivery::next_attempt_at.is_null() | Delivery::next_attempt_at.le(now);
    let waiting = Delivery::query()
        .filter(Delivery::tenant_id.eq(tenant.id) & Delivery::status.eq("queued") & due)
        .order_by(Delivery::id.asc())
        .limit(BATCH)
        .get()
        .await?;
    let company = settings::company(tenant).await?;
    let wording = templates::all(tenant).await?;
    let mut total = Sent::default();

    for delivery in waiting {
        let row = Delivery::query().filter(Delivery::id.eq(delivery.id));
        match send(tenant, &company, &wording, delivery.notification_id).await? {
            Outcome::Sent => {
                update!(row {
                    status: "sent".to_owned(),
                    sent_at: Some(now),
                    last_error: None
                })
                .await?;
                total.sent += 1;
            }
            Outcome::Held(reason) => {
                update!(row {
                    status: "suppressed".to_owned(),
                    last_error: Some(reason.to_owned())
                })
                .await?;
            }
            Outcome::Failed => {
                let attempts = delivery.attempts + 1;
                // One minute, then twice as long each time.
                let wait = 1_i64 << (attempts - 1).clamp(0, 6);
                let status = if attempts >= MAX_ATTEMPTS { "failed" } else { "queued" };
                update!(row {
                    status: status.to_owned(),
                    attempts: attempts,
                    next_attempt_at: Some(now + wait.minutes()),
                    last_error: Some("Penyedia email menolak atau tidak bisa dihubungi.".to_owned())
                })
                .await?;
                total.failed += 1;
            }
        }
    }

    Ok(total)
}

/// Decides when it is about to go, so that what changed since the notice still counts.
async fn send(
    tenant: &Tenant,
    company: &Company,
    wording: &[Template],
    notification_id: u64,
) -> laravel::Result<Outcome> {
    let notice = InAppNotification::find_or_fail(notification_id).await?;
    if notice.read_at.is_some() {
        return Ok(Outcome::Held("Sudah dibaca di aplikasi."));
    }
    let kind = kind_of(notice.link.as_deref());
    if !company.kinds.iter().any(|one| one == kind) {
        return Ok(Outcome::Held("Jenis ini tidak diemailkan."));
    }
    let user = User::first_where(User::sub.eq(notice.user_sub.as_str())).await?;
    let Some(user) = user.filter(|user| !user.email.is_empty()) else {
        return Ok(Outcome::Held("Akun tidak aktif atau tanpa email."));
    };
    let shut_out = access::shut_out(TenantScope::of(tenant), vec![user.id]).await?;
    if shut_out.contains(&user.id) {
        return Ok(Outcome::Held("Akun tidak aktif atau tanpa email."));
    }
    if !settings::wants_email(tenant, &notice.user_sub).await? {
        return Ok(Outcome::Held("Dimatikan oleh penerima."));
    }

    let template = wording.iter().find(|one| one.kind == kind);
    let fill = |words: &str| templates::filled(words, &notice.title, &user.name, &tenant.name);
    let subject = template
        .and_then(|one| one.subject.as_deref())
        .map_or_else(|| notice.title.clone(), fill);
    let email = NotificationEmail {
        subject: if template.is_some_and(|one| one.important) {
            format!("[Penting] {subject}")
        } else {
            subject
        },
        intro: template.and_then(|one| one.intro.as_deref()).map(fill),
        title: notice.title.clone(),
        name: user.name.clone(),
        tenant: tenant.name.clone(),
        url: notice.link.as_deref().map(laravel::url::to),
        closing: company.closing.clone(),
    };
    match mail::to(Address::new(&user.email).with_name(&user.name))
        .send(email)
        .await
    {
        Ok(_) => Ok(Outcome::Sent),
        Err(error) => {
            tracing::warn!(tenant_id = %tenant.sso_tenant_id, notification_id, "notice not emailed: {error}");

            Ok(Outcome::Failed)
        }
    }
}

/// The latest first.
pub async fn failed(tenant: &Tenant) -> laravel::Result<Vec<Failed>> {
    let given_up = Delivery::query()
        .filter(Delivery::tenant_id.eq(tenant.id) & Delivery::status.eq("failed"))
        .order_by(Delivery::id.desc())
        .limit(SHOWN)
        .get()
        .await?;
    let mut shown = Vec::with_capacity(given_up.len());
    for delivery in given_up {
        let notice = InAppNotification::find_or_fail(delivery.notification_id).await?;
        let user = User::first_where(User::sub.eq(notice.user_sub.as_str())).await?;
        shown.push(Failed {
            id: delivery.id,
            name: user.map(|user| user.name).unwrap_or_default(),
            title: notice.title,
            error: delivery.last_error,
            attempts: delivery.attempts,
        });
    }

    Ok(shown)
}

pub async fn stats(tenant: &Tenant) -> laravel::Result<Stats> {
    let from = laravel::now().timestamp().checked_sub((STATS_DAYS * 24).hours())?;
    let notices = InAppNotification::tenant_id.eq(tenant.id) & InAppNotification::created_at.ge(from);
    let deliveries = Delivery::tenant_id.eq(tenant.id) & Delivery::created_at.ge(from);
    let counted = async |status: &str| {
        Delivery::query()
            .filter(deliveries.clone() & Delivery::status.eq(status))
            .count()
            .await
    };

    Ok(Stats {
        notices: InAppNotification::query().filter(notices.clone()).count().await?,
        read: InAppNotification::query()
            .filter(notices & InAppNotification::read_at.is_not_null())
            .count()
            .await?,
        queued: counted("queued").await?,
        sent: counted("sent").await?,
        failed: counted("failed").await?,
        suppressed: counted("suppressed").await?,
    })
}

/// Puts one given up on back in line, or all of them. Says how many there were.
pub async fn retry(tenant: &Tenant, id: Option<u64>) -> laravel::Result<u64> {
    let mut given_up = Delivery::tenant_id.eq(tenant.id) & Delivery::status.eq("failed");
    if let Some(id) = id {
        given_up &= Delivery::id.eq(id);
    }

    update!(Delivery::query().filter(given_up) {
        status: "queued".to_owned(),
        attempts: 0,
        next_attempt_at: None,
        last_error: None,
    })
    .await
}

#[command("notifications:email")]
async fn email_now(console: &mut Console) -> laravel::Result<()> {
    let sent = send_waiting().await?;
    console.line(format!("{} email terkirim, {} gagal.", sent.sent, sent.failed));

    Ok(())
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("notifications:email").every_minute();
}
