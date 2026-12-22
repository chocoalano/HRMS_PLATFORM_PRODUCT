//! Asks for changes to someone's employment, has a second person decide them, and brings the record
//! up to each approved one on its day.

use laravel::db;
use laravel::time::civil::Date;
use serde_json::json;

use super::manage_access;
use crate::domains::employees::application::jobs::RevokeAccess;
use crate::domains::employees::application::ports::{Journal, NoShows, Notices, Ports};
use crate::domains::employees::domain::repositories::{EmployeeRepository, EmploymentRepository, HistoryRepository};
use crate::domains::employees::domain::{
    AuditAction, AuditEntry, ChangeRefusal, Employee, EmployeeDetails, EmployeeEvent, EmployeeStatus, EmploymentChange,
    EmploymentTerms, EventName, FieldChange, HistorySource, MovementFacts, Note,
};
use crate::domains::organization::{
    self, Approval, LineKind, NewLine, People as _, Ports as _, StructureRepository as _, manage_reporting,
    manage_structure, prorates, same_name,
};
use crate::shared::auth::User;
use crate::shared::notifications::Aside;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

pub type Outcome = laravel::Result<Result<(), ChangeRefusal>>;

/// How many past decisions the approvals page looks back on.
const RECENT: u64 = 50;

fn today() -> Date {
    tenancy::today()
}

/// The employee's changes, the latest day first.
pub async fn history(
    ports: &impl Ports,
    scope: TenantScope,
    employee: &Employee,
) -> laravel::Result<Vec<EmploymentChange>> {
    ports.employments().of_employee(scope, employee.id).await
}

/// Those waiting for a decision, and the latest ones decided.
pub async fn approvals(
    ports: &impl Ports,
    scope: TenantScope,
) -> laravel::Result<(Vec<EmploymentChange>, Vec<EmploymentChange>)> {
    let pending = ports.employments().pending(scope).await?;
    let decided = ports.employments().decided(scope, RECENT).await?;

    Ok((pending, decided))
}

/// Asks for the change. Nothing on the record moves until a second person approves it.
pub async fn record(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &Employee,
    mut terms: EmploymentTerms,
) -> laravel::Result<Result<EmploymentChange, ChangeRefusal>> {
    let scope = TenantScope::of(tenant);
    if let Some(refusal) = unknown(ports, scope, employee, &mut terms).await? {
        return Ok(Err(refusal));
    }

    db::transaction(async |_| {
        let change = ports
            .employments()
            .add(scope, employee.id, &terms, &actor.sub, Approval::Pending)
            .await?;
        let entry = entry(AuditAction::EmploymentRecorded, employee, &change);
        ports.journal().audit(tenant, Some(actor), entry).await?;
        let title = waiting_title(employee, terms.effective_date);
        // Neither who asked nor who it is about may decide it.
        let aside = Aside {
            sub: &actor.sub,
            account: employee.user_id,
        };
        ports
            .notices()
            .waiting(tenant, employee.id, &waiting_key(change.id), &title, aside)
            .await?;

        Ok(Ok(change))
    })
    .await
}

/// An agreement another system reports. A first one is data and stands at once; a change to one
/// waits for a second person like any other.
pub async fn report(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &Employee,
    terms: EmploymentTerms,
) -> Outcome {
    let scope = TenantScope::of(tenant);
    let known = ports.employments().of_employee(scope, employee.id).await?;
    // A refused one counts: reporting it again must not get round the person who refused it.
    if known.iter().any(|change| change.cancelled_at.is_none()) {
        let asked = record(ports, tenant, actor, employee, terms).await?;
        return Ok(asked.map(|_| ()));
    }

    let revocation = db::transaction(async |_| {
        let change = ports
            .employments()
            .add(scope, employee.id, &terms, &actor.sub, Approval::Approved)
            .await?;
        let entry = entry(AuditAction::EmploymentRecorded, employee, &change);
        ports.journal().audit(tenant, Some(actor), entry).await?;
        if terms.effective_date <= today() {
            return apply(ports, tenant, Some(actor), &mut employee.clone(), &change).await;
        }

        Ok(None)
    })
    .await?;
    manage_access::send(ports, revocation).await;

    Ok(Ok(()))
}

/// Approves or turns down a pending change. Whoever asked for it, and whoever it is about, can't.
/// An approved one whose day has come reaches the record at once.
pub async fn decide(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    change_id: u64,
    approve: bool,
    note: Option<&str>,
) -> Outcome {
    let scope = TenantScope::of(tenant);

    let decided = db::transaction(async |_| {
        // Decisions of a tenant take turns, so two can't both find the same change pending.
        ports.organization().structure().lock(scope).await?;
        let change = ports.employments().find(scope, change_id).await?;
        let Some(change) = change else {
            return Ok(Err(ChangeRefusal::NotFound));
        };
        if !change.is_pending() {
            return Ok(Err(ChangeRefusal::NotPending));
        }
        if change.recorded_by_sub == actor.sub {
            return Ok(Err(ChangeRefusal::OwnProposal));
        }
        let Some(mut employee) = ports.employees().find(scope, change.employee_id).await? else {
            return Ok(Err(ChangeRefusal::NotFound));
        };
        if employee.user_id == Some(actor.id) {
            return Ok(Err(ChangeRefusal::OwnRecord));
        }

        if !approve {
            ports
                .employments()
                .decide(scope, change.id, Approval::Rejected, &actor.sub, note, None)
                .await?;
            let entry = entry(AuditAction::EmploymentRejected, &employee, &change);
            ports.journal().audit(tenant, Some(actor), entry).await?;
            ports.notices().settled(tenant, &waiting_key(change.id)).await?;
            let outcome = format!("ditolak: {}", note.unwrap_or_default());
            answer(ports, tenant, &change, &employee, &outcome).await?;

            return Ok(Ok(None));
        }

        // What was there when it was asked for may be gone now.
        let mut terms = change.terms.clone();
        if let Some(refusal) = unknown(ports, scope, &employee, &mut terms).await? {
            return Ok(Err(refusal));
        }
        if let Some(manager) = terms.manager_id {
            let line = NewLine {
                employee_id: employee.id,
                manager_id: Some(manager),
                kind: LineKind::Primary,
                effective_from: terms.effective_date,
                reason: terms.reason.clone(),
            };
            let added =
                manage_reporting::add_approved(ports.organization(), tenant, actor, &change.recorded_by_sub, line)
                    .await?;
            if let Err(refusal) = added {
                return Ok(Err(ChangeRefusal::Manager(refusal)));
            }
        }

        let route = manage_reporting::route_for(ports.organization(), scope, employee.id, terms.effective_date).await?;
        let snapshot = serde_json::to_string(&route)?;
        ports
            .employments()
            .decide(scope, change.id, Approval::Approved, &actor.sub, note, Some(&snapshot))
            .await?;
        let entry = entry(AuditAction::EmploymentApproved, &employee, &change);
        ports.journal().audit(tenant, Some(actor), entry).await?;
        ports.notices().settled(tenant, &waiting_key(change.id)).await?;
        answer(ports, tenant, &change, &employee, "disetujui.").await?;
        let cutoff = manage_reporting::pay_cutoff(ports.organization(), scope).await?;
        let event = movement_event(&employee, &terms, false, cutoff);
        ports.journal().publish(tenant, Some(actor), event).await?;
        if terms.effective_date <= today() {
            return apply(ports, tenant, Some(actor), &mut employee, &change).await.map(Ok);
        }

        Ok(Ok(None))
    })
    .await?;

    match decided {
        Ok(revocation) => {
            manage_access::send(ports, revocation).await;

            Ok(Ok(()))
        }
        Err(refusal) => Ok(Err(refusal)),
    }
}

/// Cancels a change still waiting, one of the employee's. An approved one takes back the reporting
/// line it drew, and tells those who were told it was coming.
pub async fn cancel(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &Employee,
    change_id: u64,
    reason: &str,
) -> Outcome {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.organization().structure().lock(scope).await?;
        let change = ports.employments().find(scope, change_id).await?;
        let Some(change) = change.filter(|change| change.employee_id == employee.id && change.is_waiting()) else {
            return Ok(Err(ChangeRefusal::NotFound));
        };
        let approved = change.approval == Approval::Approved;
        // Otherwise one person could undo what took two.
        if approved && change.terms.movement.ends().is_some() && change.recorded_by_sub == actor.sub {
            return Ok(Err(ChangeRefusal::OwnCancellation));
        }
        let line = change.terms.manager_id.filter(|_| approved).map(|manager| NewLine {
            employee_id: employee.id,
            manager_id: Some(manager),
            kind: LineKind::Primary,
            effective_from: change.terms.effective_date,
            reason: change.terms.reason.clone(),
        });
        // Whether it can be taken back is settled before anything is written.
        let withdrawal = match &line {
            Some(line) => {
                manage_reporting::withdrawal(ports.organization(), scope, &change.recorded_by_sub, line).await?
            }
            None => Ok(None),
        };
        let withdrawal = match withdrawal {
            Ok(withdrawal) => withdrawal,
            Err(refusal) => return Ok(Err(ChangeRefusal::Manager(refusal))),
        };
        if !ports.employments().cancel(scope, change_id, reason).await? {
            return Ok(Err(ChangeRefusal::NotFound));
        }
        if let Some(withdrawal) = withdrawal {
            manage_reporting::withdraw(ports.organization(), tenant, actor, withdrawal).await?;
        }
        let entry = AuditEntry {
            action: AuditAction::EmploymentChangeCancelled,
            subject: employee.employee_number.clone(),
            meta: json!({ "change": change_id }),
            before: None,
            after: None,
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        ports.notices().settled(tenant, &waiting_key(change_id)).await?;
        if approved {
            let cutoff = manage_reporting::pay_cutoff(ports.organization(), scope).await?;
            let event = movement_event(employee, &change.terms, true, cutoff);
            ports.journal().publish(tenant, Some(actor), event).await?;
        }

        Ok(Ok(()))
    })
    .await
}

/// Applies every approved change of the tenant whose day has come. One whose employee has been
/// deleted is only marked, so that it stops waiting. Says how many were dealt with.
pub async fn apply_due(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<u64> {
    let scope = TenantScope::of(tenant);
    let mut applied = 0;

    for change in ports.employments().due(scope, today()).await? {
        let revocation = db::transaction(
            async |_| match ports.employees().find(scope, change.employee_id).await? {
                Some(mut employee) => apply(ports, tenant, None, &mut employee, &change).await,
                None => {
                    ports.employments().mark_applied(scope, change.id).await?;

                    Ok(None)
                }
            },
        )
        .await?;
        manage_access::send(ports, revocation).await;
        applied += 1;
    }

    Ok(applied)
}

/// Asks whoever may decide only since it was recorded, and brings up again what has waited past
/// the queue's limit.
pub async fn chase(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    for change in ports.employments().pending(scope).await? {
        let Some(employee) = ports.employees().find(scope, change.employee_id).await? else {
            continue;
        };
        let key = waiting_key(change.id);
        let title = waiting_title(&employee, change.terms.effective_date);
        let aside = || Aside {
            sub: &change.recorded_by_sub,
            account: employee.user_id,
        };
        ports
            .notices()
            .waiting(tenant, employee.id, &key, &title, aside())
            .await?;
        if let Some(again) = ports.notices().due(tenant, "employment", &key).await? {
            let title = again.title(&title);
            ports
                .notices()
                .waiting(tenant, employee.id, &again.key, &title, aside())
                .await?;
        }
    }

    Ok(())
}

/// Tells whoever recorded the change what became of it.
async fn answer(
    ports: &impl Ports,
    tenant: &Tenant,
    change: &EmploymentChange,
    employee: &Employee,
    outcome: &str,
) -> laravel::Result<()> {
    let key = format!("{}:done", waiting_key(change.id));
    let title = format!(
        "Perubahan kerja {} ({}) {outcome}",
        employee.full_name, employee.employee_number
    );

    ports
        .notices()
        .in_app(
            tenant,
            &change.recorded_by_sub,
            &key,
            &title,
            Some("/employment-approvals#decided"),
        )
        .await
}

fn waiting_title(employee: &Employee, from: Date) -> String {
    format!(
        "Perubahan kerja {} ({}) menunggu persetujuan, berlaku {}.",
        employee.full_name,
        employee.employee_number,
        from.strftime("%d-%m-%Y")
    )
}

/// The key a pending change is told under.
fn waiting_key(change_id: u64) -> String {
    format!("approval:employment:{change_id}")
}

/// What the terms name that isn't there. A company that keeps departments or positions takes only
/// those. Fills in the branch's name.
async fn unknown(
    ports: &impl Ports,
    scope: TenantScope,
    employee: &Employee,
    terms: &mut EmploymentTerms,
) -> laravel::Result<Option<ChangeRefusal>> {
    let organization: &organization::OrganizationPorts = ports.organization();
    if let Some(department) = &terms.department {
        let kept = manage_structure::departments(organization, scope).await?;
        if !kept.is_empty() && !kept.iter().any(|one| same_name(&one.name, department)) {
            return Ok(Some(ChangeRefusal::UnknownDepartment));
        }
    }
    if let Some(position) = &terms.position {
        let kept = manage_structure::positions(organization, scope).await?;
        if !kept.is_empty() && !kept.iter().any(|one| same_name(&one.title, position)) {
            return Ok(Some(ChangeRefusal::UnknownPosition));
        }
    }
    if let Some(id) = terms.branch_id {
        let branches = manage_structure::branches(organization).await?;
        let Some(branch) = branches.into_iter().find(|branch| branch.id == id) else {
            return Ok(Some(ChangeRefusal::UnknownBranch));
        };
        terms.branch = Some(branch.name);
    }
    if let Some(manager) = terms.manager_id {
        let people = organization.people().all(scope).await?;
        let there = people.iter().any(|person| person.id == manager && !person.has_left);
        if !there || manager == employee.id {
            return Ok(Some(ChangeRefusal::UnknownManager));
        }
    }

    Ok(None)
}

/// What payroll and the rest hear of an approved change, or of its being taken back.
fn movement_event(employee: &Employee, terms: &EmploymentTerms, cancelled: bool, cutoff: Option<u8>) -> EmployeeEvent {
    let mut event = EmployeeEvent::new(EventName::Movement, employee, Vec::new());
    event.movement = Some(MovementFacts {
        movement: terms.movement,
        effective_date: terms.effective_date,
        prorate: prorates(terms.effective_date, cutoff),
        affects_salary: terms.affects_salary,
        cancelled,
    });

    event
}

fn entry(action: AuditAction, employee: &Employee, change: &EmploymentChange) -> AuditEntry {
    let mut meta = json!({
        "change": change.id,
        "movement": change.terms.movement,
        "employment_type": change.terms.employment_type,
        "effective_date": change.terms.effective_date.to_string(),
    });
    marked(&mut meta, change);

    AuditEntry {
        action,
        subject: employee.employee_number.clone(),
        meta,
        before: None,
        after: None,
    }
}

/// Says in the audit trail that HR marked the person as never having come to work.
fn marked(meta: &mut serde_json::Value, change: &EmploymentChange) {
    if change.terms.never_started {
        meta["never_started"] = json!(true);
    }
}

/// Marks the change applied and moves what it names onto the record, unless one already in
/// overtakes it. Call it inside a transaction, and send what it returns once that has
/// committed.
pub(super) async fn apply(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    employee: &mut Employee,
    change: &EmploymentChange,
) -> laravel::Result<Option<RevokeAccess>> {
    let scope = TenantScope::of(tenant);
    // Another run got there first, or it was cancelled meanwhile.
    if !ports.employments().mark_applied(scope, change.id).await? {
        return Ok(None);
    }
    let changes = ports.employments().of_employee(scope, employee.id).await?;
    if changes.iter().any(|other| other.overtakes(change)) {
        return Ok(None);
    }

    let before = employee.clone();
    let mut details = EmployeeDetails::from(&before);
    if let Some(position) = &change.terms.position {
        details.position = Some(position.clone());
    }
    if let Some(department) = &change.terms.department {
        details.department = Some(department.clone());
    }
    if let Some(status) = change.terms.movement.ends() {
        details.status = status;
    }
    let mut fields = details.changes(&before);
    let branch = change
        .terms
        .branch_id
        .zip(change.terms.branch.as_deref())
        .filter(|(id, _)| before.branch_id != Some(*id));
    if fields.is_empty() && branch.is_none() {
        return Ok(None);
    }

    ports.employees().save(scope, employee, &details).await?;
    if let Some((id, name)) = branch {
        ports.employees().place(scope, employee, id, name).await?;
        fields.push("branch");
    }
    let mut meta = json!({ "fields": fields, "change": change.id });
    marked(&mut meta, change);
    let entry = AuditEntry {
        action: AuditAction::Updated,
        subject: employee.employee_number.clone(),
        meta,
        before: Some(before.snapshot()),
        after: Some(employee.snapshot()),
    };
    ports.journal().audit(tenant, actor, entry).await?;
    let note = Note {
        reason: change.terms.reason.clone(),
        effective_date: change.terms.effective_date,
        source: match actor {
            Some(_) => HistorySource::Form,
            None => HistorySource::System,
        },
    };
    let changes = FieldChange::between(Some(&before.snapshot()), &employee.snapshot(), &fields);
    let actor_sub = actor.map(|actor| actor.sub.as_str());
    ports
        .history()
        .add(scope, employee.id, &changes, &note, actor_sub)
        .await?;
    let name = EventName::of_change(before.status, employee.status);
    let event = EmployeeEvent::new(name, employee, fields);
    ports.journal().publish(tenant, actor, event).await?;
    // The mark is HR's word, for someone already working as for someone still to come.
    if employee.status.has_left() && (before.status == EmployeeStatus::Incoming || change.terms.never_started) {
        ports.no_shows().never_started(tenant, actor, employee.id).await?;
    }
    // What the system applies is on behalf of whoever asked for it.
    let actor_sub = actor_sub.unwrap_or(&change.recorded_by_sub);
    manage_access::follow(ports, tenant, &before, employee, actor_sub).await
}
