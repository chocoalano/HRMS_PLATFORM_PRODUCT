//! Asking for people, answering the request, and moving it until it is filled or closed.

use laravel::time::Timestamp;
use serde_json::{Value, json};

use super::{manage_offers, manage_pipeline};
use crate::domains::approvals::{Actor, ApprovalRefusal, Check, Reply, State, Subject, Submission, run_approvals};
use crate::domains::ats::application::commands::{Drafting, Move};
use crate::domains::ats::application::ports::{Journal, Ports};
use crate::domains::ats::domain::repositories::{OnboardingRepository, RequisitionRepository};
use crate::domains::ats::domain::{
    APPROVED, Action, AuditAction, AuditEntry, CANCELLED, CLOSED, CREATED, Details, FILLED, HEADCOUNT_CHANGED, HELD,
    NewRequisition, OPENED, REJECTED, RESUMED, Reach, Requisition, RequisitionRefusal, RequisitionStatus, SUBMITTED,
    Stamp, can_change_headcount, next_status, numbered, validate,
};
use crate::domains::organization::{Department, Person, manage_delegations, manage_structure};
use crate::shared::auth::User;
use crate::shared::tenancy::{self, Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, RequisitionRefusal>>;

/// `Rp 1.250.000`.
pub fn rupiah(amount: i64) -> String {
    let digits = amount.unsigned_abs().to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }

    format!("{}Rp {grouped}", if amount < 0 { "-" } else { "" })
}

fn trimmed(details: Details) -> Details {
    Details {
        title: details.title.trim().to_owned(),
        position_title: details.position_title.trim().to_owned(),
        reason_note: details.reason_note.trim().to_owned(),
        ..details
    }
}

/// The departments a request may name, those still in use.
pub async fn departments(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Department>> {
    let departments = manage_structure::departments(ports.organization(), scope).await?;

    Ok(departments.into_iter().filter(|one| !one.archived).collect())
}

async fn known_department(ports: &impl Ports, scope: TenantScope, id: Option<u64>) -> laravel::Result<bool> {
    let Some(id) = id else {
        return Ok(true);
    };

    Ok(departments(ports, scope).await?.iter().any(|one| one.id == id))
}

async fn asker(ports: &impl Ports, scope: TenantScope, user_id: u64) -> laravel::Result<Option<Person>> {
    Ok(manage_delegations::person_of(ports.organization(), scope, user_id)
        .await?
        .filter(|person| !person.has_left))
}

/// What the outbox says of a requisition: which it is and how far it has come, never what it pays.
fn told(found: &Requisition, status: RequisitionStatus, headcount: u32, hired: u32) -> Value {
    json!({
        "requisition_id": found.id,
        "number": found.number,
        "status": status,
        "headcount": headcount,
        "hired_count": hired,
        "department_id": found.details.department_id,
    })
}

struct Change<'a> {
    action: AuditAction,
    event: Option<&'static str>,
    meta: Value,
    payload: Value,
    actor: Option<&'a User>,
}

/// The audit line and, when the rest of the platform should know, the event. Call it in the
/// transaction that made the change.
async fn record(ports: &impl Ports, tenant: &Tenant, id: u64, change: Change<'_>) -> laravel::Result<()> {
    let subject = format!("ats_requisition:{id}");
    let entry = AuditEntry {
        action: change.action,
        subject: subject.clone(),
        meta: change.meta,
    };
    ports.journal().audit(tenant, change.actor, entry).await?;
    if let Some(name) = change.event {
        ports
            .journal()
            .publish(tenant, change.actor, name, &subject, change.payload)
            .await?;
    }

    Ok(())
}

pub async fn create_draft(ports: &impl Ports, tenant: &Tenant, user: &User, drafting: Drafting) -> Done<Requisition> {
    let scope = TenantScope::of(tenant);
    let Some(person) = asker(ports, scope, user.id).await? else {
        return Ok(Err(RequisitionRefusal::NoRecord));
    };
    let details = trimmed(drafting.details);
    let today = tenancy::today();
    if let Err(refusal) = validate(&details, today) {
        return Ok(Err(refusal));
    }
    if !known_department(ports, scope, details.department_id).await? {
        return Ok(Err(RequisitionRefusal::BadDepartment));
    }
    let year = i32::from(today.year());

    laravel::db::transaction(async |_| {
        ports.requisitions().lock_numbering(scope, year).await?;
        if let Some(key) = &drafting.client_key
            && let Some(made) = ports.requisitions().by_client_key(scope, &user.sub, key).await?
        {
            return Ok(Ok(made));
        }
        let sequence = ports.requisitions().next_sequence(scope, year).await?;
        let new = NewRequisition {
            number: numbered(year, sequence),
            details: details.clone(),
            client_key: drafting.client_key.clone(),
            requested_by_sub: user.sub.clone(),
            requested_by_employee_id: person.id,
        };
        let made = ports.requisitions().add(scope, new).await?;
        let change = Change {
            action: AuditAction::Created,
            event: Some(CREATED),
            meta: json!({ "number": made.number }),
            payload: told(&made, made.status, made.details.headcount, 0),
            actor: Some(user),
        };
        record(ports, tenant, made.id, change).await?;

        Ok(Ok(made))
    })
    .await
}

/// The names of the fields that differ, which is all the audit keeps of an edit.
fn changed(before: &Details, after: &Details) -> Vec<&'static str> {
    [
        ("title", before.title != after.title),
        ("department_id", before.department_id != after.department_id),
        ("position_title", before.position_title != after.position_title),
        ("headcount", before.headcount != after.headcount),
        ("reason", before.reason != after.reason),
        ("reason_note", before.reason_note != after.reason_note),
        ("salary_min", before.salary_min != after.salary_min),
        ("salary_max", before.salary_max != after.salary_max),
        ("target_date", before.target_date != after.target_date),
    ]
    .into_iter()
    .filter_map(|(name, differs)| differs.then_some(name))
    .collect()
}

pub async fn update_draft(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64, details: Details) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let details = trimmed(details);
    if let Err(refusal) = validate(&details, tenancy::today()) {
        return Ok(Err(refusal));
    }
    if !known_department(ports, scope, details.department_id).await? {
        return Ok(Err(RequisitionRefusal::BadDepartment));
    }

    laravel::db::transaction(async |_| {
        ports.requisitions().lock(scope, id).await?;
        let Some(found) = ports.requisitions().find(scope, id).await? else {
            return Ok(Err(RequisitionRefusal::Unknown));
        };
        if found.requested_by_sub != user.sub {
            return Ok(Err(RequisitionRefusal::NotTheirs));
        }
        if found.status != RequisitionStatus::Draft {
            return Ok(Err(RequisitionRefusal::BadStatus));
        }
        let fields = changed(&found.details, &details);
        if fields.is_empty() {
            return Ok(Ok(()));
        }
        if !ports.requisitions().update_draft(scope, id, &details).await? {
            return Ok(Err(RequisitionRefusal::BadStatus));
        }
        let change = Change {
            action: AuditAction::Updated,
            event: None,
            meta: json!({ "fields": fields }),
            payload: Value::Null,
            actor: Some(user),
        };
        record(ports, tenant, id, change).await?;

        Ok(Ok(()))
    })
    .await
}

fn reason_label(details: &Details) -> &'static str {
    use crate::domains::ats::domain::HiringReason as Reason;
    match details.reason {
        Reason::NewPosition => "Posisi baru",
        Reason::Replacement => "Pengganti",
        Reason::Expansion => "Penambahan tim",
        Reason::Other => "Lainnya",
    }
}

async fn submission(ports: &impl Ports, scope: TenantScope, found: &Requisition) -> laravel::Result<Submission> {
    let details = &found.details;
    let department = departments(ports, scope)
        .await?
        .into_iter()
        .find(|one| Some(one.id) == details.department_id)
        .map(|one| one.name);
    let mut lines = vec![format!("{} orang untuk {}", details.headcount, details.position_title)];
    lines.extend(department);
    lines.push(format!(
        "{} sampai {} per bulan",
        rupiah(details.salary_min),
        rupiah(details.salary_max)
    ));
    lines.push(format!("target {}", details.target_date.strftime("%d/%m/%Y")));
    let mut reason = reason_label(details).to_owned();
    if !details.reason_note.is_empty() {
        reason = format!("{reason}: {}", details.reason_note);
    }
    lines.push(reason);

    Ok(Submission {
        subject: Subject::Requisition,
        subject_id: found.id,
        employee_id: found.requested_by_employee_id,
        requested_by_sub: found.requested_by_sub.clone(),
        title: format!("{} {}", found.number, details.title),
        detail: lines.join(" · "),
        evidence_url: None,
        checks: vec![Check::new(
            "Anggaran per bulan, semua orang",
            format!(
                "paling banyak {}",
                rupiah(details.salary_max.saturating_mul(i64::from(details.headcount)))
            ),
            true,
        )],
        adjustable: None,
    })
}

/// Sends a draft to be answered. Sending what already waits changes nothing.
pub async fn submit(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        ports.requisitions().lock(scope, id).await?;
        let Some(found) = ports.requisitions().find(scope, id).await? else {
            return Ok(Err(RequisitionRefusal::Unknown));
        };
        if found.requested_by_sub != user.sub {
            return Ok(Err(RequisitionRefusal::NotTheirs));
        }
        if found.status == RequisitionStatus::Pending {
            return Ok(Ok(()));
        }
        let to = match next_status(found.status, Action::Submit) {
            Ok(to) => to,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if found.details.target_date < tenancy::today() {
            return Ok(Err(RequisitionRefusal::BadDate));
        }
        let submission = submission(ports, scope, &found).await?;
        let request = run_approvals::submit(ports.approvals(), tenant, user, submission).await?;
        let stamp = Stamp::Submitted {
            approval_request_id: request.id,
        };
        if !ports
            .requisitions()
            .transition(scope, id, found.status, to, stamp)
            .await?
        {
            return Ok(Err(RequisitionRefusal::BadStatus));
        }
        let change = Change {
            action: AuditAction::Submitted,
            event: Some(SUBMITTED),
            meta: json!({ "approval_request_id": request.id }),
            payload: told(&found, to, found.details.headcount, found.hired_count),
            actor: Some(user),
        };
        record(ports, tenant, id, change).await?;

        Ok(Ok(()))
    })
    .await
}

/// Why an answer was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Requisition(RequisitionRefusal),
    Approval(ApprovalRefusal),
}

/// Answers the turn a requisition waits on. Nobody answers their own.
pub async fn decide(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    actor: &Actor,
    id: u64,
    reply: Reply<'_>,
) -> laravel::Result<Result<(), Refused>> {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        ports.requisitions().lock(scope, id).await?;
        let Some(found) = ports.requisitions().find(scope, id).await? else {
            return Ok(Err(Refused::Requisition(RequisitionRefusal::Unknown)));
        };
        if actor.sub == found.requested_by_sub || actor.employee_id == Some(found.requested_by_employee_id) {
            return Ok(Err(Refused::Requisition(RequisitionRefusal::OwnRequest)));
        }
        let waiting = run_approvals::of(ports.approvals(), scope, Subject::Requisition, &[id]).await?;
        let Some(approval) = waiting.first() else {
            return Ok(Err(Refused::Requisition(RequisitionRefusal::Unknown)));
        };
        let after = match run_approvals::decide(ports.approvals(), tenant, user, actor, approval.id, reply).await? {
            Ok(after) => after,
            Err(refusal) => return Ok(Err(Refused::Approval(refusal))),
        };
        let (action, audit, event) = match after.state {
            State::Approved => (Action::Approve, AuditAction::Approved, APPROVED),
            State::Rejected => (Action::Reject, AuditAction::Rejected, REJECTED),
            State::Pending | State::Cancelled => return Ok(Ok(())),
        };
        let to = match next_status(found.status, action) {
            Ok(to) => to,
            Err(refusal) => return Ok(Err(Refused::Requisition(refusal))),
        };
        let note = reply.note.map(str::trim).filter(|note| !note.is_empty());
        let stamp = Stamp::Decided {
            by_sub: user.sub.clone(),
            at: laravel::now().timestamp(),
            note: note.map(str::to_owned),
        };
        if !ports
            .requisitions()
            .transition(scope, id, found.status, to, stamp)
            .await?
        {
            return Ok(Err(Refused::Requisition(RequisitionRefusal::BadStatus)));
        }
        let change = Change {
            action: audit,
            event: Some(event),
            meta: json!({ "number": found.number }),
            payload: told(&found, to, found.details.headcount, found.hired_count),
            actor: Some(user),
        };
        record(ports, tenant, id, change).await?;

        Ok(Ok(()))
    })
    .await
}

/// The status a move leads to, when it is one that changes only the status.
const fn settles_in(asked: &Move) -> Option<RequisitionStatus> {
    match asked {
        Move::Open | Move::Resume => Some(RequisitionStatus::Open),
        Move::Hold => Some(RequisitionStatus::OnHold),
        Move::Close { .. } => Some(RequisitionStatus::Closed),
        Move::Cancel => Some(RequisitionStatus::Cancelled),
        Move::Headcount { .. } => None,
    }
}

/// Opens, holds, resumes, closes, takes back or shrinks a requisition. Who may do which is the
/// delivery's to say; taking back is only for whoever asked, which is checked here. Doing again what
/// is already done changes nothing.
pub async fn advance(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    actor: &Actor,
    id: u64,
    asked: Move,
) -> Done<()> {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        ports.requisitions().lock(scope, id).await?;
        let Some(found) = ports.requisitions().find(scope, id).await? else {
            return Ok(Err(RequisitionRefusal::Unknown));
        };
        if asked == Move::Cancel && found.requested_by_sub != user.sub {
            return Ok(Err(RequisitionRefusal::NotTheirs));
        }
        if let Move::Headcount { headcount } = asked {
            return shrink(ports, tenant, user, &found, headcount).await;
        }
        if settles_in(&asked) == Some(found.status) {
            return Ok(Ok(()));
        }
        let now = laravel::now().timestamp();
        let (action, stamp, audit, event, meta) = match &asked {
            Move::Open => (Action::Open, Stamp::Opened(now), AuditAction::Opened, OPENED, json!({})),
            Move::Hold => (Action::Hold, Stamp::None, AuditAction::Held, HELD, json!({})),
            Move::Resume => (Action::Resume, Stamp::None, AuditAction::Resumed, RESUMED, json!({})),
            Move::Close { reason } => {
                let reason = reason.trim();
                if reason.is_empty() {
                    return Ok(Err(RequisitionRefusal::NeedsReason));
                }
                closing(now, reason)
            }
            Move::Cancel => (
                Action::Cancel,
                Stamp::None,
                AuditAction::Cancelled,
                CANCELLED,
                json!({}),
            ),
            Move::Headcount { .. } => return Ok(Err(RequisitionRefusal::BadStatus)),
        };
        let to = match next_status(found.status, action) {
            Ok(to) => to,
            Err(refusal) => return Ok(Err(refusal)),
        };
        // Resumed with nobody left to hire, it is filled rather than open.
        let full = to == RequisitionStatus::Open && found.hired_count >= found.details.headcount;
        let to = if full { RequisitionStatus::Filled } else { to };
        if action == Action::Cancel
            && found.status == RequisitionStatus::Pending
            && run_approvals::cancel(ports.approvals(), tenant, user, actor, Subject::Requisition, id)
                .await?
                .is_err()
        {
            return Ok(Err(RequisitionRefusal::BadStatus));
        }
        if !ports
            .requisitions()
            .transition(scope, id, found.status, to, stamp)
            .await?
        {
            return Ok(Err(RequisitionRefusal::BadStatus));
        }
        if action == Action::Open {
            manage_pipeline::copy_stages(ports, scope, id).await?;
        }
        let change = Change {
            action: audit,
            event: Some(event),
            meta,
            payload: told(&found, to, found.details.headcount, found.hired_count),
            actor: Some(user),
        };
        record(ports, tenant, id, change).await?;
        if full {
            filled(ports, tenant, user, &found, found.details.headcount, found.hired_count).await?;
        }

        Ok(Ok(()))
    })
    .await
}

fn closing(at: Timestamp, reason: &str) -> (Action, Stamp, AuditAction, &'static str, Value) {
    let stamp = Stamp::Closed {
        at,
        reason: reason.to_owned(),
    };

    // The reason is on the requisition; the trail only says that there is one.
    (
        Action::Close,
        stamp,
        AuditAction::Closed,
        CLOSED,
        json!({ "reason_given": true }),
    )
}

async fn filled(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    found: &Requisition,
    headcount: u32,
    hired: u32,
) -> laravel::Result<()> {
    let change = Change {
        action: AuditAction::Filled,
        event: Some(FILLED),
        meta: json!({ "headcount": headcount, "hired_count": hired }),
        payload: told(found, RequisitionStatus::Filled, headcount, hired),
        actor: Some(user),
    };

    record(ports, tenant, found.id, change).await
}

/// Lowers how many are asked for. More than was agreed to needs a new request.
async fn shrink(ports: &impl Ports, tenant: &Tenant, user: &User, found: &Requisition, headcount: u32) -> Done<()> {
    use RequisitionStatus as Status;
    if !matches!(found.status, Status::Approved | Status::Open | Status::OnHold) {
        return Ok(Err(RequisitionRefusal::BadStatus));
    }
    if let Err(refusal) = can_change_headcount(headcount, found.hired_count) {
        return Ok(Err(refusal));
    }
    let before = found.details.headcount;
    if headcount > before {
        return Ok(Err(RequisitionRefusal::AboveApproved));
    }
    if headcount == before {
        return Ok(Ok(()));
    }
    let full = found.status == Status::Open && headcount == found.hired_count;
    let to = if full { Status::Filled } else { found.status };
    let scope = TenantScope::of(tenant);
    if manage_offers::claimed(ports, scope, found).await? > headcount {
        return Ok(Err(RequisitionRefusal::BelowPicked));
    }
    if !ports
        .requisitions()
        .set_counts(scope, found.id, found.status, headcount, found.hired_count, to)
        .await?
    {
        return Ok(Err(RequisitionRefusal::BadStatus));
    }
    let change = Change {
        action: AuditAction::HeadcountChanged,
        event: Some(HEADCOUNT_CHANGED),
        meta: json!({ "before": before, "after": headcount }),
        payload: told(found, to, headcount, found.hired_count),
        actor: Some(user),
    };
    record(ports, tenant, found.id, change).await?;
    if full {
        filled(ports, tenant, user, found, headcount, found.hired_count).await?;
    }

    Ok(Ok(()))
}

/// Gives back the seat of someone taken on who will not come: removed or let go before their first
/// day. Once for each conversion, which stays as history. A filled requisition goes back to where it
/// stood; one closed or cancelled by hand only counts one less. Call it in the transaction that
/// removes or ends the record.
pub async fn return_seat(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    employee_id: u64,
) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        let Some(conversion) = ports.onboarding().latest_conversion_of(scope, employee_id).await? else {
            return Ok(());
        };
        let id = conversion.requisition_id;
        ports.requisitions().lock(scope, id).await?;
        let Some(found) = ports.requisitions().find(scope, id).await? else {
            return Ok(());
        };
        let now = laravel::now().timestamp();
        if !ports.onboarding().give_seat_back(scope, conversion.id, now).await? {
            return Ok(());
        }
        let hired = found.hired_count.saturating_sub(1);
        let to = match found.status {
            RequisitionStatus::Filled if found.filled_while_held => RequisitionStatus::OnHold,
            RequisitionStatus::Filled => RequisitionStatus::Open,
            other => other,
        };
        if !ports
            .requisitions()
            .set_counts(scope, id, found.status, found.details.headcount, hired, to)
            .await?
        {
            return Err(laravel::Error::msg(
                "the requisition moved while its seat was given back",
            ));
        }
        let change = Change {
            action: AuditAction::SeatReturned,
            event: None,
            meta: json!({ "hired_count": hired, "conversion_id": conversion.id, "status": to }),
            payload: Value::Null,
            actor,
        };

        record(ports, tenant, id, change).await
    })
    .await
}

/// Counts one person hired against a requisition, which fills it with the last one. The
/// conversion of a candidate calls this in its own transaction.
pub async fn register_hire(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        ports.requisitions().lock(scope, id).await?;
        let Some(found) = ports.requisitions().find(scope, id).await? else {
            return Ok(Err(RequisitionRefusal::Unknown));
        };
        if found.hired_count >= found.details.headcount {
            return Ok(Err(RequisitionRefusal::OverHeadcount));
        }
        // Someone picked before it was put on hold or closed is still taken on.
        let recruiting = matches!(found.status, RequisitionStatus::Open | RequisitionStatus::OnHold);
        if !recruiting && found.status != RequisitionStatus::Closed {
            return Ok(Err(RequisitionRefusal::BadStatus));
        }
        let hired = found.hired_count + 1;
        // A closed one stays closed.
        let full = recruiting && hired == found.details.headcount;
        let to = if full { RequisitionStatus::Filled } else { found.status };
        if !ports
            .requisitions()
            .set_counts(scope, id, found.status, found.details.headcount, hired, to)
            .await?
        {
            return Ok(Err(RequisitionRefusal::BadStatus));
        }
        let change = Change {
            action: AuditAction::HireRecorded,
            event: None,
            meta: json!({ "hired_count": hired }),
            payload: Value::Null,
            actor: Some(user),
        };
        record(ports, tenant, id, change).await?;
        if full {
            filled(ports, tenant, user, &found, found.details.headcount, hired).await?;
        }

        Ok(Ok(()))
    })
    .await
}

pub async fn list(
    ports: &impl Ports,
    scope: TenantScope,
    reach: &Reach,
    status: Option<RequisitionStatus>,
) -> laravel::Result<Vec<Requisition>> {
    ports.requisitions().list(scope, reach, status).await
}

/// One requisition, or `None` where there is none within reach.
pub async fn show(
    ports: &impl Ports,
    scope: TenantScope,
    reach: &Reach,
    id: u64,
) -> laravel::Result<Option<Requisition>> {
    Ok(ports
        .requisitions()
        .find(scope, id)
        .await?
        .filter(|found| found.within(reach)))
}
