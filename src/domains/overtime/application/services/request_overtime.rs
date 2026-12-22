//! Asking for overtime, answering it, and what of it is to be paid.

use std::collections::HashMap;

use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde_json::json;

use crate::domains::approvals::{Actor, ApprovalRefusal, Check, Reply, State, Subject, Submission, run_approvals};
use crate::domains::organization::{
    PayCalendar as _, People as _, Person, Ports as _, manage_delegations, manage_structure, same_name,
};
use crate::domains::overtime::application::commands::Asking;
use crate::domains::overtime::application::ports::{Attendance, Journal, Ports};
use crate::domains::overtime::domain::repositories::OvertimeRepository;
use crate::domains::overtime::domain::{
    AHEAD_DAYS, APPROVED, AuditAction, AuditEntry, BACKDATE_DAYS, CANCELLED, DAY_MINUTES, DayType, Flag,
    OvertimeRefusal, OvertimeRequest, OvertimeRules, OvertimeStatus, REJECTED, REQUESTED, WEEK_MINUTES, counted,
    day_type, limit_refusal, minutes_between, weighted_half_minutes,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::branch_access;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, OvertimeRefusal>>;

pub async fn rules(ports: &impl Ports, scope: TenantScope) -> laravel::Result<OvertimeRules> {
    ports.overtime().rules(scope).await
}

pub async fn save_rules(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    rules: OvertimeRules,
) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        ports.overtime().save_rules(scope, rules).await?;
        let entry = AuditEntry {
            action: AuditAction::RulesSaved,
            subject: "overtime_rules".to_owned(),
            meta: json!({ "exempt_from_level": rules.exempt_from_level }),
        };

        ports.journal().audit(tenant, Some(actor), entry).await
    })
    .await
}

/// Whether the person's position earns no overtime.
pub async fn is_exempt(ports: &impl Ports, scope: TenantScope, person: &Person) -> laravel::Result<bool> {
    let Some(from) = ports.overtime().rules(scope).await?.exempt_from_level else {
        return Ok(false);
    };
    let Some(title) = person.position.as_deref() else {
        return Ok(false);
    };
    let positions = manage_structure::positions(ports.organization(), scope).await?;

    Ok(positions
        .iter()
        .any(|position| same_name(&position.title, title) && position.level >= from))
}

pub async fn request(ports: &impl Ports, tenant: &Tenant, actor: &User, asked: Asking) -> Done<OvertimeRequest> {
    let scope = TenantScope::of(tenant);
    let Some(person) = manage_delegations::person_of(ports.organization(), scope, actor.id).await? else {
        return Ok(Err(OvertimeRefusal::NoRecord));
    };
    if is_exempt(ports, scope, &person).await? {
        return Ok(Err(OvertimeRefusal::Exempt));
    }
    let today = ports.attendance().today(scope, person.id).await?;
    if asked.work_date < today.checked_sub(BACKDATE_DAYS.days())? {
        return Ok(Err(OvertimeRefusal::TooOld));
    }
    if asked.work_date > today.checked_add(AHEAD_DAYS.days())? {
        return Ok(Err(OvertimeRefusal::TooFar));
    }
    let minutes = minutes_between(asked.start_minute, asked.end_minute);
    if minutes == 0 {
        return Ok(Err(OvertimeRefusal::BadTime));
    }
    let monday = asked
        .work_date
        .checked_sub(i64::from(asked.work_date.weekday().to_monday_zero_offset()).days())?;
    let sunday = monday.checked_add(6.days())?;
    // A day either side, for stretches that run past midnight.
    let (before, after) = (monday.checked_sub(1.day())?, sunday.checked_add(1.day())?);
    let week_days = ports.attendance().week_days(scope).await?;
    let kinds: HashMap<Date, DayType> = ports
        .attendance()
        .day_kinds(scope, person.id, before, after)
        .await?
        .into_iter()
        .map(|(day, kind)| (day, day_type(kind, day, week_days)))
        .collect();
    let kind = kinds.get(&asked.work_date).copied().unwrap_or(DayType::Workday);
    let seen = ports
        .attendance()
        .seen(scope, person.id, asked.work_date, asked.start_minute, minutes)
        .await?;
    let inside_shift = seen.shifts.iter().any(|&(day, start, end)| {
        kinds.get(&day) == Some(&DayType::Workday) && seen.window.0 < end && start < seen.window.1
    });
    if inside_shift {
        return Ok(Err(OvertimeRefusal::InsideShift));
    }

    laravel::db::transaction(async |_| {
        ports.overtime().lock(scope, person.id).await?;
        if ports
            .organization()
            .pay()
            .closed(scope, asked.work_date, asked.work_date)
            .await?
        {
            return Ok(Err(OvertimeRefusal::PeriodClosed));
        }
        let around = ports.overtime().between(scope, before, after).await?;
        let held: Vec<&OvertimeRequest> = around
            .iter()
            .filter(|one| {
                one.employee_id == person.id && matches!(one.status, OvertimeStatus::Pending | OvertimeStatus::Approved)
            })
            .collect();
        let span = |day: Date, start: u16, end: u16| -> laravel::Result<(i64, i64)> {
            let from = i64::from(monday.until(day)?.get_days()) * 24 * 60 + i64::from(start);

            Ok((from, from + i64::from(minutes_between(start, end))))
        };
        let (start, end) = span(asked.work_date, asked.start_minute, asked.end_minute)?;
        for one in &held {
            let (other_start, other_end) = span(one.work_date, one.start_minute, one.end_minute)?;
            if start < other_end && other_start < end {
                return Ok(Err(OvertimeRefusal::Overlaps));
            }
        }
        let worked = held.iter().filter(|one| {
            one.work_date >= monday && one.work_date <= sunday && kinds.get(&one.work_date) == Some(&DayType::Workday)
        });
        let same_week: u32 = worked
            .clone()
            .map(|one| minutes_between(one.start_minute, one.end_minute))
            .sum();
        let same_day: u32 = worked
            .filter(|one| one.work_date == asked.work_date)
            .map(|one| minutes_between(one.start_minute, one.end_minute))
            .sum();
        if let Some(refusal) = limit_refusal(kind, minutes, same_day, same_week) {
            return Ok(Err(refusal));
        }
        let mut checks = hours_checks(kind, minutes, same_day, same_week);
        checks.push(notice_given(today, asked.work_date)?);
        let made = ports
            .overtime()
            .add(
                scope,
                OvertimeRequest {
                    id: 0,
                    employee_id: person.id,
                    work_date: asked.work_date,
                    start_minute: asked.start_minute,
                    end_minute: asked.end_minute,
                    reason: asked.reason.trim().to_owned(),
                    status: OvertimeStatus::Pending,
                    requested_by_sub: actor.sub.clone(),
                    created_at: laravel::now().timestamp(),
                },
            )
            .await?;
        let window = format!("{}–{}", clock(made.start_minute), clock(made.end_minute));
        let submission = Submission {
            subject: Subject::Overtime,
            subject_id: made.id,
            employee_id: person.id,
            requested_by_sub: actor.sub.clone(),
            title: format!("Lembur {}", person.name),
            detail: format!(
                "{} {window} · {} · {}",
                made.work_date.strftime("%d/%m/%Y"),
                spoken(minutes),
                made.reason
            ),
            evidence_url: None,
            checks,
            adjustable: None,
        };
        run_approvals::submit(ports.approvals(), tenant, actor, submission).await?;
        let entry = AuditEntry {
            action: AuditAction::Requested,
            subject: format!("overtime_request:{}", made.id),
            meta: json!({
                "employee_id": person.id,
                "work_date": made.work_date.to_string(),
                "window": window,
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        announce(ports, tenant, Some(actor), REQUESTED, &made, None).await?;

        Ok(Ok(made))
    })
    .await
}

/// The hours against the limits, which hold on working days only.
fn hours_checks(day: DayType, minutes: u32, same_day: u32, same_week: u32) -> Vec<Check> {
    if !matches!(day, DayType::Workday) {
        let value = format!("{} pada hari libur, tanpa batas jam", spoken(minutes));

        return vec![Check::new("Jam lembur", value, true)];
    }
    let against = |label: &str, held: u32, limit: u32| {
        let value = format!("{} dari paling banyak {}", spoken(held + minutes), spoken(limit));

        Check::new(label, value, true)
    };

    vec![
        against("Jam pada hari itu", same_day, DAY_MINUTES),
        against("Jam pada minggu itu", same_week, WEEK_MINUTES),
    ]
}

/// How long before the day worked it was asked.
fn notice_given(today: Date, work_date: Date) -> laravel::Result<Check> {
    let ahead = today.until(work_date)?.get_days();
    let value = match ahead {
        1.. => format!("{ahead} hari sebelumnya"),
        0 => "pada harinya".to_owned(),
        _ => format!("{} hari sesudahnya", -ahead),
    };

    Ok(Check::new("Diajukan", value, ahead >= 0))
}

/// Why an answer was not taken.
#[derive(Clone, Copy, Debug)]
pub enum Refused {
    Overtime(OvertimeRefusal),
    Approval(ApprovalRefusal),
}

pub async fn decide(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    actor: &Actor,
    id: u64,
    reply: Reply<'_>,
) -> laravel::Result<Result<(), Refused>> {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.overtime().find(scope, id).await? else {
        return Ok(Err(Refused::Overtime(OvertimeRefusal::UnknownRequest)));
    };

    laravel::db::transaction(async |_| {
        ports.overtime().lock(scope, found.employee_id).await?;
        let waiting = run_approvals::of(ports.approvals(), scope, Subject::Overtime, &[id]).await?;
        let Some(approval) = waiting.first() else {
            return Ok(Err(Refused::Overtime(OvertimeRefusal::UnknownRequest)));
        };
        if reply.approved && run_approvals::answers(ports.approvals(), scope, actor, approval).await? {
            if stopped_before(ports, scope, &found).await? {
                return Ok(Err(Refused::Overtime(OvertimeRefusal::Departed)));
            }
            if closed(ports, scope, &found).await? {
                return Ok(Err(Refused::Overtime(OvertimeRefusal::ClosedDecision)));
            }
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
    for late in run_approvals::lapsed(ports.approvals(), scope, Subject::Overtime).await? {
        let Some(found) = ports.overtime().find(scope, late.subject_id).await? else {
            continue;
        };
        let Some(level) = late.current().map(|turn| turn.level) else {
            continue;
        };
        answered += laravel::db::transaction(async |_| {
            ports.overtime().lock(scope, found.employee_id).await?;
            if stopped_before(ports, scope, &found).await? || closed(ports, scope, &found).await? {
                run_approvals::escalate(ports.approvals(), tenant, &late).await?;

                return Ok::<_, laravel::Error>(0);
            }
            let Ok(after) = run_approvals::lapse(ports.approvals(), tenant, late.id, level).await? else {
                return Ok(0);
            };
            if let Err(refused) = apply(ports, tenant, None, &found, after.state).await? {
                return Err(laravel::Error::msg(format!("a lapsed overtime request: {refused:?}")));
            }

            Ok(1)
        })
        .await?;
    }

    Ok(answered)
}

/// Whether the person may no longer be asking for overtime on that day. What they worked before
/// they stopped is still theirs.
async fn stopped_before(ports: &impl Ports, scope: TenantScope, found: &OvertimeRequest) -> laravel::Result<bool> {
    let today = tenancy::today();
    let people = ports.organization().people().all(scope).await?;

    Ok(people.iter().any(|person| {
        person.id == found.employee_id && person.stopped_on(today).is_some_and(|from| found.work_date >= from)
    }))
}

/// Whether the day worked is in a locked payroll period.
async fn closed(ports: &impl Ports, scope: TenantScope, found: &OvertimeRequest) -> laravel::Result<bool> {
    ports
        .organization()
        .pay()
        .closed(scope, found.work_date, found.work_date)
        .await
}

/// Closes what still waits for overtime someone may no longer work. Returns how many.
pub async fn close_departed(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let mut closed = 0;
    for waiting in run_approvals::pending(ports.approvals(), scope, Subject::Overtime).await? {
        let Some(found) = ports.overtime().find(scope, waiting.subject_id).await? else {
            continue;
        };
        if !stopped_before(ports, scope, &found).await? {
            continue;
        }
        closed += laravel::db::transaction(async |_| {
            ports.overtime().lock(scope, found.employee_id).await?;
            if !ports
                .overtime()
                .set_status(scope, found.id, OvertimeStatus::Pending, OvertimeStatus::Cancelled)
                .await?
            {
                return Ok::<_, laravel::Error>(0);
            }
            if let Err(refused) = run_approvals::close(ports.approvals(), tenant, Subject::Overtime, found.id).await? {
                return Err(laravel::Error::msg(format!("closing an overtime request: {refused:?}")));
            }
            let entry = AuditEntry {
                action: AuditAction::Cancelled,
                subject: format!("overtime_request:{}", found.id),
                meta: json!({ "employee_id": found.employee_id, "departed": true }),
            };
            ports.journal().audit(tenant, None, entry).await?;
            announce(ports, tenant, None, CANCELLED, &found, Some(OvertimeStatus::Pending)).await?;

            Ok(1)
        })
        .await?;
    }

    Ok(closed)
}

/// What a settled approval means for the request. `by` is `None` when a deadline gave the last
/// answer.
async fn apply(
    ports: &impl Ports,
    tenant: &Tenant,
    by: Option<&User>,
    found: &OvertimeRequest,
    state: State,
) -> laravel::Result<Result<(), Refused>> {
    let scope = TenantScope::of(tenant);
    let id = found.id;
    let (status, action, event) = match state {
        State::Approved => (OvertimeStatus::Approved, AuditAction::Approved, APPROVED),
        State::Rejected => (OvertimeStatus::Rejected, AuditAction::Rejected, REJECTED),
        State::Pending | State::Cancelled => return Ok(Ok(())),
    };
    if !ports
        .overtime()
        .set_status(scope, id, OvertimeStatus::Pending, status)
        .await?
    {
        return Ok(Err(Refused::Overtime(OvertimeRefusal::NotPending)));
    }
    let entry = AuditEntry {
        action,
        subject: format!("overtime_request:{id}"),
        meta: json!({ "employee_id": found.employee_id }),
    };
    ports.journal().audit(tenant, by, entry).await?;
    announce(ports, tenant, by, event, found, None).await?;

    Ok(Ok(()))
}

/// Tells the rest of the platform what became of a request: who, which day, which hours, never the
/// reason. Call it in the transaction that changed the request. `was` is what a cancelled request
/// had been.
async fn announce(
    ports: &impl Ports,
    tenant: &Tenant,
    by: Option<&User>,
    name: &'static str,
    request: &OvertimeRequest,
    was: Option<OvertimeStatus>,
) -> laravel::Result<()> {
    let mut payload = json!({
        "request_id": request.id,
        "employee_id": request.employee_id,
        "work_date": request.work_date.to_string(),
        "start_minute": request.start_minute,
        "end_minute": request.end_minute,
    });
    if let Some(was) = was {
        payload["was"] = json!(was);
    }
    let subject = format!("overtime_request:{}", request.id);

    ports.journal().publish(tenant, by, name, &subject, payload).await
}

/// Takes back a request. Whoever asked may while it waits; HR may void an approved one.
pub async fn cancel(ports: &impl Ports, tenant: &Tenant, user: &User, actor: &Actor, id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.overtime().find(scope, id).await? else {
        return Ok(Err(OvertimeRefusal::UnknownRequest));
    };
    let own = actor.employee_id == Some(found.employee_id) || actor.sub == found.requested_by_sub;
    let keeps = actor.manages.contains(&Subject::Overtime) && branch_access::sees(found.employee_id);

    laravel::db::transaction(async |_| {
        ports.overtime().lock(scope, found.employee_id).await?;
        let from = match found.status {
            OvertimeStatus::Pending if own => {
                let cancelled =
                    run_approvals::cancel(ports.approvals(), tenant, user, actor, Subject::Overtime, id).await?;
                if cancelled.is_err() {
                    return Ok(Err(OvertimeRefusal::NotPending));
                }
                OvertimeStatus::Pending
            }
            OvertimeStatus::Approved if keeps && !own => {
                if closed(ports, scope, &found).await? {
                    return Ok(Err(OvertimeRefusal::ClosedVoid));
                }
                OvertimeStatus::Approved
            }
            OvertimeStatus::Pending | OvertimeStatus::Approved => return Ok(Err(OvertimeRefusal::NotTheirs)),
            OvertimeStatus::Rejected | OvertimeStatus::Cancelled => return Ok(Err(OvertimeRefusal::NotPending)),
        };
        if !ports
            .overtime()
            .set_status(scope, id, from, OvertimeStatus::Cancelled)
            .await?
        {
            return Ok(Err(OvertimeRefusal::NotPending));
        }
        if from == OvertimeStatus::Approved {
            run_approvals::voided(ports.approvals(), tenant, Subject::Overtime, id).await?;
        }
        let entry = AuditEntry {
            action: AuditAction::Cancelled,
            subject: format!("overtime_request:{id}"),
            meta: json!({ "employee_id": found.employee_id, "was": from }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;
        announce(ports, tenant, Some(user), CANCELLED, &found, Some(from)).await?;

        Ok(Ok(()))
    })
    .await
}

/// What an approved request comes to.
#[derive(Clone, Copy, Debug)]
pub struct Worth {
    pub day: DayType,
    /// The minutes to pay.
    pub minutes: u32,
    /// Those minutes times twice their multiplier.
    pub weighted: u32,
    pub flag: Option<Flag>,
}

/// A request with what it is worth, once approved and its day has come.
#[derive(Clone, Debug)]
pub struct Line {
    pub request: OvertimeRequest,
    pub worth: Option<Worth>,
}

/// The requests of a stretch of days, of one person or of everyone. Two stretches on one day step
/// through the multipliers as one. Whether a position earns overtime (article 27) was judged when it
/// was asked: a later promotion does not take back what was worked.
pub async fn lines(
    ports: &impl Ports,
    scope: TenantScope,
    employee_id: Option<u64>,
    from: Date,
    to: Date,
) -> laravel::Result<Vec<Line>> {
    let today = tenancy::today();
    let week_days = ports.attendance().week_days(scope).await?;
    let requests = ports.overtime().between(scope, from, to).await?;
    let mut already: HashMap<(u64, Date), u32> = HashMap::new();
    let mut lines = Vec::new();
    for request in requests {
        if employee_id.is_some_and(|id| id != request.employee_id) || !branch_access::sees(request.employee_id) {
            continue;
        }
        if request.status != OvertimeStatus::Approved || request.work_date > today {
            lines.push(Line { request, worth: None });
            continue;
        }
        let kinds = ports
            .attendance()
            .day_kinds(scope, request.employee_id, request.work_date, request.work_date)
            .await?;
        let day = kinds
            .first()
            .map_or(DayType::Workday, |(day, kind)| day_type(*kind, *day, week_days));
        let seen = ports
            .attendance()
            .seen(
                scope,
                request.employee_id,
                request.work_date,
                request.start_minute,
                minutes_between(request.start_minute, request.end_minute),
            )
            .await?;
        let (minutes, flag) = counted(seen.window, &seen.stretches);
        let before = already.entry((request.employee_id, request.work_date)).or_default();
        let weighted = weighted_half_minutes(day, *before + minutes) - weighted_half_minutes(day, *before);
        *before += minutes;
        lines.push(Line {
            request,
            worth: Some(Worth {
                day,
                minutes,
                weighted,
                flag,
            }),
        });
    }

    Ok(lines)
}

/// Everyone's names by employee id.
pub async fn names(ports: &impl Ports, scope: TenantScope) -> laravel::Result<HashMap<u64, String>> {
    Ok(ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .map(|person| (person.id, person.name))
        .collect())
}

pub fn clock(minute: u16) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

fn spoken(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} menit"),
        (hours, 0) => format!("{hours} jam"),
        (hours, minutes) => format!("{hours} jam {minutes} menit"),
    }
}
