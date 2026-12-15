//! What a person was announced to, and keeping that they opened it.

use laravel::db;

use crate::domains::organization::application::ports::{Files, Notices, Ports};
use crate::domains::organization::application::services::manage_delegations;
use crate::domains::organization::domain::repositories::{AnnouncementRepository, StructureRepository};
use crate::domains::organization::domain::{Announcement, AnnouncementRefusal, Person};
use crate::shared::tenancy::{Tenant, TenantScope};

pub struct Mine {
    pub announcement: Announcement,
    /// Whether they opened the version in force.
    pub read: bool,
    /// Their answer to the poll.
    pub choice: Option<usize>,
    /// Votes for each option, once they have answered.
    pub results: Option<Vec<u32>>,
}

/// What is shown to this person, the latest first.
pub async fn mine(ports: &impl Ports, scope: TenantScope, person: &Person) -> laravel::Result<Vec<Mine>> {
    let receipts = ports.announcements().receipts(scope).await?;
    let votes = ports.announcements().votes(scope).await?;

    Ok(ports
        .announcements()
        .all(scope)
        .await?
        .into_iter()
        .filter(|one| one.is_live() && one.content.audience.includes(person))
        .map(|announcement| {
            let theirs = votes.iter().filter(|vote| vote.announcement_id == announcement.id);
            let choice = theirs
                .clone()
                .find(|vote| vote.employee_id == person.id)
                .map(|vote| vote.choice);
            let results = match (&announcement.content.poll, choice) {
                (Some(poll), Some(_)) => Some(poll.count(theirs.map(|vote| vote.choice))),
                _ => None,
            };

            Mine {
                read: receipts.iter().any(|one| {
                    one.announcement_id == announcement.id
                        && one.employee_id == person.id
                        && one.version == announcement.version
                }),
                choice,
                results,
                announcement,
            }
        })
        .collect())
}

/// Keeps the person's answer to the poll, in place of any before it.
pub async fn vote(
    ports: &impl Ports,
    tenant: &Tenant,
    user_id: u64,
    id: u64,
    choice: usize,
) -> laravel::Result<Result<(), AnnouncementRefusal>> {
    let scope = TenantScope::of(tenant);
    let Some(person) = manage_delegations::person_of(ports, scope, user_id).await? else {
        return Ok(Err(AnnouncementRefusal::NotFound));
    };

    db::transaction(async |_| {
        ports.structure().lock(scope).await?;
        let found = ports.announcements().find(scope, id).await?;
        let shown = found.filter(|one| one.is_live() && one.content.audience.includes(&person));
        let Some(poll) = shown.and_then(|one| one.content.poll) else {
            return Ok(Err(AnnouncementRefusal::NotFound));
        };
        if choice >= poll.options.len() {
            return Ok(Err(AnnouncementRefusal::UnknownOption));
        }
        ports.announcements().record_vote(scope, id, person.id, choice).await?;

        Ok(Ok(()))
    })
    .await
}

/// The attached file and its name. Whoever keeps announcements may read any; others only what is
/// shown to them.
pub async fn attachment(
    ports: &impl Ports,
    tenant: &Tenant,
    user_id: u64,
    id: u64,
    keeper: bool,
) -> laravel::Result<Option<(String, Vec<u8>)>> {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.announcements().find(scope, id).await? else {
        return Ok(None);
    };
    if !keeper {
        let Some(person) = manage_delegations::person_of(ports, scope, user_id).await? else {
            return Ok(None);
        };
        if !(found.is_live() && found.content.audience.includes(&person)) {
            return Ok(None);
        }
    }
    let Some(attached) = found.attachment else {
        return Ok(None);
    };

    Ok(Some((attached.name, ports.files().read(&attached.path).await?)))
}

/// Keeps that the person opened the version in force. What is not shown to them is not found.
pub async fn mark_read(
    ports: &impl Ports,
    tenant: &Tenant,
    user_id: u64,
    id: u64,
) -> laravel::Result<Result<(), AnnouncementRefusal>> {
    let scope = TenantScope::of(tenant);
    let Some(person) = manage_delegations::person_of(ports, scope, user_id).await? else {
        return Ok(Err(AnnouncementRefusal::NotFound));
    };

    db::transaction(async |_| {
        let found = ports.announcements().find(scope, id).await?;
        let Some(found) = found.filter(|one| one.is_live() && one.content.audience.includes(&person)) else {
            return Ok(Err(AnnouncementRefusal::NotFound));
        };
        ports
            .announcements()
            .record_read(scope, id, person.id, found.version)
            .await?;
        ports.notices().seen(tenant, user_id, &found.notice_key()).await?;

        Ok(Ok(()))
    })
    .await
}
