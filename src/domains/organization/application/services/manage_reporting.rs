//! Proposing who reports to whom, deciding it as a second person, and reading it back.

use laravel::db;
use laravel::time::civil::Date;
use serde_json::json;

use crate::domains::organization::application::ports::{Journal, Notices, PayCalendar, People, Ports};
use crate::domains::organization::domain::repositories::{ReportingRepository, StructureRepository};
use crate::domains::organization::domain::{
    Approval, AuditAction, AuditEntry, LINE_CHANGED, LineKind, LineRefusal, NewLine, Person, ReportingLine, Route,
    holds_until, prorates, reporting_to, route, would_cycle,
};
use crate::shared::auth::User;
use crate::shared::notifications::Aside;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

pub type Outcome = laravel::Result<Result<(), LineRefusal>>;

/// Payroll's cut-off day, which says what splits a pay period.
pub async fn pay_cutoff(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Option<u8>> {
    ports.pay().cutoff_day(scope).await
}

pub async fn lines(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<ReportingLine>> {
    ports.reporting().lines(scope).await
}

/// How many who are still here report to this person, today or from a later day.
pub async fn reports_of(ports: &impl Ports, scope: TenantScope, manager_id: u64) -> laravel::Result<usize> {
    let lines = lines(ports, scope).await?;
    let reports = reporting_to(&lines, manager_id, tenancy::today());
    let people = ports.people().all(scope).await?;

    Ok(people
        .iter()
        .filter(|person| !person.has_left && reports.contains(&person.id))
        .count())
}

/// The lines waiting for a second person.
pub async fn pending(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<ReportingLine>> {
    let mut lines = lines(ports, scope).await?;
    lines.retain(|line| line.approval == Approval::Pending);

    Ok(lines)
}

/// Who would approve for the employee, as the structure stands on the day.
pub async fn route_for(ports: &impl Ports, scope: TenantScope, employee_id: u64, day: Date) -> laravel::Result<Route> {
    let lines = ports.reporting().lines(scope).await?;
    let delegations = ports.reporting().delegations(scope).await?;
    let people = ports.people().all(scope).await?;

    Ok(route(&lines, &delegations, &people, employee_id, day))
}

pub async fn propose(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    line: NewLine,
) -> laravel::Result<Result<ReportingLine, LineRefusal>> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.structure().lock(scope).await?;
        let lines = ports.reporting().lines(scope).await?;
        let people = ports.people().all(scope).await?;
        if let Some(refusal) = line_refusal(&lines, &people, &line) {
            return Ok(Err(refusal));
        }
        let waiting = lines.iter().any(|kept| {
            kept.approval == Approval::Pending
                && (kept.employee_id, kept.manager_id, kept.kind, kept.effective_from)
                    == (line.employee_id, line.manager_id, line.kind, line.effective_from)
        });
        if waiting {
            return Ok(Err(LineRefusal::Duplicate));
        }

        let prorate = prorates(line.effective_from, pay_cutoff(ports, scope).await?);
        let kept = ports.reporting().add_line(scope, &line, &actor.sub, prorate).await?;
        journal(ports, tenant, actor, AuditAction::LineProposed, &kept).await?;
        if let Some(about) = people.iter().find(|person| person.id == kept.employee_id) {
            let title = waiting_title(about, kept.effective_from);
            // Neither who proposed it nor who it is about may decide it.
            let aside = Aside {
                sub: &actor.sub,
                account: about.user_id,
            };
            ports
                .notices()
                .waiting(tenant, about.id, &waiting_key(kept.id), &title, aside)
                .await?;
        }

        Ok(Ok(kept))
    })
    .await
}

/// Approves or turns down a waiting line. Whoever proposed it, and whoever it is about, can't.
pub async fn decide(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    approve: bool,
    note: Option<&str>,
) -> Outcome {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.structure().lock(scope).await?;
        let lines = ports.reporting().lines(scope).await?;
        let Some(line) = lines.iter().find(|line| line.id == id) else {
            return Ok(Err(LineRefusal::NotFound));
        };
        if line.approval != Approval::Pending {
            return Ok(Err(LineRefusal::NotPending));
        }
        if line.recorded_by_sub == actor.sub {
            return Ok(Err(LineRefusal::OwnProposal));
        }
        let people = ports.people().all(scope).await?;
        if people
            .iter()
            .any(|person| person.id == line.employee_id && person.user_id == Some(actor.id))
        {
            return Ok(Err(LineRefusal::OwnRecord));
        }
        if !approve {
            ports
                .reporting()
                .decide_line(scope, id, Approval::Rejected, None, &actor.sub, note)
                .await?;
            journal(ports, tenant, actor, AuditAction::LineRejected, line).await?;
            ports.notices().settled(tenant, &waiting_key(line.id)).await?;
            let outcome = note.map_or_else(|| "ditolak.".to_owned(), |why| format!("ditolak: {why}"));
            answer(ports, tenant, line, &people, &outcome).await?;

            return Ok(Ok(()));
        }

        // What held when it was proposed may not hold now.
        let proposed = NewLine {
            employee_id: line.employee_id,
            manager_id: line.manager_id,
            kind: line.kind,
            effective_from: line.effective_from,
            reason: line.reason.clone(),
        };
        if let Some(refusal) = line_refusal(&lines, &people, &proposed) {
            return Ok(Err(refusal));
        }
        approve_line(ports, scope, &lines, line, &actor.sub, note).await?;
        journal(ports, tenant, actor, AuditAction::LineApproved, line).await?;
        ports.notices().settled(tenant, &waiting_key(line.id)).await?;
        answer(ports, tenant, line, &people, "disetujui.").await?;
        announce(ports, tenant, actor, line).await?;

        Ok(Ok(()))
    })
    .await
}

/// A line that another approval already covers, such as a movement's new manager. `proposer` is who
/// asked for it, `actor` who approved. Call it inside that approval's transaction.
pub async fn add_approved(ports: &impl Ports, tenant: &Tenant, actor: &User, proposer: &str, line: NewLine) -> Outcome {
    let scope = TenantScope::of(tenant);
    ports.structure().lock(scope).await?;
    let lines = ports.reporting().lines(scope).await?;
    let people = ports.people().all(scope).await?;
    match line_refusal(&lines, &people, &line) {
        // Already so: there is nothing to write.
        Some(LineRefusal::Duplicate) => return Ok(Ok(())),
        Some(refusal) => return Ok(Err(refusal)),
        None => {}
    }
    let prorate = prorates(line.effective_from, pay_cutoff(ports, scope).await?);
    let kept = ports.reporting().add_line(scope, &line, proposer, prorate).await?;
    approve_line(ports, scope, &lines, &kept, &actor.sub, None).await?;
    journal(ports, tenant, actor, AuditAction::LineApproved, &kept).await?;
    announce(ports, tenant, actor, &kept).await?;

    Ok(Ok(()))
}

/// A line an approval drew that is to be taken back, and the last day each line it replaced holds
/// again.
pub struct Withdrawal {
    line: ReportingLine,
    reopened: Vec<(u64, Option<Date>)>,
}

/// How to undo what `add_approved` wrote for this line, or why that can no longer be done. Writes
/// nothing. `None` when it wrote none. Call it inside the transaction that holds the structure lock.
pub async fn withdrawal(
    ports: &impl Ports,
    scope: TenantScope,
    proposer: &str,
    proposed: &NewLine,
) -> laravel::Result<Result<Option<Withdrawal>, LineRefusal>> {
    let mut lines = ports.reporting().lines(scope).await?;
    let found = lines.iter().position(|line| {
        line.approval == Approval::Approved
            && (line.employee_id, line.manager_id, line.kind, line.effective_from)
                == (
                    proposed.employee_id,
                    proposed.manager_id,
                    proposed.kind,
                    proposed.effective_from,
                )
            && line.recorded_by_sub == proposer
            && line.reason == proposed.reason
    });
    let Some(found) = found else {
        return Ok(Ok(None));
    };
    let line = lines.remove(found);
    let before = line.effective_from.yesterday()?;
    let replaced: Vec<&ReportingLine> = lines
        .iter()
        .filter(|kept| {
            kept.employee_id == line.employee_id
                && kept.kind == LineKind::Primary
                && kept.approval == Approval::Approved
                && kept.effective_from <= line.effective_from
                && kept.effective_to == Some(before)
        })
        .collect();
    let above = replaced
        .iter()
        .max_by_key(|kept| (kept.effective_from, kept.id))
        .and_then(|kept| kept.manager_id);
    if above.is_some_and(|manager| would_cycle(&lines, line.employee_id, manager, line.effective_from)) {
        return Ok(Err(LineRefusal::Cycle));
    }
    let reopened = replaced
        .iter()
        .map(|kept| (kept.id, holds_until(&lines, kept.employee_id, kept.effective_from)))
        .collect();

    Ok(Ok(Some(Withdrawal { line, reopened })))
}

/// Takes the line back. Call it in the same transaction as `withdrawal`.
pub async fn withdraw(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    withdrawal: Withdrawal,
) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let Withdrawal { line, reopened } = withdrawal;
    ports
        .reporting()
        .decide_line(
            scope,
            line.id,
            Approval::Rejected,
            None,
            &actor.sub,
            Some("Dibatalkan bersama perubahan kerja"),
        )
        .await?;
    for (id, until) in reopened {
        ports.reporting().set_until(scope, id, until).await?;
    }
    journal(ports, tenant, actor, AuditAction::LineWithdrawn, &line).await?;

    announce(ports, tenant, actor, &line).await
}

/// Ends a dotted line on its last day.
pub async fn end_matrix(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    last: Date,
    reason: &str,
) -> Outcome {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.structure().lock(scope).await?;
        let lines = ports.reporting().lines(scope).await?;
        let Some(line) = lines
            .iter()
            .find(|line| line.id == id && line.approval == Approval::Approved)
        else {
            return Ok(Err(LineRefusal::NotFound));
        };
        if line.kind != LineKind::Matrix {
            return Ok(Err(LineRefusal::NotMatrix));
        }
        if last < line.effective_from || line.effective_to.is_some_and(|ended| ended <= last) {
            return Ok(Err(LineRefusal::BadPeriod));
        }
        ports.reporting().set_until(scope, id, Some(last)).await?;
        let entry = AuditEntry {
            action: AuditAction::LineEnded,
            subject: format!("employee:{}", line.employee_id),
            meta: json!({ "line": id, "last_day": last.to_string(), "reason": reason }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        announce(ports, tenant, actor, line).await?;

        Ok(Ok(()))
    })
    .await
}

/// Asks whoever may decide only since it was proposed, and brings up again what has waited past
/// the queue's limit.
pub async fn chase(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let people = ports.people().all(scope).await?;
    for line in pending(ports, scope).await? {
        let Some(about) = people.iter().find(|person| person.id == line.employee_id) else {
            continue;
        };
        let key = waiting_key(line.id);
        let title = waiting_title(about, line.effective_from);
        let aside = || Aside {
            sub: &line.recorded_by_sub,
            account: about.user_id,
        };
        ports.notices().waiting(tenant, about.id, &key, &title, aside()).await?;
        if let Some(again) = ports.notices().due(tenant, "reporting_line", &key).await? {
            let title = again.title(&title);
            ports
                .notices()
                .waiting(tenant, about.id, &again.key, &title, aside())
                .await?;
        }
    }

    Ok(())
}

/// Tells whoever proposed the line what became of it.
async fn answer(
    ports: &impl Ports,
    tenant: &Tenant,
    line: &ReportingLine,
    people: &[Person],
    outcome: &str,
) -> laravel::Result<()> {
    let Some(about) = people.iter().find(|person| person.id == line.employee_id) else {
        return Ok(());
    };
    let key = format!("{}:done", waiting_key(line.id));
    let title = format!("Usulan atasan untuk {} ({}) {outcome}", about.name, about.number);

    ports
        .notices()
        .answered(tenant, &line.recorded_by_sub, &key, &title)
        .await
}

fn waiting_title(about: &Person, from: Date) -> String {
    format!(
        "Usulan atasan untuk {} ({}) menunggu persetujuan, berlaku {}.",
        about.name,
        about.number,
        from.strftime("%d-%m-%Y")
    )
}

/// The key a proposed line is told under.
fn waiting_key(line_id: u64) -> String {
    format!("approval:line:{line_id}")
}

/// Why the line can't stand beside the approved ones.
fn line_refusal(lines: &[ReportingLine], people: &[Person], line: &NewLine) -> Option<LineRefusal> {
    let here = |id: u64| people.iter().any(|person| person.id == id && !person.has_left);
    if !here(line.employee_id) {
        return Some(LineRefusal::EmployeeGone);
    }
    let Some(manager) = line.manager_id else {
        return (line.kind == LineKind::Matrix).then_some(LineRefusal::ManagerMissing);
    };
    if manager == line.employee_id {
        return Some(LineRefusal::Itself);
    }
    if !here(manager) {
        return Some(LineRefusal::ManagerGone);
    }
    let already = lines.iter().any(|kept| {
        kept.employee_id == line.employee_id
            && kept.kind == line.kind
            && kept.manager_id == Some(manager)
            && kept.holds_on(line.effective_from)
    });
    if already {
        return Some(LineRefusal::Duplicate);
    }

    (line.kind == LineKind::Primary && would_cycle(lines, line.employee_id, manager, line.effective_from))
        .then_some(LineRefusal::Cycle)
}

/// Approves the line and, for a primary one, ends what it takes over from. Nothing is deleted: a
/// line replaced on its first day is left holding no day at all.
async fn approve_line(
    ports: &impl Ports,
    scope: TenantScope,
    lines: &[ReportingLine],
    line: &ReportingLine,
    decided_by: &str,
    note: Option<&str>,
) -> laravel::Result<()> {
    let mut until = None;
    if line.kind == LineKind::Primary {
        until = holds_until(lines, line.employee_id, line.effective_from);
        let before = line.effective_from.yesterday()?;
        let overlapped = lines.iter().filter(|kept| {
            kept.id != line.id
                && kept.employee_id == line.employee_id
                && kept.kind == LineKind::Primary
                && kept.approval == Approval::Approved
                && kept.effective_from <= line.effective_from
                && kept.effective_to.is_none_or(|last| last >= line.effective_from)
        });
        for kept in overlapped {
            ports.reporting().set_until(scope, kept.id, Some(before)).await?;
        }
    }

    ports
        .reporting()
        .decide_line(scope, line.id, Approval::Approved, until, decided_by, note)
        .await
}

async fn journal(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    action: AuditAction,
    line: &ReportingLine,
) -> laravel::Result<()> {
    let entry = AuditEntry {
        action,
        subject: format!("employee:{}", line.employee_id),
        meta: json!({
            "line": line.id,
            "kind": line.kind,
            "manager": line.manager_id,
            "effective_from": line.effective_from.to_string(),
        }),
    };

    ports.journal().audit(tenant, Some(actor), entry).await
}

async fn announce(ports: &impl Ports, tenant: &Tenant, actor: &User, line: &ReportingLine) -> laravel::Result<()> {
    let subject = format!("employee:{}", line.employee_id);
    let payload = json!({
        "employee_id": line.employee_id,
        "kind": line.kind,
        "effective_date": line.effective_from.to_string(),
        "prorate": line.prorate,
    });

    ports
        .journal()
        .publish(tenant, Some(actor), LINE_CHANGED, &subject, payload)
        .await
}
