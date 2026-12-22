//! Asking for leave, answering it, and taking it back. The balance moves only when it is approved.

use std::collections::{HashMap, HashSet};

use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde_json::json;

use crate::domains::approvals::{
    Actor, ApprovalRefusal, Check, Pool, Reply, State, Subject, Submission, run_approvals,
};
use crate::domains::leave::application::commands::Asking;
use crate::domains::leave::application::ports::{Calendar, Journal, Ports, PrivateFiles};
use crate::domains::leave::application::services::collective_leave;
use crate::domains::leave::domain::repositories::LeaveRepository;
use crate::domains::leave::domain::{
    APPROVED, AuditAction, AuditEntry, BACKDATE_DAYS, CANCELLED, Days, EntryKind, Ineligible, LeaveRefusal,
    LeaveRequest, LeaveStatus, LeaveType, LedgerEntry, Portion, REJECTED, REQUESTED, available, clashes, expiring,
    ineligibility, lapsing_before, working_days,
};
use crate::domains::organization::{
    PayCalendar as _, People as _, Person, Ports as _, manage_delegations, manage_reporting, manager_on, reporting_to,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::branch_access;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, LeaveRefusal>>;

/// The longest one request may span.
const LONGEST_DAYS: i64 = 366;

/// What someone has of one type.
#[derive(Debug)]
pub struct Balance {
    pub leave_type: LeaveType,
    pub balance: Days,
    /// Asked and not yet answered.
    pub pending: Days,
    pub available: Days,
    /// Carried days that will be lost if not used by the date.
    pub expiring: Option<(Days, Date)>,
}

/// Each balance-keeping type someone is eligible for or has movements in.
pub async fn balances(ports: &impl Ports, scope: TenantScope, person: &Person) -> laravel::Result<Vec<Balance>> {
    let types = ports.leave().types(scope).await?;
    let ledger = ports.leave().ledger(scope, Some(person.id)).await?;
    let requests = ports.leave().requests_of(scope, person.id).await?;
    let today = tenancy::today();

    Ok(types
        .into_iter()
        .filter(|one| one.details.has_balance)
        .filter_map(|leave_type| {
            let book: Vec<LedgerEntry> = ledger
                .iter()
                .filter(|entry| entry.leave_type_id == leave_type.id)
                .cloned()
                .collect();
            let eligible =
                ineligibility(&leave_type, person.joined_on, person.employment_type.as_deref(), today).is_none();
            if book.is_empty() && (leave_type.archived || !eligible) {
                return None;
            }
            let balance: Days = book.iter().map(|entry| entry.days).sum();
            let pending = waiting_days(&requests, leave_type.id);

            Some(Balance {
                expiring: expiring(&leave_type, &book, today),
                leave_type,
                balance,
                pending,
                available: available(balance, pending),
            })
        })
        .collect())
}

/// Whether asking for this type makes sense for the person at all. Someone who has not been here
/// long enough still sees it, so that the refusal can say so.
pub fn offered(kind: &LeaveType, person: &Person) -> bool {
    !kind.archived
        && matches!(
            ineligibility(
                kind,
                person.joined_on,
                person.employment_type.as_deref(),
                tenancy::today()
            ),
            None | Some(Ineligible::TooNew)
        )
}

pub async fn mine(ports: &impl Ports, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<LeaveRequest>> {
    ports.leave().requests_of(scope, employee_id).await
}

pub async fn request(ports: &impl Ports, tenant: &Tenant, actor: &User, asked: Asking) -> Done<LeaveRequest> {
    let scope = TenantScope::of(tenant);
    let Some(person) = manage_delegations::person_of(ports.organization(), scope, actor.id).await? else {
        return Ok(Err(LeaveRefusal::NoRecord));
    };
    let types = ports.leave().types(scope).await?;
    let Some(kind) = types
        .into_iter()
        .find(|one| one.id == asked.leave_type_id && !one.archived)
    else {
        return Ok(Err(LeaveRefusal::UnknownType));
    };
    let today = ports.calendar().today(scope, person.id).await?;
    if asked.starts_on < today.checked_sub(BACKDATE_DAYS.days())? {
        return Ok(Err(LeaveRefusal::TooOld));
    }
    let span = asked.starts_on.checked_add((LONGEST_DAYS - 1).days())?;
    if asked.ends_on < asked.starts_on || asked.ends_on > span {
        return Ok(Err(LeaveRefusal::BadRange));
    }
    if let Some(why) = ineligibility(
        &kind,
        person.joined_on,
        person.employment_type.as_deref(),
        asked.starts_on,
    ) {
        return Ok(Err(LeaveRefusal::Ineligible(why)));
    }
    if asked.portion.is_some() {
        if !kind.details.half_day {
            return Ok(Err(LeaveRefusal::NoHalfDay));
        }
        if asked.starts_on != asked.ends_on {
            return Ok(Err(LeaveRefusal::HalfDayRange));
        }
    }
    let collective = ports
        .leave()
        .collective_days(scope, asked.starts_on, asked.ends_on)
        .await?;
    let mut kinds = ports
        .calendar()
        .day_kinds(scope, person.id, asked.starts_on, asked.ends_on)
        .await?;
    // A day everyone has off is not one of theirs to ask.
    kinds.retain(|(day, _)| !collective.iter().any(|one| one.day == *day && one.takes(person.id)));
    let worked = working_days(&kinds);
    if worked == 0 {
        return Ok(Err(LeaveRefusal::NoWorkingDays));
    }
    let days = match asked.portion {
        Some(_) => Days::halves(1),
        None => Days::whole(i64::from(worked)),
    };
    if let Some(max) = kind.details.max_days.filter(|max| days > Days::whole(i64::from(*max))) {
        return Ok(Err(LeaveRefusal::TooLong(max)));
    }
    if kind.details.needs_attachment && asked.attachment.is_none() {
        return Ok(Err(LeaveRefusal::AttachmentRequired));
    }
    // Written before the transaction: a file left behind by a refusal is removed below.
    let kept = match &asked.attachment {
        Some(paper) => Some((paper.name.clone(), ports.files().keep(tenant, &paper.contents).await?)),
        None => None,
    };
    let outcome = laravel::db::transaction(async |_| {
        ports.leave().lock(scope, person.id).await?;
        if !kind.details.paid
            && ports
                .organization()
                .pay()
                .closed(scope, asked.starts_on, asked.ends_on)
                .await?
        {
            return Ok(Err(LeaveRefusal::PeriodClosed));
        }
        let requests = ports.leave().requests_of(scope, person.id).await?;
        let taken = requests.iter().any(|one| {
            matches!(one.status, LeaveStatus::Pending | LeaveStatus::Approved)
                && clashes(
                    (asked.starts_on, asked.ends_on, asked.portion),
                    (one.starts_on, one.ends_on, one.portion),
                )
        });
        if taken {
            return Ok(Err(LeaveRefusal::Overlaps));
        }
        let mut checks = Vec::new();
        if kind.details.has_balance {
            let book = book_of(ports, scope, person.id, kind.id).await?;
            let balance: Days = book.iter().map(|entry| entry.days).sum();
            let lost = lost_before(&kind, &book, &requests, asked.starts_on);
            let free = available(balance, waiting_days(&requests, kind.id)) - lost;
            if free < days {
                return Ok(Err(LeaveRefusal::Insufficient(free.max(Days::default()))));
            }
            checks.push(Check::new(
                format!("Saldo {}", kind.details.name),
                format!("{free} hari tersedia, diajukan {days}"),
                true,
            ));
        }
        let paper = if kept.is_some() {
            "Terlampir"
        } else {
            "Tidak diwajibkan"
        };
        checks.push(Check::new("Lampiran", paper, true));
        checks.push(notice_given(today, asked.starts_on)?);
        checks.push(teammates_away(ports, scope, person.id, asked.starts_on, asked.ends_on).await?);
        let made = ports
            .leave()
            .add_request(
                scope,
                LeaveRequest {
                    id: 0,
                    employee_id: person.id,
                    leave_type_id: kind.id,
                    starts_on: asked.starts_on,
                    ends_on: asked.ends_on,
                    days,
                    portion: asked.portion,
                    paid: kind.details.paid,
                    has_balance: kind.details.has_balance,
                    reason: asked.reason.trim().to_owned(),
                    attachment_name: kept.as_ref().map(|(name, _)| name.clone()),
                    attachment_path: kept.as_ref().map(|(_, path)| path.clone()),
                    status: LeaveStatus::Pending,
                    requested_by_sub: actor.sub.clone(),
                    created_at: laravel::now().timestamp(),
                },
            )
            .await?;
        let submission = Submission {
            subject: Subject::Leave,
            subject_id: made.id,
            employee_id: person.id,
            requested_by_sub: actor.sub.clone(),
            title: format!("{} {}", kind.details.name, person.name),
            detail: format!(
                "{}{} · {days} hari kerja · {}",
                spoken_range(asked.starts_on, asked.ends_on),
                spoken_portion(asked.portion),
                made.reason
            ),
            evidence_url: made
                .attachment_path
                .is_some()
                .then(|| format!("/time-off/requests/{}/attachment", made.id)),
            checks,
            adjustable: None,
        };
        run_approvals::submit(ports.approvals(), tenant, actor, submission).await?;
        let entry = AuditEntry {
            action: AuditAction::Requested,
            subject: format!("leave_request:{}", made.id),
            meta: json!({
                "employee_id": person.id,
                "leave_type_id": kind.id,
                "starts_on": made.starts_on.to_string(),
                "ends_on": made.ends_on.to_string(),
                "days": days,
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        announce(ports, tenant, Some(actor), REQUESTED, &made, None).await?;

        Ok(Ok(made))
    })
    .await;

    if !matches!(outcome, Ok(Ok(_)))
        && let Some((_, path)) = &kept
    {
        ports.files().remove(path).await?;
    }

    outcome
}

/// How long before the first day it was asked.
fn notice_given(today: Date, starts_on: Date) -> laravel::Result<Check> {
    let ahead = today.until(starts_on)?.get_days();
    let value = match ahead {
        1.. => format!("{ahead} hari sebelum mulai"),
        0 => "pada hari mulai".to_owned(),
        _ => format!("{} hari sesudah mulai", -ahead),
    };

    Ok(Check::new("Diajukan", value, ahead > 0))
}

/// Who else under the same manager is away, or asks to be, on any of these days.
async fn teammates_away(
    ports: &impl Ports,
    scope: TenantScope,
    employee_id: u64,
    from: Date,
    to: Date,
) -> laravel::Result<Check> {
    let lines = manage_reporting::lines(ports.organization(), scope).await?;
    let peers = manager_on(&lines, employee_id, from).map(|manager| reporting_to(&lines, manager, from));
    let away: HashSet<u64> = ports
        .leave()
        .requests_between(scope, from, to)
        .await?
        .into_iter()
        .filter(|one| matches!(one.status, LeaveStatus::Pending | LeaveStatus::Approved))
        .map(|one| one.employee_id)
        .filter(|one| *one != employee_id && peers.as_ref().is_some_and(|peers| peers.contains(one)))
        .collect();
    let (mut named, mut names): (Vec<u64>, Vec<String>) = ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .filter(|person| away.contains(&person.id))
        .map(|person| (person.id, person.name))
        .unzip();
    names.sort();
    named.sort_unstable();
    let value = if names.is_empty() {
        "Tidak ada".to_owned()
    } else {
        names.join(", ")
    };

    let mut check = Check::new("Rekan satu atasan yang cuti", value, names.is_empty());
    check.people = named;

    Ok(check)
}

/// Records an approver's answer, and takes the days from the balance on the last yes.
pub async fn decide(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    actor: &Actor,
    id: u64,
    reply: Reply<'_>,
) -> laravel::Result<Result<(), Refused>> {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.leave().request(scope, id).await? else {
        return Ok(Err(Refused::Leave(LeaveRefusal::UnknownRequest)));
    };

    laravel::db::transaction(async |_| {
        // A no may give a collective day its turn, so it waits for declarations first.
        if !reply.approved {
            ports.leave().lock(scope, 0).await?;
        }
        ports.leave().lock(scope, found.employee_id).await?;
        let waiting = run_approvals::of(ports.approvals(), scope, Subject::Leave, &[id]).await?;
        let Some(approval) = waiting.first() else {
            return Ok(Err(Refused::Leave(LeaveRefusal::UnknownRequest)));
        };
        // Only for someone whose yes would count, so that nobody else learns a balance from it.
        if reply.approved
            && run_approvals::answers(ports.approvals(), scope, actor, approval).await?
            && let Some(refusal) = no_longer_holds(ports, scope, &found).await?
        {
            return Ok(Err(Refused::Leave(refusal)));
        }
        let answered = run_approvals::decide(ports.approvals(), tenant, user, actor, approval.id, reply).await?;
        let after = match answered {
            Ok(after) => after,
            Err(refusal) => return Ok(Err(Refused::Approval(refusal))),
        };
        apply(ports, tenant, Some(user), &found, after.state).await
    })
    .await
}

/// Approves what HR chose to let pass when nobody answers in time. What can no longer be approved
/// goes to HR instead. Returns how many turns it answered.
pub async fn lapse(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let mut answered = 0;
    for late in run_approvals::lapsed(ports.approvals(), scope, Subject::Leave).await? {
        let Some(found) = ports.leave().request(scope, late.subject_id).await? else {
            continue;
        };
        let Some(level) = late.current().map(|turn| turn.level) else {
            continue;
        };
        answered += laravel::db::transaction(async |_| {
            ports.leave().lock(scope, found.employee_id).await?;
            if no_longer_holds(ports, scope, &found).await?.is_some() {
                run_approvals::escalate(ports.approvals(), tenant, &late).await?;

                return Ok::<_, laravel::Error>(0);
            }
            let Ok(after) = run_approvals::lapse(ports.approvals(), tenant, late.id, level).await? else {
                return Ok(0);
            };
            if let Err(refused) = apply(ports, tenant, None, &found, after.state).await? {
                return Err(laravel::Error::msg(format!("a lapsed leave request: {refused:?}")));
            }

            Ok(1)
        })
        .await?;
    }

    Ok(answered)
}

/// Whether the person may no longer be asking for leave that starts when this does.
async fn stopped_before(ports: &impl Ports, scope: TenantScope, request: &LeaveRequest) -> laravel::Result<bool> {
    let today = tenancy::today();
    let people = ports.organization().people().all(scope).await?;

    Ok(people.iter().any(|person| {
        person.id == request.employee_id && person.stopped_on(today).is_some_and(|from| request.starts_on >= from)
    }))
}

/// Closes what still waits for leave someone may no longer take. Returns how many.
pub async fn close_departed(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let mut closed = 0;
    for waiting in run_approvals::pending(ports.approvals(), scope, Subject::Leave).await? {
        let Some(found) = ports.leave().request(scope, waiting.subject_id).await? else {
            continue;
        };
        if !stopped_before(ports, scope, &found).await? {
            continue;
        }
        closed += laravel::db::transaction(async |_| {
            ports.leave().lock(scope, 0).await?;
            ports.leave().lock(scope, found.employee_id).await?;
            if !ports
                .leave()
                .set_status(scope, found.id, LeaveStatus::Pending, LeaveStatus::Cancelled)
                .await?
            {
                return Ok::<_, laravel::Error>(0);
            }
            if let Err(refused) = run_approvals::close(ports.approvals(), tenant, Subject::Leave, found.id).await? {
                return Err(laravel::Error::msg(format!("closing a leave request: {refused:?}")));
            }
            collective_leave::take_uncovered(ports, scope, &found, run_approvals::SYSTEM).await?;
            let entry = AuditEntry {
                action: AuditAction::Cancelled,
                subject: format!("leave_request:{}", found.id),
                meta: json!({ "employee_id": found.employee_id, "days": found.days, "departed": true }),
            };
            ports.journal().audit(tenant, None, entry).await?;
            announce(ports, tenant, None, CANCELLED, &found, Some(LeaveStatus::Pending)).await?;

            Ok(1)
        })
        .await?;
    }

    Ok(closed)
}

/// What a settled approval means for the request and the balance. `by` is `None` when a deadline
/// gave the last answer.
async fn apply(
    ports: &impl Ports,
    tenant: &Tenant,
    by: Option<&User>,
    found: &LeaveRequest,
    state: State,
) -> laravel::Result<Result<(), Refused>> {
    let scope = TenantScope::of(tenant);
    let id = found.id;
    let (status, action, event) = match state {
        State::Approved => (LeaveStatus::Approved, AuditAction::Approved, APPROVED),
        State::Rejected => (LeaveStatus::Rejected, AuditAction::Rejected, REJECTED),
        State::Pending | State::Cancelled => return Ok(Ok(())),
    };
    if !ports
        .leave()
        .set_status(scope, id, LeaveStatus::Pending, status)
        .await?
    {
        return Ok(Err(Refused::Leave(LeaveRefusal::NotPending)));
    }
    if status == LeaveStatus::Approved && found.has_balance {
        let days = -found.days;
        let by_sub = by.map_or(run_approvals::SYSTEM, |user| user.sub.as_str());
        // On the day the leave starts, not the day of the yes: that decides what carried days it used.
        move_balance(ports, scope, found, EntryKind::Used, days, found.starts_on, by_sub).await?;
    }
    if status == LeaveStatus::Rejected {
        let by_sub = by.map_or(run_approvals::SYSTEM, |user| user.sub.as_str());
        collective_leave::take_uncovered(ports, scope, found, by_sub).await?;
    }
    let entry = AuditEntry {
        action,
        subject: format!("leave_request:{id}"),
        meta: json!({ "employee_id": found.employee_id, "days": found.days }),
    };
    ports.journal().audit(tenant, by, entry).await?;
    announce(ports, tenant, by, event, found, None).await?;

    Ok(Ok(()))
}

/// Tells the rest of the platform what became of a request: who, which type, which days, never the
/// reason or the paper. Call it in the transaction that changed the request. `was` is what a
/// cancelled request had been.
async fn announce(
    ports: &impl Ports,
    tenant: &Tenant,
    by: Option<&User>,
    name: &'static str,
    request: &LeaveRequest,
    was: Option<LeaveStatus>,
) -> laravel::Result<()> {
    let mut payload = json!({
        "request_id": request.id,
        "employee_id": request.employee_id,
        "leave_type_id": request.leave_type_id,
        "starts_on": request.starts_on.to_string(),
        "ends_on": request.ends_on.to_string(),
        "days": request.days,
    });
    if let Some(was) = was {
        payload["was"] = json!(was);
    }
    let subject = format!("leave_request:{}", request.id);

    ports.journal().publish(tenant, by, name, &subject, payload).await
}

/// Whether this is leave without pay on days of a locked payroll period. Paid leave changes no pay.
async fn closed(ports: &impl Ports, scope: TenantScope, request: &LeaveRequest) -> laravel::Result<bool> {
    if request.paid {
        return Ok(false);
    }

    ports
        .organization()
        .pay()
        .closed(scope, request.starts_on, request.ends_on)
        .await
}

/// What has changed since it was asked that stands in the way of approving it.
async fn no_longer_holds(
    ports: &impl Ports,
    scope: TenantScope,
    request: &LeaveRequest,
) -> laravel::Result<Option<LeaveRefusal>> {
    if stopped_before(ports, scope, request).await? {
        return Ok(Some(LeaveRefusal::Departed));
    }
    if closed(ports, scope, request).await? {
        return Ok(Some(LeaveRefusal::ClosedDecision));
    }
    if !request.has_balance {
        return Ok(None);
    }
    let book = book_of(ports, scope, request.employee_id, request.leave_type_id).await?;
    let mut balance: Days = book.iter().map(|entry| entry.days).sum();
    let types = ports.leave().types(scope).await?;
    if let Some(kind) = types.iter().find(|one| one.id == request.leave_type_id) {
        let requests = ports.leave().requests_of(scope, request.employee_id).await?;
        balance = balance - lost_before(kind, &book, &requests, request.starts_on);
    }

    Ok((balance < request.days).then_some(LeaveRefusal::Short(balance.max(Days::default()))))
}

async fn book_of(
    ports: &impl Ports,
    scope: TenantScope,
    employee_id: u64,
    leave_type_id: u64,
) -> laravel::Result<Vec<LedgerEntry>> {
    let mut book = ports.leave().ledger(scope, Some(employee_id)).await?;
    book.retain(|entry| entry.leave_type_id == leave_type_id);

    Ok(book)
}

/// Days of the balance that leave starting on `starts_on` cannot draw on, because they will have
/// lapsed by then. What waits to be taken before the deadline is expected to use some of them.
fn lost_before(kind: &LeaveType, book: &[LedgerEntry], requests: &[LeaveRequest], starts_on: Date) -> Days {
    let Some((lapsing, deadline)) = lapsing_before(kind, book, tenancy::today(), starts_on) else {
        return Days::default();
    };
    let used_first: Days = requests
        .iter()
        .filter(|one| one.status == LeaveStatus::Pending && one.leave_type_id == kind.id && one.starts_on <= deadline)
        .map(|one| one.days)
        .sum();

    (lapsing - used_first).max(Days::default())
}

/// Why an answer was not taken.
#[derive(Clone, Copy, Debug)]
pub enum Refused {
    Leave(LeaveRefusal),
    Approval(ApprovalRefusal),
}

/// Takes back a request. Whoever asked may while it waits; HR may void approved leave, which gives
/// the days back.
pub async fn cancel(ports: &impl Ports, tenant: &Tenant, user: &User, actor: &Actor, id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.leave().request(scope, id).await? else {
        return Ok(Err(LeaveRefusal::UnknownRequest));
    };
    let own = actor.employee_id == Some(found.employee_id) || actor.sub == found.requested_by_sub;
    let keeps = actor.manages.contains(&Subject::Leave) && branch_access::sees(found.employee_id);

    laravel::db::transaction(async |_| {
        ports.leave().lock(scope, 0).await?;
        ports.leave().lock(scope, found.employee_id).await?;
        match found.status {
            LeaveStatus::Pending if own => {
                let cancelled =
                    run_approvals::cancel(ports.approvals(), tenant, user, actor, Subject::Leave, id).await?;
                if cancelled.is_err()
                    || !ports
                        .leave()
                        .set_status(scope, id, LeaveStatus::Pending, LeaveStatus::Cancelled)
                        .await?
                {
                    return Ok(Err(LeaveRefusal::NotPending));
                }
            }
            LeaveStatus::Approved if keeps && !own => {
                if closed(ports, scope, &found).await? {
                    return Ok(Err(LeaveRefusal::ClosedVoid));
                }
                if !ports
                    .leave()
                    .set_status(scope, id, LeaveStatus::Approved, LeaveStatus::Cancelled)
                    .await?
                {
                    return Ok(Err(LeaveRefusal::NotPending));
                }
                // What was actually taken comes back, whatever the type says today.
                let mut entries = ports.leave().ledger(scope, Some(found.employee_id)).await?;
                entries.retain(|entry| entry.request_id == Some(id));
                let taken: Days = entries.iter().map(|entry| entry.days).sum();
                // Given back on the day it was taken from, so that the two cancel out.
                if taken != Days::default()
                    && let Some(on) = entries.first().map(|entry| entry.effective_on)
                {
                    move_balance(ports, scope, &found, EntryKind::Reversal, -taken, on, &actor.sub).await?;
                }
                run_approvals::voided(ports.approvals(), tenant, Subject::Leave, id).await?;
            }
            LeaveStatus::Pending | LeaveStatus::Approved => return Ok(Err(LeaveRefusal::NotTheirs)),
            LeaveStatus::Rejected | LeaveStatus::Cancelled => return Ok(Err(LeaveRefusal::NotPending)),
        }
        collective_leave::take_uncovered(ports, scope, &found, &user.sub).await?;
        let entry = AuditEntry {
            action: AuditAction::Cancelled,
            subject: format!("leave_request:{id}"),
            meta: json!({ "employee_id": found.employee_id, "was": found.status, "days": found.days }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;
        announce(ports, tenant, Some(user), CANCELLED, &found, Some(found.status)).await?;

        Ok(Ok(()))
    })
    .await
}

/// The paper behind a request, for whoever asked, an approver of it, or HR. Looking is recorded.
pub async fn attachment(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    actor: &Actor,
    id: u64,
) -> laravel::Result<Option<(String, Vec<u8>)>> {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.leave().request(scope, id).await? else {
        return Ok(None);
    };
    let (Some(name), Some(path)) = (found.attachment_name, found.attachment_path) else {
        return Ok(None);
    };
    let approves = run_approvals::of(ports.approvals(), scope, Subject::Leave, &[id])
        .await?
        .iter()
        .flat_map(|request| &request.steps)
        .any(|step| {
            step.approver_id.is_some() && step.approver_id == actor.employee_id
                || actor.finance && step.pool == Some(Pool::Finance)
        });
    let may = approves
        || actor.employee_id == Some(found.employee_id)
        || actor.manages.contains(&Subject::Leave) && branch_access::sees(found.employee_id);
    if !may {
        return Ok(None);
    }
    let contents = ports.files().read(&path).await?;
    let entry = AuditEntry {
        action: AuditAction::AttachmentViewed,
        subject: format!("leave_request:{id}"),
        meta: json!({ "employee_id": found.employee_id }),
    };
    ports.journal().audit(tenant, Some(user), entry).await?;

    Ok(Some((name, contents)))
}

/// A request with the person and the type it is about.
#[derive(Debug)]
pub struct Listed {
    pub request: LeaveRequest,
    pub who: String,
    pub type_name: String,
}

/// Everyone's requests touching a stretch of days.
pub async fn book(ports: &impl Ports, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<Listed>> {
    let names: HashMap<u64, String> = ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .map(|person| (person.id, person.name))
        .collect();
    let types = ports.leave().types(scope).await?;

    Ok(ports
        .leave()
        .requests_between(scope, from, to)
        .await?
        .into_iter()
        .filter(|request| branch_access::sees(request.employee_id))
        .map(|request| Listed {
            who: names.get(&request.employee_id).cloned().unwrap_or_default(),
            type_name: types
                .iter()
                .find(|one| one.id == request.leave_type_id)
                .map(|one| one.details.name.clone())
                .unwrap_or_default(),
            request,
        })
        .collect())
}

fn waiting_days(requests: &[LeaveRequest], leave_type_id: u64) -> Days {
    requests
        .iter()
        .filter(|one| one.status == LeaveStatus::Pending && one.leave_type_id == leave_type_id)
        .map(|one| one.days)
        .sum()
}

async fn move_balance(
    ports: &impl Ports,
    scope: TenantScope,
    request: &LeaveRequest,
    kind: EntryKind,
    days: Days,
    effective_on: Date,
    by_sub: &str,
) -> laravel::Result<()> {
    let entry = LedgerEntry {
        employee_id: request.employee_id,
        leave_type_id: request.leave_type_id,
        kind,
        days,
        effective_on,
        period: None,
        request_id: Some(request.id),
        note: None,
        recorded_by_sub: by_sub.to_owned(),
    };

    ports.leave().record(scope, &entry).await
}

fn spoken_portion(portion: Option<Portion>) -> &'static str {
    match portion {
        None => "",
        Some(Portion::FirstHalf) => " (paruh pertama)",
        Some(Portion::SecondHalf) => " (paruh kedua)",
    }
}

fn spoken_range(from: Date, to: Date) -> String {
    if from == to {
        from.strftime("%d/%m/%Y").to_string()
    } else {
        format!("{}–{}", from.strftime("%d/%m/%Y"), to.strftime("%d/%m/%Y"))
    }
}
