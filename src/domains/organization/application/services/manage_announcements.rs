//! Writing, publishing and withdrawing what the company announces.

use std::collections::HashMap;

use laravel::db;
use laravel::time::Timestamp;
use serde_json::json;

use crate::domains::organization::application::ports::{Files, Journal, Notices, People, Ports};
use crate::domains::organization::domain::repositories::{
    AnnouncementRepository, PlaceRepository, StructureRepository,
};
use crate::domains::organization::domain::{
    ANNOUNCED, Announcement, AnnouncementRefusal, Attached, Audience, AuditAction, AuditEntry, NewAnnouncement,
    same_name,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

pub type Outcome = laravel::Result<Result<(), AnnouncementRefusal>>;

/// What is done with the file.
pub enum File {
    Keep,
    Remove,
    Replace { name: String, contents: Vec<u8> },
}

/// What HR sends.
pub struct Writing {
    pub content: NewAnnouncement,
    pub file: File,
    /// When a draft is to go out by itself. A published one has gone, and ignores it.
    pub publish_at: Option<Timestamp>,
}

/// One announcement as whoever keeps it sees it.
pub struct Managed {
    pub announcement: Announcement,
    /// How many it is meant for.
    pub audience_count: usize,
    /// Who opened the version in force, the first first.
    pub readers: Vec<(String, Timestamp)>,
    /// Votes for each option of the poll, if it has one.
    pub votes: Vec<u32>,
}

pub async fn overview(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Managed>> {
    let people = ports.people().all(scope).await?;
    let names: HashMap<u64, &str> = people.iter().map(|person| (person.id, person.name.as_str())).collect();
    let receipts = ports.announcements().receipts(scope).await?;
    let votes = ports.announcements().votes(scope).await?;

    Ok(ports
        .announcements()
        .all(scope)
        .await?
        .into_iter()
        .map(|announcement| Managed {
            audience_count: people
                .iter()
                .filter(|person| announcement.content.audience.includes(person))
                .count(),
            readers: receipts
                .iter()
                .filter(|one| one.announcement_id == announcement.id && one.version == announcement.version)
                .map(|one| {
                    let name = names.get(&one.employee_id).copied().unwrap_or_default();

                    (name.to_owned(), one.read_at)
                })
                .collect(),
            votes: announcement.content.poll.as_ref().map_or_else(Vec::new, |poll| {
                poll.count(
                    votes
                        .iter()
                        .filter(|vote| vote.announcement_id == announcement.id)
                        .map(|vote| vote.choice),
                )
            }),
            announcement,
        })
        .collect())
}

/// Adds a draft, or with an id changes one. A change to a published one is a new version, and those
/// it is meant for are told again.
pub async fn save(ports: &impl Ports, tenant: &Tenant, actor: &User, id: Option<u64>, writing: Writing) -> Outcome {
    let added = match &writing.file {
        File::Replace { name, contents } => Some(Attached {
            path: ports.files().keep(tenant, contents).await?,
            name: name.clone(),
        }),
        File::Keep | File::Remove => None,
    };
    let saved = write(ports, tenant, actor, id, &writing, added.as_ref()).await;
    // The row is what says a file is wanted, so one it never took on, or let go of, is removed.
    let unwanted = match &saved {
        Ok(Ok(dropped)) => dropped.clone(),
        _ => added.map(|attached| attached.path),
    };
    if let Some(path) = unwanted {
        ports.files().remove(&path).await?;
    }

    Ok(saved?.map(|_| ()))
}

/// The rows of [`save`]; says which file is no longer used.
async fn write(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: Option<u64>,
    writing: &Writing,
    added: Option<&Attached>,
) -> laravel::Result<Result<Option<String>, AnnouncementRefusal>> {
    let scope = TenantScope::of(tenant);
    let content = &writing.content;

    db::transaction(async |_| {
        ports.structure().lock(scope).await?;
        if let Some(refusal) = unknown_audience(ports, scope, &content.audience).await? {
            return Ok(Err(refusal));
        }
        let now = laravel::now().timestamp();
        let past = |at: Option<Timestamp>| at.is_some_and(|at| at <= now);
        let (kept, dropped) = match id {
            None => {
                if past(writing.publish_at) {
                    return Ok(Err(AnnouncementRefusal::PublishInPast));
                }
                let announcements = ports.announcements();
                let kept = announcements
                    .add(scope, content, added, writing.publish_at, &actor.sub)
                    .await?;

                (kept, None)
            }
            Some(id) => {
                let Some(before) = ports.announcements().find(scope, id).await? else {
                    return Ok(Err(AnnouncementRefusal::NotFound));
                };
                if before.withdrawn_at.is_some() {
                    return Ok(Err(AnnouncementRefusal::Withdrawn));
                }
                let published = before.published_at.is_some();
                if published && before.content.poll != content.poll {
                    return Ok(Err(AnnouncementRefusal::PollLocked));
                }
                let publish_at = match published {
                    true => before.publish_at,
                    false => writing.publish_at,
                };
                if publish_at != before.publish_at && past(publish_at) {
                    return Ok(Err(AnnouncementRefusal::PublishInPast));
                }
                let attachment = match &writing.file {
                    File::Keep => before.attachment.clone(),
                    File::Remove => None,
                    File::Replace { .. } => added.cloned(),
                };
                if before.content == *content && before.attachment == attachment && before.publish_at == publish_at {
                    return Ok(Ok(None));
                }
                let version = before.version + u32::from(published);
                ports
                    .announcements()
                    .change(scope, id, content, attachment.as_ref(), publish_at, version)
                    .await?;
                let dropped = before
                    .attachment
                    .as_ref()
                    .filter(|old| attachment.as_ref() != Some(*old))
                    .map(|old| old.path.clone());
                let after = Announcement {
                    content: content.clone(),
                    version,
                    attachment,
                    publish_at,
                    ..before.clone()
                };
                if after.is_live() {
                    ports.notices().settled(tenant, &before.notice_key()).await?;
                    tell(ports, tenant, Some(actor), &after).await?;
                }

                (after, dropped)
            }
        };
        record(ports, tenant, Some(actor), AuditAction::AnnouncementSaved, &kept).await?;

        Ok(Ok(dropped))
    })
    .await
}

/// Shows it to those it is meant for. Publishing what already is does nothing.
pub async fn publish(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> Outcome {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.structure().lock(scope).await?;
        let Some(found) = ports.announcements().find(scope, id).await? else {
            return Ok(Err(AnnouncementRefusal::NotFound));
        };
        if found.withdrawn_at.is_some() {
            return Ok(Err(AnnouncementRefusal::Withdrawn));
        }
        if found.published_at.is_none() {
            go_live(ports, tenant, Some(actor), &found).await?;
        }

        Ok(Ok(()))
    })
    .await
}

/// Publishes every scheduled one whose time has come, and says how many.
pub async fn publish_due(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.structure().lock(scope).await?;
        let now = laravel::now().timestamp();
        let due: Vec<Announcement> = ports
            .announcements()
            .all(scope)
            .await?
            .into_iter()
            .filter(|one| one.is_due(now))
            .collect();
        for one in &due {
            go_live(ports, tenant, None, one).await?;
        }

        Ok(due.len())
    })
    .await
}

/// Call it in the transaction that holds the structure's lock.
async fn go_live(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    found: &Announcement,
) -> laravel::Result<()> {
    let id = found.id;
    ports.announcements().publish(TenantScope::of(tenant), id).await?;
    tell(ports, tenant, actor, found).await?;
    record(ports, tenant, actor, AuditAction::AnnouncementPublished, found).await?;
    let payload = json!({ "id": id, "version": found.version, "audience": found.content.audience });

    ports
        .journal()
        .publish(tenant, actor, ANNOUNCED, &format!("announcement:{id}"), payload)
        .await
}

/// Takes it back from everyone. The record and its receipts stay.
pub async fn withdraw(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> Outcome {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.structure().lock(scope).await?;
        let Some(found) = ports.announcements().find(scope, id).await? else {
            return Ok(Err(AnnouncementRefusal::NotFound));
        };
        if found.withdrawn_at.is_some() {
            return Ok(Ok(()));
        }
        ports.announcements().withdraw(scope, id).await?;
        ports.notices().settled(tenant, &found.notice_key()).await?;
        record(ports, tenant, Some(actor), AuditAction::AnnouncementWithdrawn, &found).await?;

        Ok(Ok(()))
    })
    .await
}

async fn unknown_audience(
    ports: &impl Ports,
    scope: TenantScope,
    audience: &Audience,
) -> laravel::Result<Option<AnnouncementRefusal>> {
    Ok(match audience {
        Audience::Company => None,
        Audience::Branch { id } => {
            let branches = ports.places().branches().await?;
            (!branches.iter().any(|branch| branch.id == *id)).then_some(AnnouncementRefusal::UnknownBranch)
        }
        Audience::Department { name } => {
            let departments = ports.structure().departments(scope).await?;
            (!departments
                .iter()
                .any(|one| !one.archived && same_name(&one.name, name)))
            .then_some(AnnouncementRefusal::UnknownDepartment)
        }
    })
}

/// Rings the bell of everyone it is meant for who has an account, but for whoever wrote it.
async fn tell(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    announcement: &Announcement,
) -> laravel::Result<()> {
    let accounts: Vec<u64> = ports
        .people()
        .all(TenantScope::of(tenant))
        .await?
        .iter()
        .filter(|person| announcement.content.audience.includes(person))
        .filter_map(|person| person.user_id)
        .filter(|user_id| actor.is_none_or(|actor| *user_id != actor.id))
        .collect();
    let title = format!("Pengumuman: {}", announcement.content.title);

    ports
        .notices()
        .announce(tenant, &accounts, &announcement.notice_key(), &title)
        .await
}

async fn record(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    action: AuditAction,
    announcement: &Announcement,
) -> laravel::Result<()> {
    let entry = AuditEntry {
        action,
        subject: format!("announcement:{}", announcement.id),
        meta: json!({ "version": announcement.version, "audience": announcement.content.audience }),
    };

    ports.journal().audit(tenant, actor, entry).await
}
