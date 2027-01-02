//! Sends what waits to be emailed. A delivery is a row beside its notice, so a failure is tried
//! again later and, when it keeps failing, waits for someone in HR.

use laravel::cache;
use laravel::config::Section;
use laravel::console::{Console, command};
use laravel::db;
use laravel::mail::{self, Address, Mailable};
use laravel::model::update;
use laravel::schedule::{self, Schedule};
use laravel::time::{Timestamp, ToSpan};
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
/// How long a delivery being sent is left alone by any other run.
const TAKEN_FOR_MINUTES: i64 = 5;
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
    /// What the link opens, as `APP_NAME` names it.
    pub app_name: String,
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

/// A delivery that was given up on, told without the notice's words or whom it is for.
#[derive(Debug)]
pub struct FailedDelivery {
    pub id: u64,
    pub notification_id: u64,
    pub channel: String,
    /// The kind of notice.
    pub kind: &'static str,
    pub error: Option<String>,
    pub attempts: i32,
    pub failed_at: Timestamp,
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
    let waits = |at| Delivery::next_attempt_at.is_null() | Delivery::next_attempt_at.le(at);
    let waiting = Delivery::query()
        .filter(Delivery::tenant_id.eq(tenant.id) & Delivery::status.eq("queued") & waits(now))
        .order_by(Delivery::id.asc())
        .limit(BATCH)
        .get()
        .await?;
    let company = settings::company(tenant).await?;
    let wording = templates::all(tenant).await?;
    let mut total = Sent::default();

    for delivery in waiting {
        let row = Delivery::query().filter(Delivery::id.eq(delivery.id));
        // A batch can outlast the lock, and the run after it then reads the same rows. Each is
        // taken just before it goes, so that only one of the two sends it.
        let at = laravel::now().timestamp();
        let still_waiting = Delivery::id.eq(delivery.id) & Delivery::status.eq("queued") & waits(at);
        let taken = update!(Delivery::query().filter(still_waiting) {
            next_attempt_at: Some(at + TAKEN_FOR_MINUTES.minutes())
        })
        .await?;
        if taken == 0 {
            continue;
        }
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
        app_name: laravel::config().app.name.clone(),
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

fn given_up(tenant: &Tenant) -> db::Condition {
    Delivery::tenant_id.eq(tenant.id) & Delivery::status.eq("failed")
}

/// The deliveries given up on, the latest first.
pub async fn failed_deliveries(tenant: &Tenant, limit: u64) -> laravel::Result<Vec<FailedDelivery>> {
    let rows = Delivery::query()
        .filter(given_up(tenant))
        // Nothing writes to a delivery after it is given up on: that was when it failed.
        .order_by(Delivery::updated_at.desc())
        .order_by(Delivery::id.desc())
        .limit(limit)
        .get()
        .await?;

    told(rows).await
}

/// One of them.
pub async fn failed_delivery(tenant: &Tenant, id: u64) -> laravel::Result<Option<FailedDelivery>> {
    let rows = Delivery::query()
        .filter(given_up(tenant) & Delivery::id.eq(id))
        .get()
        .await?;

    Ok(told(rows).await?.pop())
}

async fn told(rows: Vec<Delivery>) -> laravel::Result<Vec<FailedDelivery>> {
    let ids: Vec<u64> = rows.iter().map(|row| row.notification_id).collect();
    let notices = InAppNotification::query()
        .filter(InAppNotification::id.is_in(ids))
        .get()
        .await?;

    Ok(rows
        .into_iter()
        .map(|row| {
            let notice = notices.iter().find(|notice| notice.id == row.notification_id);

            FailedDelivery {
                id: row.id,
                notification_id: row.notification_id,
                channel: row.channel,
                kind: kind_of(notice.and_then(|notice| notice.link.as_deref())),
                error: row.last_error,
                attempts: row.attempts,
                failed_at: row.updated_at,
            }
        })
        .collect())
}

/// Puts one back in line. `false` when it is not one of them.
pub async fn retry_delivery(tenant: &Tenant, id: u64) -> laravel::Result<bool> {
    Ok(retry(tenant, Some(id)).await? > 0)
}

/// Sets one aside for good: it is marked, and not sent again. `false` when it is not one of them.
pub async fn discard_delivery(tenant: &Tenant, id: u64) -> laravel::Result<bool> {
    let written = update!(Delivery::query().filter(given_up(tenant) & Delivery::id.eq(id)) {
        status: "discarded".to_owned(),
    })
    .await?;

    Ok(written > 0)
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

/// Which mailer the application sends with. Left at `log`, nothing leaves the application.
#[derive(Clone, Section)]
struct Mailer {
    #[env("MAIL_MAILER", default = "log")]
    name: String,
}

/// Whether a mailer named so delivers anywhere: `log` and `array` only keep what they are given.
pub fn mailer_delivers(name: &str) -> bool {
    !matches!(name.trim().to_ascii_lowercase().as_str(), "" | "log" | "array")
}

/// Whether the application is set up to deliver email.
pub fn mail_configured() -> bool {
    mailer_delivers(&laravel::config().section::<Mailer>().name)
}

/// How the email deliveries stand: what waits, and what happened in a window. Only counts and times.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueueState {
    /// When the oldest delivery that waits was made.
    pub oldest_waiting_at: Option<Timestamp>,
    /// Sent since the window began.
    pub sent: u64,
    /// Given up on, or failed and waiting for another try, since the window began.
    pub failed: u64,
    pub last_sent_at: Option<Timestamp>,
}

/// The state of the tenant's email deliveries, with the window beginning at `since`.
pub async fn queue_state(tenant: &Tenant, since: Timestamp) -> laravel::Result<QueueState> {
    let mine = Delivery::tenant_id.eq(tenant.id) & Delivery::channel.eq("email");
    let oldest = Delivery::query()
        .filter(mine.clone() & Delivery::status.eq("queued"))
        .order_by(Delivery::created_at.asc())
        .first()
        .await?;
    let sent = Delivery::query()
        .filter(mine.clone() & Delivery::status.eq("sent") & Delivery::sent_at.ge(since))
        .count()
        .await?;
    // A delivery that failed and waits for its next try is `queued` with attempts counted.
    let tried_in_vain = (Delivery::status.eq("failed") | (Delivery::status.eq("queued") & Delivery::attempts.gt(0)))
        & Delivery::updated_at.ge(since);
    let failed = Delivery::query().filter(mine.clone() & tried_in_vain).count().await?;
    let last = Delivery::query()
        .filter(mine & Delivery::status.eq("sent"))
        .order_by(Delivery::sent_at.desc())
        .first()
        .await?;

    Ok(QueueState {
        oldest_waiting_at: oldest.map(|delivery| delivery.created_at),
        sent,
        failed,
        last_sent_at: last.and_then(|delivery| delivery.sent_at),
    })
}
