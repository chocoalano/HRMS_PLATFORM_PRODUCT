//! What the two of a meeting agreed to do. Either of them writes and ticks off; nobody else sees it.

use laravel::db;
use laravel::str;
use laravel::time::civil::Date;
use serde_json::json;

use super::manage_meetings::{link, paired, take_part};
use super::manage_participants::people;
use crate::domains::performance::application::ports::{Journal, Ports, Team};
use crate::domains::performance::domain::repositories::MeetingRepository;
use crate::domains::performance::domain::{
    ACTION_ITEM_SAVED, ActionAge, ActionItem, ActionStatus, AuditAction, AuditEntry, Meeting, MeetingRefusal,
    MeetingStatus, NewActionItem, Side, policies,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, MeetingRefusal>>;

/// The key of one of the notices about an action item, whoever owns it and whenever it is due.
pub(super) fn notice_key(item: &ActionItem, about: &str) -> String {
    format!(
        "performance:action:{}:{}:{}:{about}",
        item.id, item.owner_employee_id, item.due_on
    )
}

/// Marks everything told about the item as dealt with.
async fn settle(ports: &impl Ports, tenant: &Tenant, item: &ActionItem) -> laravel::Result<()> {
    let everything = format!("performance:action:{}", item.id);

    ports.team().settle_under(tenant, &everything).await
}

/// Tells the owner, when someone else gave it to them.
async fn tell_owner(
    ports: &impl Ports,
    tenant: &Tenant,
    meeting: &Meeting,
    side: Side,
    item: &ActionItem,
) -> laravel::Result<()> {
    if item.owner_employee_id == meeting.employee(side) {
        return Ok(());
    }
    let people = people(ports, TenantScope::of(tenant)).await?;
    let Some(account) = people
        .get(&item.owner_employee_id)
        .filter(|person| person.here())
        .and_then(|person| person.user_id)
    else {
        return Ok(());
    };
    let name = people
        .get(&meeting.employee(side))
        .map(|person| person.name.as_str())
        .unwrap_or_default();
    let title = format!(
        "{name} memberi Anda action item 1-on-1, tenggat {}",
        policies::spoken_day(item.due_on)
    );

    // A key of its own each time: an item that goes back to someone is told to them again.
    let key = format!("{}:{}", notice_key(item, "assigned"), str::uuid());

    ports
        .team()
        .notify(tenant, account, &key, &title, Some(&link(meeting.id)))
        .await
}

async fn record(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    action: AuditAction,
    item: &ActionItem,
) -> laravel::Result<()> {
    let subject = format!("performance_action_item:{}", item.id);
    let meta = json!({ "action_item_id": item.id, "meeting_id": item.meeting_id, "status": item.status });
    let entry = AuditEntry {
        action,
        subject: subject.clone(),
        meta: meta.clone(),
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;

    ports
        .journal()
        .publish(tenant, Some(actor), ACTION_ITEM_SAVED, &subject, meta)
        .await
}

/// What an action item says and who does it.
#[derive(Clone)]
pub struct Assigning {
    pub owner_employee_id: u64,
    pub title: String,
    pub due_on: Date,
}

/// Whether more may be written about this meeting's work, and by and for whom.
async fn writable(
    ports: &impl Ports,
    scope: TenantScope,
    meeting: &Meeting,
    asked: &Assigning,
) -> laravel::Result<Result<(), MeetingRefusal>> {
    if meeting.status == MeetingStatus::Cancelled {
        return Ok(Err(MeetingRefusal::Cancelled));
    }
    if !paired(ports, scope, meeting).await? {
        return Ok(Err(MeetingRefusal::Unpaired));
    }
    if ![meeting.manager_employee_id, meeting.report_employee_id].contains(&asked.owner_employee_id) {
        return Ok(Err(MeetingRefusal::BadOwner));
    }
    if !policies::valid_action_title(&asked.title) {
        return Ok(Err(MeetingRefusal::BadTitle));
    }

    Ok(Ok(()))
}

pub async fn add(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    me: u64,
    meeting_id: u64,
    asked: Assigning,
    client_key: Option<String>,
) -> Done<u64> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.meetings().lock(scope, &format!("meeting:{meeting_id}")).await?;
        let Some((meeting, side)) = take_part(ports, scope, actor, me, meeting_id).await? else {
            return Ok(Err(MeetingRefusal::Unknown));
        };
        if let Some(key) = &client_key
            && let Some(id) = ports.meetings().action_by_client_key(scope, &actor.sub, key).await?
        {
            return Ok(Ok(id));
        }
        if let Err(refusal) = writable(ports, scope, &meeting, &asked).await? {
            return Ok(Err(refusal));
        }
        let new = NewActionItem {
            meeting_id: meeting.id,
            owner_employee_id: asked.owner_employee_id,
            title: asked.title.trim().to_owned(),
            due_on: asked.due_on,
            created_on: tenancy::today(),
            created_by_sub: actor.sub.clone(),
            client_key: client_key.clone(),
        };
        let id = ports.meetings().add_action_item(scope, new).await?;
        if let Some(item) = ports.meetings().action_item(scope, id).await? {
            record(ports, tenant, actor, AuditAction::ActionItemCreated, &item).await?;
            tell_owner(ports, tenant, &meeting, side, &item).await?;
        }

        Ok(Ok(id))
    })
    .await
}

/// The item and its meeting, for one of the meeting's two.
async fn take_item(
    ports: &impl Ports,
    scope: TenantScope,
    actor: &User,
    me: u64,
    item_id: u64,
) -> laravel::Result<Option<(ActionItem, Meeting, Side)>> {
    let Some(item) = ports.meetings().action_item(scope, item_id).await? else {
        return Ok(None);
    };
    ports
        .meetings()
        .lock(scope, &format!("meeting:{}", item.meeting_id))
        .await?;
    let found = take_part(ports, scope, actor, me, item.meeting_id).await?;
    // Read again now that the meeting is held.
    let item = ports.meetings().action_item(scope, item_id).await?;

    Ok(found.zip(item).map(|((meeting, side), item)| (item, meeting, side)))
}

pub async fn change(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    me: u64,
    item_id: u64,
    asked: Assigning,
) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        let Some((item, meeting, side)) = take_item(ports, scope, actor, me, item_id).await? else {
            return Ok(Err(MeetingRefusal::Unknown));
        };
        if let Err(refusal) = writable(ports, scope, &meeting, &asked).await? {
            return Ok(Err(refusal));
        }
        let title = asked.title.trim();
        let mut after = item.clone();
        after.owner_employee_id = asked.owner_employee_id;
        after.due_on = asked.due_on;
        after.title = title.to_owned();
        if after.owner_employee_id == item.owner_employee_id && after.due_on == item.due_on && after.title == item.title
        {
            return Ok(Ok(()));
        }
        ports
            .meetings()
            .update_action_item(scope, item.id, after.owner_employee_id, title, after.due_on)
            .await?;
        record(ports, tenant, actor, AuditAction::ActionItemUpdated, &after).await?;
        if after.owner_employee_id != item.owner_employee_id || after.due_on != item.due_on {
            settle(ports, tenant, &item).await?;
            if after.status == ActionStatus::Open {
                tell_owner(ports, tenant, &meeting, side, &after).await?;
            }
        }

        Ok(Ok(()))
    })
    .await
}

/// Done, cancelled, or open again. Possible also after the two are no longer manager and report.
pub async fn set_status(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    me: u64,
    item_id: u64,
    status: ActionStatus,
) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        let Some((mut item, _, _)) = take_item(ports, scope, actor, me, item_id).await? else {
            return Ok(Err(MeetingRefusal::Unknown));
        };
        if item.status == status {
            return Ok(Ok(()));
        }
        item.status = status;
        item.done_on = (status == ActionStatus::Done).then(tenancy::today);
        ports
            .meetings()
            .set_action_status(scope, item.id, status, item.done_on)
            .await?;
        record(ports, tenant, actor, AuditAction::ActionItemStatusChanged, &item).await?;
        if status != ActionStatus::Open {
            settle(ports, tenant, &item).await?;
        }

        Ok(Ok(()))
    })
    .await
}

/// Every action item of the tenant as reports need it: whose, its state and its days, never what it
/// says. The caller decides whose figures may be seen.
pub async fn ages(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<ActionAge>> {
    Ok(ports
        .meetings()
        .all_action_items(scope, false)
        .await?
        .into_iter()
        .map(|item| ActionAge {
            owner_employee_id: item.owner_employee_id,
            status: item.status,
            created_on: item.created_on,
            due_on: item.due_on,
            done_on: item.done_on,
        })
        .collect())
}
