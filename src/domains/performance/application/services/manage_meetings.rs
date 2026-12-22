//! 1-on-1 meetings. Only the two a meeting was made with ever see it, whoever their manager is
//! later and whatever HR may do elsewhere; the manager's private note is shown to its writer alone.

use std::collections::HashMap;

use laravel::db;
use laravel::str;
use serde_json::json;

use super::manage_participants::people;
use crate::domains::organization::{Person, ReportingLine, manage_reporting, manager_on};
use crate::domains::performance::application::ports::{Journal, Ports, Team};
use crate::domains::performance::domain::repositories::MeetingRepository;
use crate::domains::performance::domain::{
    ActionItem, AuditAction, AuditEntry, MEETING_SCHEDULED, Meeting, MeetingContent, MeetingRefusal, MeetingStatus,
    NewMeeting, Side, policies,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, MeetingRefusal>>;

pub const MEETINGS_LINK: &str = "/performance/one-on-ones";

pub(super) fn link(meeting_id: u64) -> String {
    format!("{MEETINGS_LINK}/{meeting_id}")
}

/// Someone a new meeting may be made with, and which of the two the person asking would be.
pub struct Counterpart {
    pub person: Person,
    pub side: Side,
}

/// The person's manager of today and those who report to them today, among those working here with
/// an account.
fn counterparts_among(people: &HashMap<u64, Person>, lines: &[ReportingLine], me: u64) -> Vec<Counterpart> {
    let today = tenancy::today();
    let reachable = |person: &&Person| person.here() && person.user_id.is_some();
    let mut found: Vec<Counterpart> = people
        .values()
        .filter(reachable)
        .filter(|person| person.id != me && manager_on(lines, person.id, today) == Some(me))
        .map(|person| Counterpart {
            person: person.clone(),
            side: Side::Manager,
        })
        .collect();
    if let Some(manager) = manager_on(lines, me, today)
        .filter(|manager| *manager != me)
        .and_then(|manager| people.get(&manager))
        .filter(reachable)
        && !found.iter().any(|one| one.person.id == manager.id)
    {
        found.push(Counterpart {
            person: manager.clone(),
            side: Side::Report,
        });
    }
    found.sort_by(|left, right| {
        left.person
            .name
            .cmp(&right.person.name)
            .then(left.person.id.cmp(&right.person.id))
    });

    found
}

pub async fn counterparts(ports: &impl Ports, scope: TenantScope, me: u64) -> laravel::Result<Vec<Counterpart>> {
    let lines = manage_reporting::lines(ports.organization(), scope).await?;
    let people = people(ports, scope).await?;

    Ok(counterparts_among(&people, &lines, me))
}

/// Whether the meeting's report still answers to its manager, with both working here.
pub(super) async fn paired(ports: &impl Ports, scope: TenantScope, meeting: &Meeting) -> laravel::Result<bool> {
    let lines = manage_reporting::lines(ports.organization(), scope).await?;
    let people = people(ports, scope).await?;
    let here = |id: u64| people.get(&id).is_some_and(Person::here);

    Ok(
        manager_on(&lines, meeting.report_employee_id, tenancy::today()) == Some(meeting.manager_employee_id)
            && here(meeting.manager_employee_id)
            && here(meeting.report_employee_id),
    )
}

/// The meeting and which of its two this is. Anyone else is told there is none.
pub(super) async fn take_part(
    ports: &impl Ports,
    scope: TenantScope,
    actor: &User,
    me: u64,
    meeting_id: u64,
) -> laravel::Result<Option<(Meeting, Side)>> {
    let Some(meeting) = ports.meetings().find(scope, meeting_id).await? else {
        return Ok(None);
    };
    let side = meeting.side_of(&actor.sub, me);

    Ok(side.map(|side| (meeting, side)))
}

/// One meeting in the list of one of its two.
pub struct Listed {
    pub meeting: Meeting,
    pub side: Side,
    pub items: Vec<ActionItem>,
}

/// The meetings the person holds or held, the newest day first.
pub async fn mine(ports: &impl Ports, scope: TenantScope, actor: &User, me: u64) -> laravel::Result<Vec<Listed>> {
    let meetings: Vec<(Meeting, Side)> = ports
        .meetings()
        .of_person(scope, me)
        .await?
        .into_iter()
        .filter_map(|meeting| meeting.side_of(&actor.sub, me).map(|side| (meeting, side)))
        .collect();
    let ids: Vec<u64> = meetings.iter().map(|(meeting, _)| meeting.id).collect();
    let items = ports.meetings().action_items(scope, &ids).await?;

    Ok(meetings
        .into_iter()
        .map(|(meeting, side)| Listed {
            items: items
                .iter()
                .filter(|item| item.meeting_id == meeting.id)
                .cloned()
                .collect(),
            meeting,
            side,
        })
        .collect())
}

/// What one of the two sees of a meeting.
pub struct Opened {
    pub meeting: Meeting,
    pub side: Side,
    /// Whether the two are still manager and report, so that more may be written.
    pub paired: bool,
    /// The person's own private note. Always `None` for the report.
    pub private_note: Option<String>,
    pub items: Vec<ActionItem>,
}

pub async fn open(ports: &impl Ports, scope: TenantScope, actor: &User, me: u64, meeting_id: u64) -> Done<Opened> {
    let Some((meeting, side)) = take_part(ports, scope, actor, me, meeting_id).await? else {
        return Ok(Err(MeetingRefusal::Unknown));
    };
    let private_note = match side {
        Side::Manager => ports.meetings().private_note(scope, meeting.id, &actor.sub).await?,
        Side::Report => None,
    };

    Ok(Ok(Opened {
        paired: paired(ports, scope, &meeting).await?,
        items: ports.meetings().action_items(scope, &[meeting.id]).await?,
        meeting,
        side,
        private_note,
    }))
}

/// Who to tell of something one of the two did: the other one's account, and the actor's name.
async fn other(
    ports: &impl Ports,
    scope: TenantScope,
    meeting: &Meeting,
    side: Side,
) -> laravel::Result<(Option<u64>, String)> {
    let people = people(ports, scope).await?;
    let account = people
        .get(&meeting.counterpart(side))
        .filter(|person| person.here())
        .and_then(|person| person.user_id);
    let name = people
        .get(&meeting.employee(side))
        .map(|person| person.name.clone())
        .unwrap_or_default();

    Ok((account, name))
}

/// What every notice about the meeting is kept under.
fn notices_key(meeting_id: u64) -> String {
    format!("performance:meeting:{meeting_id}")
}

/// A key of its own for one telling: a meeting that goes back to how it was is told again.
fn telling_key(meeting_id: u64) -> String {
    format!("{}:{}", notices_key(meeting_id), str::uuid())
}

async fn tell_of_day(
    ports: &impl Ports,
    tenant: &Tenant,
    meeting: &Meeting,
    side: Side,
    did: &str,
) -> laravel::Result<()> {
    let (Some(account), name) = other(ports, TenantScope::of(tenant), meeting, side).await? else {
        return Ok(());
    };
    let day = policies::spoken_day(meeting.content.scheduled_on);
    let title = format!("{name} {did} 1-on-1 pada {day}");
    ports.team().settle_under(tenant, &notices_key(meeting.id)).await?;

    ports
        .team()
        .notify(
            tenant,
            account,
            &telling_key(meeting.id),
            &title,
            Some(&link(meeting.id)),
        )
        .await
}

async fn record(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    action: AuditAction,
    meeting_id: u64,
) -> laravel::Result<()> {
    // Nothing of what was written, only that something was.
    let entry = AuditEntry {
        action,
        subject: format!("performance_meeting:{meeting_id}"),
        meta: json!({ "meeting_id": meeting_id }),
    };

    ports.journal().audit(tenant, Some(actor), entry).await
}

/// A new meeting. `client_key` is what the form was opened with.
pub struct Scheduling {
    pub with_employee_id: u64,
    pub content: MeetingContent,
    pub client_key: Option<String>,
}

/// Makes a meeting with the person's manager or with one who reports to them.
pub async fn schedule(ports: &impl Ports, tenant: &Tenant, actor: &User, me: u64, asked: Scheduling) -> Done<u64> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.meetings().lock(scope, &actor.sub).await?;
        if let Some(key) = &asked.client_key
            && let Some(id) = ports.meetings().by_client_key(scope, &actor.sub, key).await?
        {
            return Ok(Ok(id));
        }
        if let Err(refusal) = policies::validate_meeting(&asked.content) {
            return Ok(Err(refusal));
        }
        let Some(found) = counterparts(ports, scope, me)
            .await?
            .into_iter()
            .find(|one| one.person.id == asked.with_employee_id)
        else {
            return Ok(Err(MeetingRefusal::NotYourPair));
        };
        let Some(theirs) = found.person.user_id else {
            return Ok(Err(MeetingRefusal::NotYourPair));
        };
        let Some(their_sub) = ports.team().account_sub(theirs).await? else {
            return Ok(Err(MeetingRefusal::NotYourPair));
        };
        let new = match found.side {
            Side::Manager => NewMeeting {
                manager_employee_id: me,
                report_employee_id: found.person.id,
                manager_sub: actor.sub.clone(),
                report_sub: their_sub,
                content: asked.content.clone(),
                created_by_sub: actor.sub.clone(),
                client_key: asked.client_key.clone(),
            },
            Side::Report => NewMeeting {
                manager_employee_id: found.person.id,
                report_employee_id: me,
                manager_sub: their_sub,
                report_sub: actor.sub.clone(),
                content: asked.content.clone(),
                created_by_sub: actor.sub.clone(),
                client_key: asked.client_key.clone(),
            },
        };
        let id = ports.meetings().add(scope, new).await?;
        record(ports, tenant, actor, AuditAction::MeetingScheduled, id).await?;
        ports
            .journal()
            .publish(
                tenant,
                Some(actor),
                MEETING_SCHEDULED,
                &format!("performance_meeting:{id}"),
                json!({ "meeting_id": id }),
            )
            .await?;
        if let Some(meeting) = ports.meetings().find(scope, id).await? {
            tell_of_day(ports, tenant, &meeting, found.side, "menjadwalkan").await?;
        }

        Ok(Ok(id))
    })
    .await
}

/// Rewrites the day, the agenda and the shared notes, if nobody wrote since `revision`.
pub async fn write(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    me: u64,
    meeting_id: u64,
    revision: u32,
    content: MeetingContent,
) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        let Some((mut meeting, side)) = take_part(ports, scope, actor, me, meeting_id).await? else {
            return Ok(Err(MeetingRefusal::Unknown));
        };
        if meeting.status == MeetingStatus::Cancelled {
            return Ok(Err(MeetingRefusal::Cancelled));
        }
        if !paired(ports, scope, &meeting).await? {
            return Ok(Err(MeetingRefusal::Unpaired));
        }
        if let Err(refusal) = policies::validate_meeting(&content) {
            return Ok(Err(refusal));
        }
        if meeting.content == content {
            return Ok(Ok(()));
        }
        let moved = meeting.content.scheduled_on != content.scheduled_on
            || meeting.content.scheduled_time != content.scheduled_time;
        if !ports.meetings().update(scope, meeting.id, revision, &content).await? {
            return Ok(Err(MeetingRefusal::Stale));
        }
        record(ports, tenant, actor, AuditAction::MeetingUpdated, meeting.id).await?;
        if moved {
            meeting.content = content.clone();
            tell_of_day(ports, tenant, &meeting, side, "memindahkan").await?;
        }

        Ok(Ok(()))
    })
    .await
}

/// Marks the meeting held, cancelled, or planned again.
pub async fn set_status(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    me: u64,
    meeting_id: u64,
    status: MeetingStatus,
) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.meetings().lock(scope, &format!("meeting:{meeting_id}")).await?;
        let Some((meeting, side)) = take_part(ports, scope, actor, me, meeting_id).await? else {
            return Ok(Err(MeetingRefusal::Unknown));
        };
        if meeting.status == status {
            return Ok(Ok(()));
        }
        ports.meetings().set_status(scope, meeting.id, status).await?;
        record(ports, tenant, actor, AuditAction::MeetingStatusChanged, meeting.id).await?;
        if status != MeetingStatus::Planned {
            ports.team().settle_under(tenant, &notices_key(meeting.id)).await?;
        }
        if status == MeetingStatus::Cancelled
            && let (Some(account), name) = other(ports, scope, &meeting, side).await?
        {
            let day = policies::spoken_day(meeting.content.scheduled_on);
            let title = format!("{name} membatalkan 1-on-1 pada {day}");
            ports
                .team()
                .notify(
                    tenant,
                    account,
                    &telling_key(meeting.id),
                    &title,
                    Some(&link(meeting.id)),
                )
                .await?;
        }
        if meeting.status == MeetingStatus::Cancelled && status == MeetingStatus::Planned {
            tell_of_day(ports, tenant, &meeting, side, "menjadwalkan lagi").await?;
        }

        Ok(Ok(()))
    })
    .await
}

/// Keeps the manager's private note. The report has none, and is told there is no such thing.
pub async fn keep_private_note(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    me: u64,
    meeting_id: u64,
    body: &str,
) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.meetings().lock(scope, &format!("meeting:{meeting_id}")).await?;
        let Some((meeting, Side::Manager)) = take_part(ports, scope, actor, me, meeting_id).await? else {
            return Ok(Err(MeetingRefusal::Unknown));
        };
        if body.chars().count() > policies::MAX_MEETING_NOTES {
            return Ok(Err(MeetingRefusal::LongNotes));
        }
        let kept = ports.meetings().private_note(scope, meeting.id, &actor.sub).await?;
        if kept.as_deref().unwrap_or_default() == body {
            return Ok(Ok(()));
        }
        ports
            .meetings()
            .save_private_note(scope, meeting.id, &actor.sub, body)
            .await?;
        record(ports, tenant, actor, AuditAction::PrivateNoteSaved, meeting.id).await?;

        Ok(Ok(()))
    })
    .await
}
