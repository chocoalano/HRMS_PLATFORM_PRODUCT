//! Asking for a cash advance, answering it, paying it out, and taking it back.

use std::collections::HashMap;

use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde_json::json;

use crate::domains::approvals::{Actor, ApprovalRefusal, Check, Reply, State, Subject, Submission, run_approvals};
use crate::domains::cash_advance::application::commands::{Asking, Disbursing};
use crate::domains::cash_advance::application::ports::{Journal, Ports, Wages};
use crate::domains::cash_advance::domain::repositories::CashAdvanceRepository;
use crate::domains::cash_advance::domain::{
    Advance, AdvanceStatus, AuditAction, AuditEntry, CashAdvanceRefusal, INTEREST_BPS_CEILING, Installment,
    InstallmentStatus, MAX_PRINCIPAL, Payout, Planned, Policy, ceiling, following, interest_total, owed_principal,
    payoff, period_after, schedule,
};
use crate::domains::organization::{People as _, Person, Ports as _, manage_delegations};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::branch_access;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, CashAdvanceRefusal>>;

pub const DISBURSED: &str = "hrms.cash_advance.disbursed.v1";
pub const SETTLED: &str = "hrms.cash_advance.settled.v1";

pub async fn policy(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Policy> {
    ports.cash_advance().policy(scope).await
}

pub async fn save_policy(ports: &impl Ports, tenant: &Tenant, actor: &User, policy: Policy) -> Done<()> {
    let sound = (1..=24).contains(&policy.ceiling_months)
        && (1..=60).contains(&policy.max_tenor)
        && (1..=5).contains(&policy.max_open)
        && policy.min_service_months <= 120
        && (1..=100).contains(&policy.deduction_percent);
    if !sound {
        return Ok(Err(CashAdvanceRefusal::BadTerms));
    }
    if policy.max_interest_bps > INTEREST_BPS_CEILING || policy.interest_bps_per_year > policy.max_interest_bps {
        return Ok(Err(CashAdvanceRefusal::BadInterest));
    }
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        ports.cash_advance().save_policy(scope, policy).await?;
        let entry = AuditEntry {
            action: AuditAction::PolicySaved,
            subject: "cash_advance_policy".to_owned(),
            meta: json!({
                "ceiling_months": policy.ceiling_months,
                "max_tenor": policy.max_tenor,
                "max_open": policy.max_open,
                "min_service_months": policy.min_service_months,
                "deduction_percent": policy.deduction_percent,
                "interest_bps_per_year": policy.interest_bps_per_year,
                "max_interest_bps": policy.max_interest_bps,
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Whole months from `from` to `to`.
fn months_between(from: Date, to: Date) -> i64 {
    let months = i64::from(to.year() - from.year()) * 12 + i64::from(to.month()) - i64::from(from.month());

    if to.day() < from.day() { months - 1 } else { months }
}

/// `12%` or `12,5%`: basis points as a person reads a yearly rate.
pub fn percent(bps: u16) -> String {
    let (whole, part) = (bps / 100, bps % 100);
    match (part, part % 10) {
        (0, _) => format!("{whole}%"),
        (_, 0) => format!("{whole},{}%", part / 10),
        _ => format!("{whole},{part:02}%"),
    }
}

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

/// Whole months the person has worked, when that is enough to borrow.
fn served_enough(terms: &Policy, person: &Person) -> Option<i64> {
    let served = person
        .joined_on
        .map_or(0, |joined| months_between(joined, tenancy::today()));

    (served >= i64::from(terms.min_service_months)).then_some(served)
}

/// What may still be borrowed under a ceiling: it less the principal still owed on everything but
/// `except`, and how many advances are open.
async fn left_under(
    ports: &impl Ports,
    scope: TenantScope,
    employee_id: u64,
    limit: i64,
    except: Option<u64>,
) -> laravel::Result<(i64, usize)> {
    let advances: Vec<Advance> = ports
        .cash_advance()
        .of(scope, employee_id)
        .await?
        .into_iter()
        .filter(|one| one.status.is_open() && Some(one.id) != except)
        .collect();
    let ids: Vec<u64> = advances.iter().map(|one| one.id).collect();
    let installments = ports.cash_advance().installments_of(scope, &ids).await?;
    let left = limit.saturating_sub(owed_principal(&advances, &installments));

    Ok((left, advances.len()))
}

/// What the person may still borrow, for their own eyes only: it gives their wage away. `None` while
/// they may not borrow at all, having no salary on record or not yet the service.
pub async fn available(ports: &impl Ports, scope: TenantScope, person: &Person) -> laravel::Result<Option<i64>> {
    let terms = ports.cash_advance().policy(scope).await?;
    if served_enough(&terms, person).is_none() {
        return Ok(None);
    }
    let Some(wage) = ports.wages().monthly(scope, person.id).await? else {
        return Ok(None);
    };
    let (left, _) = left_under(ports, scope, person.id, ceiling(&terms, wage), None).await?;

    Ok(Some(left.max(0)))
}

pub async fn request(ports: &impl Ports, tenant: &Tenant, actor: &User, asked: Asking) -> Done<Advance> {
    let scope = TenantScope::of(tenant);
    let Some(person) = manage_delegations::person_of(ports.organization(), scope, actor.id).await? else {
        return Ok(Err(CashAdvanceRefusal::NoRecord));
    };
    let terms = ports.cash_advance().policy(scope).await?;
    let Some(served) = served_enough(&terms, &person) else {
        return Ok(Err(CashAdvanceRefusal::NotEligible));
    };
    if !(1..=MAX_PRINCIPAL).contains(&asked.principal) {
        return Ok(Err(CashAdvanceRefusal::BadAmount));
    }
    if asked.tenor == 0 || asked.tenor > terms.max_tenor {
        return Ok(Err(CashAdvanceRefusal::BadTenor));
    }
    let Some(wage) = ports.wages().monthly(scope, person.id).await? else {
        return Ok(Err(CashAdvanceRefusal::NoSalary));
    };
    let limit = ceiling(&terms, wage);

    laravel::db::transaction(async |_| {
        ports.cash_advance().lock(scope, person.id).await?;
        let (left, open) = left_under(ports, scope, person.id, limit, None).await?;
        if open >= usize::from(terms.max_open) {
            return Ok(Err(CashAdvanceRefusal::TooManyOpen));
        }
        if asked.principal > left {
            return Ok(Err(CashAdvanceRefusal::OverCeiling));
        }
        let made = ports
            .cash_advance()
            .add(
                scope,
                Advance {
                    id: 0,
                    employee_id: person.id,
                    principal: asked.principal,
                    tenor: asked.tenor,
                    interest_bps: 0,
                    interest_total: 0,
                    reason: asked.reason.trim().to_owned(),
                    status: AdvanceStatus::Pending,
                    requested_by_sub: actor.sub.clone(),
                    disbursed_on: None,
                    disbursed_ref: None,
                    settled_on: None,
                    created_at: laravel::now().timestamp(),
                },
            )
            .await?;
        let estimate = interest_total(asked.principal, terms.interest_bps_per_year, asked.tenor);
        let each = (asked.principal + estimate) / i64::from(asked.tenor);
        // Never the ceiling itself: it is a multiple of the salary, and who answers may not know that.
        let mut checks = vec![
            Check::new(
                "Batas kasbon",
                format!("{}, masih dalam batas", rupiah(made.principal)),
                true,
            ),
            Check::new("Masa kerja", format!("{served} bulan"), true),
        ];
        if terms.interest_bps_per_year > 0 {
            checks.push(Check::new(
                "Bunga",
                format!(
                    "{} per tahun, flat: perkiraan {} sampai lunas. Yang berlaku adalah bunga saat dicairkan",
                    percent(terms.interest_bps_per_year),
                    rupiah(estimate)
                ),
                true,
            ));
        }
        let submission = Submission {
            subject: Subject::CashAdvance,
            subject_id: made.id,
            employee_id: person.id,
            requested_by_sub: actor.sub.clone(),
            title: format!("Kasbon {}", person.name),
            detail: format!(
                "{} dalam {} bulan (sekitar {} sebulan{}) · {}",
                rupiah(made.principal),
                made.tenor,
                rupiah(each),
                if estimate > 0 { ", termasuk bunga" } else { "" },
                made.reason
            ),
            evidence_url: None,
            checks,
            adjustable: None,
        };
        run_approvals::submit(ports.approvals(), tenant, actor, submission).await?;
        let entry = AuditEntry {
            action: AuditAction::Requested,
            subject: format!("cash_advance:{}", made.id),
            meta: json!({ "employee_id": person.id, "tenor": made.tenor }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(made))
    })
    .await
}

/// Why an answer was not taken.
#[derive(Clone, Copy, Debug)]
pub enum Refused {
    CashAdvance(CashAdvanceRefusal),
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
    let Some(found) = ports.cash_advance().find(scope, id).await? else {
        return Ok(Err(Refused::CashAdvance(CashAdvanceRefusal::UnknownAdvance)));
    };

    laravel::db::transaction(async |_| {
        ports.cash_advance().lock(scope, found.employee_id).await?;
        let waiting = run_approvals::of(ports.approvals(), scope, Subject::CashAdvance, &[id]).await?;
        let Some(approval) = waiting.first() else {
            return Ok(Err(Refused::CashAdvance(CashAdvanceRefusal::UnknownAdvance)));
        };
        if reply.approved && run_approvals::answers(ports.approvals(), scope, actor, approval).await? {
            if stopped(ports, scope, found.employee_id).await?.is_some() {
                return Ok(Err(Refused::CashAdvance(CashAdvanceRefusal::Departed)));
            }
            if !fits(ports, scope, &found).await? {
                return Ok(Err(Refused::CashAdvance(CashAdvanceRefusal::NoLongerWithinCeiling)));
            }
        }
        let answered = run_approvals::decide(ports.approvals(), tenant, user, actor, approval.id, reply).await?;
        let after = match answered {
            Ok(after) => after,
            Err(refusal) => return Ok(Err(Refused::Approval(refusal))),
        };
        let (status, action) = match after.state {
            State::Approved => (AdvanceStatus::Approved, AuditAction::Approved),
            State::Rejected => (AdvanceStatus::Rejected, AuditAction::Rejected),
            State::Pending | State::Cancelled => return Ok(Ok(())),
        };
        if !ports
            .cash_advance()
            .set_status(scope, id, AdvanceStatus::Pending, status)
            .await?
        {
            return Ok(Err(Refused::CashAdvance(CashAdvanceRefusal::NotPending)));
        }
        let entry = AuditEntry {
            action,
            subject: format!("cash_advance:{id}"),
            meta: json!({ "employee_id": found.employee_id }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Whether a waiting advance, with everything else still owed, is under the ceiling as the terms and
/// the wage stand now.
async fn fits(ports: &impl Ports, scope: TenantScope, advance: &Advance) -> laravel::Result<bool> {
    let terms = ports.cash_advance().policy(scope).await?;
    let Some(wage) = ports.wages().monthly(scope, advance.employee_id).await? else {
        return Ok(false);
    };
    let limit = ceiling(&terms, wage);
    let (left, _) = left_under(ports, scope, advance.employee_id, limit, Some(advance.id)).await?;

    Ok(advance.principal <= left)
}

/// The person, when they have left or their account may not sign in.
async fn stopped(ports: &impl Ports, scope: TenantScope, employee_id: u64) -> laravel::Result<Option<Person>> {
    let today = tenancy::today();

    Ok(ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .find(|person| person.id == employee_id && person.stopped_on(today).is_some()))
}

/// Closes what was asked or agreed for those who will not be paid it: what waits of anyone who left
/// or may not sign in, and what was agreed but not paid out for anyone who left. What was paid out
/// stays owed. Returns how many.
pub async fn close_departed(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let mut closed = 0;
    let open = ports.cash_advance().all(scope).await?;
    for found in open
        .iter()
        .filter(|one| matches!(one.status, AdvanceStatus::Pending | AdvanceStatus::Approved))
    {
        let Some(person) = stopped(ports, scope, found.employee_id).await? else {
            continue;
        };
        // A suspension may be lifted, so it does not undo what was already agreed.
        let was = found.status;
        if was == AdvanceStatus::Approved && !person.has_left {
            continue;
        }
        closed += laravel::db::transaction(async |_| {
            ports.cash_advance().lock(scope, found.employee_id).await?;
            if !ports
                .cash_advance()
                .set_status(scope, found.id, was, AdvanceStatus::Cancelled)
                .await?
            {
                return Ok::<_, laravel::Error>(0);
            }
            if was == AdvanceStatus::Approved {
                run_approvals::voided(ports.approvals(), tenant, Subject::CashAdvance, found.id).await?;
            } else if let Err(refused) =
                run_approvals::close(ports.approvals(), tenant, Subject::CashAdvance, found.id).await?
            {
                return Err(laravel::Error::msg(format!(
                    "closing a cash advance request: {refused:?}"
                )));
            }
            let entry = AuditEntry {
                action: AuditAction::Cancelled,
                subject: format!("cash_advance:{}", found.id),
                meta: json!({ "employee_id": found.employee_id, "departed": true }),
            };
            ports.journal().audit(tenant, None, entry).await?;

            Ok(1)
        })
        .await?;
    }

    Ok(closed)
}

/// Takes back a request while it waits, by whoever asked it.
pub async fn cancel(ports: &impl Ports, tenant: &Tenant, user: &User, actor: &Actor, id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.cash_advance().find(scope, id).await? else {
        return Ok(Err(CashAdvanceRefusal::UnknownAdvance));
    };
    if !(actor.employee_id == Some(found.employee_id) || actor.sub == found.requested_by_sub) {
        return Ok(Err(CashAdvanceRefusal::NotTheirs));
    }

    laravel::db::transaction(async |_| {
        ports.cash_advance().lock(scope, found.employee_id).await?;
        if run_approvals::cancel(ports.approvals(), tenant, user, actor, Subject::CashAdvance, id)
            .await?
            .is_err()
            || !ports
                .cash_advance()
                .set_status(scope, id, AdvanceStatus::Pending, AdvanceStatus::Cancelled)
                .await?
        {
            return Ok(Err(CashAdvanceRefusal::NotPending));
        }
        let entry = AuditEntry {
            action: AuditAction::Cancelled,
            subject: format!("cash_advance:{id}"),
            meta: json!({ "employee_id": found.employee_id }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Hands the money over, and sets the installments from the month after.
pub async fn disburse(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    id: u64,
    paying: Disbursing,
) -> Done<Vec<Installment>> {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.cash_advance().find(scope, id).await? else {
        return Ok(Err(CashAdvanceRefusal::UnknownAdvance));
    };
    if !branch_access::sees(found.employee_id) {
        return Ok(Err(CashAdvanceRefusal::UnknownAdvance));
    }
    let today = tenancy::today();
    if paying.on > today || paying.on < today.checked_sub(30.days())? {
        return Ok(Err(CashAdvanceRefusal::BadDate));
    }

    laravel::db::transaction(async |_| {
        ports.cash_advance().lock(scope, found.employee_id).await?;
        if stopped(ports, scope, found.employee_id).await?.is_some() {
            return Ok(Err(CashAdvanceRefusal::Departed));
        }
        // The rate is the one the terms hold today; changing them later leaves this advance as it is.
        let terms = ports.cash_advance().policy(scope).await?;
        let interest = interest_total(found.principal, terms.interest_bps_per_year, found.tenor);
        let payout = Payout {
            on: paying.on,
            reference: paying.reference.trim().to_owned(),
            by_sub: user.sub.clone(),
            interest_bps: terms.interest_bps_per_year,
            interest_total: interest,
        };
        if !ports.cash_advance().disburse(scope, id, &payout).await? {
            return Ok(Err(CashAdvanceRefusal::NotApproved));
        }
        let rows = schedule(found.principal, interest, found.tenor, &period_after(paying.on));
        ports.cash_advance().add_installments(scope, id, &rows).await?;
        let entry = AuditEntry {
            action: AuditAction::Disbursed,
            subject: format!("cash_advance:{id}"),
            meta: json!({
                "employee_id": found.employee_id,
                "disbursed_on": paying.on.to_string(),
                "reference": paying.reference.trim(),
                "installments": rows.len(),
                "interest_bps": terms.interest_bps_per_year,
                "interest_total": interest,
            }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;
        let payload = json!({
            "advance_id": id,
            "employee_id": found.employee_id,
            "principal": found.principal,
            "tenor": found.tenor,
            "interest_bps": terms.interest_bps_per_year,
            "interest_total": interest,
            "total": found.principal + interest,
        });
        ports
            .journal()
            .publish(tenant, Some(user), DISBURSED, &format!("cash_advance:{id}"), payload)
            .await?;

        Ok(Ok(ports.cash_advance().installments_of(scope, &[id]).await?))
    })
    .await
}

/// Takes the rest of an advance back at once, as the borrower paid it off.
pub async fn settle_early(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64, reference: &str) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.cash_advance().find(scope, id).await? else {
        return Ok(Err(CashAdvanceRefusal::UnknownAdvance));
    };
    if !branch_access::sees(found.employee_id) {
        return Ok(Err(CashAdvanceRefusal::UnknownAdvance));
    }

    laravel::db::transaction(async |_| {
        ports.cash_advance().lock(scope, found.employee_id).await?;
        let rows = ports.cash_advance().installments_of(scope, &[id]).await?;
        if rows
            .iter()
            .any(|one| one.cutoff_id.is_some() && one.status == InstallmentStatus::Scheduled)
        {
            return Ok(Err(CashAdvanceRefusal::InPayroll));
        }
        if !ports.cash_advance().settle(scope, id, tenancy::today()).await? {
            return Ok(Err(CashAdvanceRefusal::NotActive));
        }
        let today = tenancy::today();
        let month = format!("{:04}-{:02}", today.year(), today.month());
        let owed = payoff(&rows, &month);
        for row in rows
            .iter()
            .filter(|one| matches!(one.status, InstallmentStatus::Scheduled | InstallmentStatus::Failed))
        {
            let note = if row.interest > 0 && row.period > month {
                format!("Dilunasi lebih awal; bunga {} dibebaskan", rupiah(row.interest))
            } else {
                "Dilunasi lebih awal".to_owned()
            };
            let settled = ports
                .cash_advance()
                .set_installment(scope, row.id, row.status, InstallmentStatus::Settled, Some(&note))
                .await?;
            // Failing rolls the whole settlement back: a payroll lock took the installment meanwhile,
            // and nothing may be paid off twice.
            laravel::abort_unless(settled, 409)?;
        }
        let failed: Vec<u64> = rows
            .iter()
            .filter(|one| one.status == InstallmentStatus::Failed)
            .map(|one| one.id)
            .collect();
        if !failed.is_empty() {
            ports.wages().paid_off(scope, failed, user.sub.clone()).await?;
        }
        let remaining = owed.to_pay();
        let entry = AuditEntry {
            action: AuditAction::SettledEarly,
            subject: format!("cash_advance:{id}"),
            meta: json!({
                "employee_id": found.employee_id,
                "remaining": remaining,
                "principal": owed.principal,
                "interest_due": owed.interest_due,
                "interest_waived": owed.interest_waived,
                "reference": reference.trim(),
            }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;
        let payload = json!({
            "advance_id": id,
            "employee_id": found.employee_id,
            "remaining": remaining,
            "principal": owed.principal,
            "interest_due": owed.interest_due,
            "interest_waived": owed.interest_waived,
            "early": true,
        });
        ports
            .journal()
            .publish(tenant, Some(user), SETTLED, &format!("cash_advance:{id}"), payload)
            .await?;

        Ok(Ok(()))
    })
    .await
}

/// An advance with its installments.
#[derive(Clone, Debug)]
pub struct Line {
    pub advance: Advance,
    pub installments: Vec<Installment>,
}

async fn lines_of(ports: &impl Ports, scope: TenantScope, advances: Vec<Advance>) -> laravel::Result<Vec<Line>> {
    let ids: Vec<u64> = advances.iter().map(|one| one.id).collect();
    let mut installments = ports.cash_advance().installments_of(scope, &ids).await?;

    Ok(advances
        .into_iter()
        .map(|advance| {
            let (mine, rest): (Vec<_>, Vec<_>) = installments.drain(..).partition(|one| one.advance_id == advance.id);
            installments = rest;

            Line {
                advance,
                installments: mine,
            }
        })
        .collect())
}

pub async fn lines_for(ports: &impl Ports, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Line>> {
    let advances = ports.cash_advance().of(scope, employee_id).await?;

    lines_of(ports, scope, advances).await
}

/// Everyone's advances, those of people this account may not see left out.
pub async fn lines_all(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Line>> {
    let advances = ports
        .cash_advance()
        .all(scope)
        .await?
        .into_iter()
        .filter(|one| branch_access::sees(one.employee_id))
        .collect();

    lines_of(ports, scope, advances).await
}

/// Everyone's names by employee id.
pub async fn names(ports: &impl Ports, scope: TenantScope) -> laravel::Result<HashMap<u64, String>> {
    Ok(ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .map(|person: Person| (person.id, person.name))
        .collect())
}

/// What is still owed on advances being taken back.
pub async fn outstanding(ports: &impl Ports, scope: TenantScope) -> laravel::Result<i64> {
    let lines = lines_all(ports, scope).await?;

    Ok(lines
        .iter()
        .filter(|line| line.advance.status == AdvanceStatus::Active)
        .flat_map(|line| &line.installments)
        .filter(|one| matches!(one.status, InstallmentStatus::Scheduled | InstallmentStatus::Failed))
        .map(|one| one.amount)
        .sum())
}

/// Installments waiting to be taken up to a payroll month, that no period carries yet.
pub async fn due(ports: &impl Ports, scope: TenantScope, period: &str) -> laravel::Result<Vec<(u64, Installment)>> {
    let installments = ports.cash_advance().due(scope, period).await?;
    let ids: Vec<u64> = installments.iter().map(|one| one.advance_id).collect();
    let advances: HashMap<u64, u64> = ports
        .cash_advance()
        .all(scope)
        .await?
        .into_iter()
        .filter(|one| ids.contains(&one.id))
        .map(|one| (one.id, one.employee_id))
        .collect();

    Ok(installments
        .into_iter()
        .filter_map(|one| Some((*advances.get(&one.advance_id)?, one)))
        .collect())
}

/// What each person owes the company on advances for a payroll month: the principal still owed at
/// the start of it, and the interest that month's installments carry. Everyone's, as `due` is: it
/// is for the tax payroll figures, not for a page.
pub async fn lent_in(
    ports: &impl Ports,
    scope: TenantScope,
    period: &str,
) -> laravel::Result<HashMap<u64, (i64, i64)>> {
    let advances: Vec<Advance> = ports
        .cash_advance()
        .all(scope)
        .await?
        .into_iter()
        .filter(|one| matches!(one.status, AdvanceStatus::Active | AdvanceStatus::Settled))
        .collect();
    let ids: Vec<u64> = advances.iter().map(|one| one.id).collect();
    let installments = ports.cash_advance().installments_of(scope, &ids).await?;

    Ok(lending(&advances, &installments, period))
}

/// [`lent_in`], from the rows. The principal at the start of the month is the principal of every
/// installment of that month and after that is still to be taken back or has been waived by no
/// one; an advance paid out later than the month is not counted.
pub fn lending(advances: &[Advance], installments: &[Installment], period: &str) -> HashMap<u64, (i64, i64)> {
    let mut found: HashMap<u64, (i64, i64)> = HashMap::new();
    for advance in advances {
        let paid_out = advance
            .disbursed_on
            .is_some_and(|day| day.to_string().get(..7).is_some_and(|month| month <= period));
        if !paid_out {
            continue;
        }
        let mine = installments.iter().filter(|one| one.advance_id == advance.id);
        let owed = mine
            .clone()
            .filter(|one| one.period.as_str() >= period)
            .filter(|one| !matches!(one.status, InstallmentStatus::Waived | InstallmentStatus::Settled));
        let theirs = found.entry(advance.employee_id).or_default();
        theirs.0 += owed.clone().map(|one| one.principal).sum::<i64>();
        theirs.1 += owed
            .filter(|one| one.period == period)
            .map(|one| one.interest)
            .sum::<i64>();
    }

    found.retain(|_, (opening, _)| *opening > 0);

    found
}

/// Ties installments to the payroll period that takes them. Returns how many it tied.
pub async fn attach_to_cutoff(
    ports: &impl Ports,
    scope: TenantScope,
    ids: &[u64],
    cutoff_id: u64,
) -> laravel::Result<u64> {
    ports.cash_advance().attach(scope, ids, cutoff_id).await
}

/// Marks installments a payroll period could not take.
pub async fn fail_in_cutoff(
    ports: &impl Ports,
    scope: TenantScope,
    ids: &[u64],
    cutoff_id: u64,
) -> laravel::Result<u64> {
    ports.cash_advance().fail(scope, ids, cutoff_id).await
}

/// Lets go of what a period carried or failed, as when it is opened again.
pub async fn detach_from_cutoff(ports: &impl Ports, scope: TenantScope, cutoff_id: u64) -> laravel::Result<u64> {
    ports.cash_advance().detach(scope, cutoff_id).await
}

/// What a period carried is taken, once the period is acknowledged. An advance with nothing left
/// to take is settled. Returns how many advances it settled.
pub async fn deduct_cutoff(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    cutoff_id: u64,
) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let touched = ports.cash_advance().deduct(scope, cutoff_id).await?;
    let mut settled = 0;
    for id in touched {
        if ports.cash_advance().all_done(scope, id).await?
            && ports.cash_advance().settle(scope, id, tenancy::today()).await?
        {
            settled += 1;
            let employee_id = ports.cash_advance().find(scope, id).await?.map(|one| one.employee_id);
            let entry = AuditEntry {
                action: AuditAction::Settled,
                subject: format!("cash_advance:{id}"),
                meta: json!({ "employee_id": employee_id, "cutoff_id": cutoff_id }),
            };
            ports.journal().audit(tenant, Some(actor), entry).await?;
            let payload = json!({ "advance_id": id, "employee_id": employee_id, "remaining": 0, "early": false });
            ports
                .journal()
                .publish(tenant, Some(actor), SETTLED, &format!("cash_advance:{id}"), payload)
                .await?;
        }
    }

    Ok(settled)
}

/// Puts back what an acknowledged period took, when it is opened again: the installments are
/// scheduled again, and an advance that was settled by the last of them is being taken back again.
/// Returns how many advances it put back.
pub async fn reverse_cutoff(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    cutoff_id: u64,
) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let touched = ports.cash_advance().reverse(scope, cutoff_id).await?;
    if touched.is_empty() {
        return Ok(0);
    }
    ports.cash_advance().reactivate(scope, &touched).await?;
    for id in &touched {
        let employee_id = ports.cash_advance().find(scope, *id).await?.map(|one| one.employee_id);
        let entry = AuditEntry {
            action: AuditAction::DeductionReversed,
            subject: format!("cash_advance:{id}"),
            meta: json!({ "employee_id": employee_id, "cutoff_id": cutoff_id }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
    }

    Ok(touched.len())
}

/// Moves an installment the pay could not carry to the end of the schedule.
pub async fn postpone(ports: &impl Ports, tenant: &Tenant, actor: &User, installment_id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.cash_advance().installment(scope, installment_id).await? else {
        return Ok(Err(CashAdvanceRefusal::UnknownInstallment));
    };

    laravel::db::transaction(async |_| {
        let Some(advance) = ports.cash_advance().find(scope, found.advance_id).await? else {
            return Ok(Err(CashAdvanceRefusal::UnknownAdvance));
        };
        ports.cash_advance().lock(scope, advance.employee_id).await?;
        if !ports
            .cash_advance()
            .set_installment(
                scope,
                installment_id,
                InstallmentStatus::Failed,
                InstallmentStatus::Waived,
                Some("Digeser ke akhir jadwal"),
            )
            .await?
        {
            return Ok(Err(CashAdvanceRefusal::NotFailed));
        }
        let rows = ports.cash_advance().installments_of(scope, &[advance.id]).await?;
        let last = rows
            .iter()
            .map(|one| one.period.as_str())
            .max()
            .unwrap_or(&found.period);
        let period = following(last).unwrap_or_else(|| last.to_owned());
        let number = ports.cash_advance().next_number(scope, advance.id).await?;
        ports
            .cash_advance()
            .add_installments(
                scope,
                advance.id,
                &[Planned {
                    number,
                    period: period.clone(),
                    principal: found.principal,
                    interest: found.interest,
                }],
            )
            .await?;
        let entry = AuditEntry {
            action: AuditAction::InstallmentPostponed,
            subject: format!("cash_advance:{}", advance.id),
            meta: json!({ "installment_id": installment_id, "to": period }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Forgives an installment the pay could not carry, with the reason.
pub async fn waive(ports: &impl Ports, tenant: &Tenant, actor: &User, installment_id: u64, reason: &str) -> Done<()> {
    if reason.trim().is_empty() {
        return Ok(Err(CashAdvanceRefusal::NeedsReason));
    }
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.cash_advance().installment(scope, installment_id).await? else {
        return Ok(Err(CashAdvanceRefusal::UnknownInstallment));
    };

    laravel::db::transaction(async |_| {
        let Some(advance) = ports.cash_advance().find(scope, found.advance_id).await? else {
            return Ok(Err(CashAdvanceRefusal::UnknownAdvance));
        };
        ports.cash_advance().lock(scope, advance.employee_id).await?;
        if !ports
            .cash_advance()
            .set_installment(
                scope,
                installment_id,
                InstallmentStatus::Failed,
                InstallmentStatus::Waived,
                Some(reason.trim()),
            )
            .await?
        {
            return Ok(Err(CashAdvanceRefusal::NotFailed));
        }
        let entry = AuditEntry {
            action: AuditAction::InstallmentWaived,
            subject: format!("cash_advance:{}", advance.id),
            meta: json!({ "installment_id": installment_id, "amount": found.amount }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        if ports.cash_advance().all_done(scope, advance.id).await? {
            ports.cash_advance().settle(scope, advance.id, tenancy::today()).await?;
        }

        Ok(Ok(()))
    })
    .await
}
