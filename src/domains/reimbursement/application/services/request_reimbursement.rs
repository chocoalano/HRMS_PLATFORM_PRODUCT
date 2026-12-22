//! Asking for reimbursement, answering it, and paying what was agreed.

use std::collections::HashMap;

use laravel::time::civil::Date;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::domains::approvals::{
    Actor, ApprovalRefusal, Check, Pool, Reply, State, Subject, Submission, run_approvals,
};
use crate::domains::organization::{People as _, Person, Ports as _, manage_delegations};
use crate::domains::reimbursement::application::commands::Asking;
use crate::domains::reimbursement::application::ports::{Journal, Ports, PrivateFiles};
use crate::domains::reimbursement::domain::repositories::ReimbursementRepository;
use crate::domains::reimbursement::domain::{
    AuditAction, AuditEntry, Category, CategoryDetails, Claim, ClaimStatus, MAX_AMOUNT, MAX_RECEIPT_BYTES,
    ReceiptReading, ReimbursementRefusal, check_approved, check_date, check_limits, eligible, gap_exceeds,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::branch_access;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, ReimbursementRefusal>>;

pub const PAID: &str = "hrms.reimbursement.paid.v1";

pub async fn categories(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Category>> {
    ports.reimbursement().categories(scope).await
}

/// Adds a category, or changes the one with this id.
pub async fn save_category(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: Option<u64>,
    details: CategoryDetails,
) -> Done<Category> {
    let scope = TenantScope::of(tenant);
    let limits = [details.per_claim, details.per_month, details.per_year];
    if limits
        .into_iter()
        .flatten()
        .any(|limit| !(1..=MAX_AMOUNT).contains(&limit))
    {
        return Ok(Err(ReimbursementRefusal::BadLimit));
    }
    let name = details.name.trim().to_owned();
    let details = CategoryDetails { name, ..details };

    laravel::db::transaction(async |_| {
        let held = ports.reimbursement().categories(scope).await?;
        if held
            .iter()
            .any(|one| Some(one.id) != id && one.name.eq_ignore_ascii_case(&details.name))
        {
            return Ok(Err(ReimbursementRefusal::DuplicateName));
        }
        let Some(saved) = ports.reimbursement().save_category(scope, id, &details).await? else {
            return Ok(Err(ReimbursementRefusal::UnknownCategory));
        };
        let entry = AuditEntry {
            action: AuditAction::CategorySaved,
            subject: format!("reimbursement_category:{}", saved.id),
            meta: json!({
                "name": saved.name,
                "per_claim": saved.per_claim,
                "per_month": saved.per_month,
                "per_year": saved.per_year,
                "taxable": saved.taxable,
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(saved))
    })
    .await
}

pub async fn archive_category(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        if !ports.reimbursement().archive_category(scope, id).await? {
            return Ok(Err(ReimbursementRefusal::UnknownCategory));
        }
        let entry = AuditEntry {
            action: AuditAction::CategoryArchived,
            subject: format!("reimbursement_category:{id}"),
            meta: json!({}),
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

fn sha256_hex(contents: &[u8]) -> String {
    Sha256::digest(contents)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn first_of_month(day: Date) -> Date {
    day.first_of_month()
}

pub async fn request(ports: &impl Ports, tenant: &Tenant, actor: &User, asked: Asking) -> Done<Claim> {
    let scope = TenantScope::of(tenant);
    let Some(person) = manage_delegations::person_of(ports.organization(), scope, actor.id).await? else {
        return Ok(Err(ReimbursementRefusal::NoRecord));
    };
    let Some(category) = ports
        .reimbursement()
        .categories(scope)
        .await?
        .into_iter()
        .find(|one| one.id == asked.category_id)
    else {
        return Ok(Err(ReimbursementRefusal::UnknownCategory));
    };
    if category.archived {
        return Ok(Err(ReimbursementRefusal::Archived));
    }
    let today = tenancy::today();
    let served = person.joined_on.map_or(0, |joined| months_between(joined, today));
    if !eligible(served, &category) {
        return Ok(Err(ReimbursementRefusal::NotEligible));
    }
    if let Err(refusal) = check_date(asked.expense_date, today)? {
        return Ok(Err(refusal));
    }
    if !(1..=MAX_AMOUNT).contains(&asked.amount) {
        return Ok(Err(ReimbursementRefusal::BadAmount));
    }
    let receipt_hash = match &asked.receipt {
        Some(receipt) if receipt.contents.is_empty() || receipt.contents.len() > MAX_RECEIPT_BYTES => {
            return Ok(Err(ReimbursementRefusal::BadReceipt));
        }
        Some(receipt) => Some(sha256_hex(&receipt.contents)),
        None if category.needs_receipt => return Ok(Err(ReimbursementRefusal::NeedsReceipt)),
        None => None,
    };
    // Written before the transaction: a file left behind by a refusal is removed below.
    let kept = match &asked.receipt {
        Some(receipt) => Some((
            receipt.name.clone(),
            ports.files().keep(tenant, &receipt.contents).await?,
        )),
        None => None,
    };
    let outcome = laravel::db::transaction(async |_| {
        ports.reimbursement().lock(scope, person.id).await?;
        if let Some(hash) = &receipt_hash {
            // One file at a time, whoever sends it: the person's lock does not hold others back.
            ports.reimbursement().lock_receipt(scope, hash).await?;
            if ports.reimbursement().receipt_taken(scope, hash).await? {
                return Ok(Err(ReimbursementRefusal::DuplicateReceipt));
            }
        }
        // What was read from this very file for this person, never what the form says was read.
        let reading = match &receipt_hash {
            Some(hash) => ports.reimbursement().reading_of(scope, person.id, hash).await?,
            None => None,
        };
        if ports
            .reimbursement()
            .same_claim(scope, person.id, category.id, asked.expense_date, asked.amount)
            .await?
        {
            return Ok(Err(ReimbursementRefusal::DuplicateClaim));
        }
        let month_from = first_of_month(asked.expense_date);
        let month_to = month_from.last_of_month();
        let year_from = Date::new(asked.expense_date.year(), 1, 1)?;
        let year_to = Date::new(asked.expense_date.year(), 12, 31)?;
        let held_month = ports
            .reimbursement()
            .held(scope, person.id, category.id, month_from, month_to)
            .await?;
        let held_year = ports
            .reimbursement()
            .held(scope, person.id, category.id, year_from, year_to)
            .await?;
        if let Err(refusal) = check_limits(&category, asked.amount, held_month, held_year) {
            return Ok(Err(refusal));
        }
        let made = ports
            .reimbursement()
            .add(
                scope,
                Claim {
                    id: 0,
                    employee_id: person.id,
                    category_id: category.id,
                    amount: asked.amount,
                    expense_date: asked.expense_date,
                    description: asked.description.trim().to_owned(),
                    receipt_name: kept.as_ref().map(|(name, _)| name.clone()),
                    receipt_path: kept.as_ref().map(|(_, path)| path.clone()),
                    receipt_sha256: receipt_hash.clone(),
                    status: ClaimStatus::Pending,
                    requested_by_sub: actor.sub.clone(),
                    cutoff_id: None,
                    paid_at: None,
                    paid_ref: None,
                    approved_amount: None,
                    approval_note: None,
                    created_at: laravel::now().timestamp(),
                },
            )
            .await?;
        let submission = Submission {
            subject: Subject::Reimbursement,
            subject_id: made.id,
            employee_id: person.id,
            requested_by_sub: actor.sub.clone(),
            title: format!("{} {}", category.name, person.name),
            detail: format!(
                "{} · {} · {}",
                made.expense_date.strftime("%d/%m/%Y"),
                rupiah(made.amount),
                made.description
            ),
            evidence_url: made
                .receipt_path
                .is_some()
                .then(|| format!("/reimbursements/receipts/{}", made.id)),
            checks: checks_of(&category, &made, held_month, held_year, reading.as_ref()),
            adjustable: Some(made.amount),
        };
        run_approvals::submit(ports.approvals(), tenant, actor, submission).await?;
        if let (Some(hash), Some(_)) = (&receipt_hash, &reading) {
            ports
                .reimbursement()
                .link_reading(scope, person.id, hash, made.id)
                .await?;
        }
        let entry = AuditEntry {
            action: AuditAction::Requested,
            subject: format!("reimbursement_claim:{}", made.id),
            meta: json!({
                "employee_id": person.id,
                "category_id": category.id,
                "expense_date": made.expense_date.to_string(),
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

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

/// What an approver should see beside the claim: the limits it counts against, and the paper.
fn checks_of(
    category: &Category,
    claim: &Claim,
    held_month: i64,
    held_year: i64,
    reading: Option<&ReceiptReading>,
) -> Vec<Check> {
    let mut checks = Vec::new();
    if let Some(limit) = category.per_claim {
        checks.push(Check::new(
            "Batas per klaim",
            format!("{} dari {}", rupiah(claim.amount), rupiah(limit)),
            true,
        ));
    }
    if let Some(limit) = category.per_month {
        checks.push(Check::new(
            "Batas bulan itu",
            format!("{} dari {}", rupiah(held_month + claim.amount), rupiah(limit)),
            true,
        ));
    }
    if let Some(limit) = category.per_year {
        checks.push(Check::new(
            "Batas tahun itu",
            format!("{} dari {}", rupiah(held_year + claim.amount), rupiah(limit)),
            true,
        ));
    }
    let paper = if claim.receipt_path.is_some() {
        "Terlampir"
    } else {
        "Tidak diwajibkan"
    };
    checks.push(Check::new("Struk", paper, true));
    if let Some(reading) = reading {
        checks.extend(reading_checks(claim, reading));
    }

    checks
}

/// What the reader found, for an approver to weigh against the claim: the reading itself, and a
/// warning when its total is not the amount claimed. The approver decides; the claim is not held.
fn reading_checks(claim: &Claim, reading: &ReceiptReading) -> Vec<Check> {
    let mut parts = Vec::new();
    if let Some(merchant) = &reading.merchant {
        parts.push(merchant.clone());
    }
    if let Some(date) = reading.date {
        parts.push(date.strftime("%d/%m/%Y").to_string());
    }
    if let Some(total) = reading.total {
        parts.push(rupiah(total));
    }
    if let Some(bps) = reading.confidence_bps {
        parts.push(format!("keyakinan {}%", bps / 100));
    }
    let mut checks = vec![Check::new("Hasil baca struk (usulan mesin)", parts.join(" · "), true)];
    if let Some(total) = reading.total {
        let exceeds = gap_exceeds(total, claim.amount);
        let value = if exceeds {
            format!(
                "Struk terbaca {}, klaim {}: selisih lebih dari 1%. Periksa struknya.",
                rupiah(total),
                rupiah(claim.amount)
            )
        } else {
            format!("Struk terbaca {}, klaim {}", rupiah(total), rupiah(claim.amount))
        };
        checks.push(Check::new("Total struk dan klaim", value, !exceeds));
    }

    checks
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

/// Why an answer was not taken.
#[derive(Clone, Copy, Debug)]
pub enum Refused {
    Reimbursement(ReimbursementRefusal),
    Approval(ApprovalRefusal),
}

/// Answers a claim. An approver may agree to less than was asked, and then must say why; without an
/// amount the claim keeps what it is worth now, which is what was asked unless an earlier turn
/// agreed to less.
pub async fn decide(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    actor: &Actor,
    id: u64,
    reply: Reply<'_>,
    agreed: Option<i64>,
) -> laravel::Result<Result<(), Refused>> {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.reimbursement().find(scope, id).await? else {
        return Ok(Err(Refused::Reimbursement(ReimbursementRefusal::UnknownClaim)));
    };
    let agreed = if reply.approved { agreed } else { None };
    if let Some(amount) = agreed
        && let Err(refusal) = check_approved(found.amount, amount, reply.note)
    {
        return Ok(Err(Refused::Reimbursement(refusal)));
    }
    let reason = reply.note.map(str::trim).filter(|note| !note.is_empty());
    // What the next approver and the employee read of the turn: the sums, then the reason.
    let said = agreed.filter(|amount| *amount < found.amount).map(|amount| {
        let said = format!(
            "Disetujui {} dari {}. {}",
            rupiah(amount),
            rupiah(found.amount),
            reason.unwrap_or_default()
        );

        said.chars().take(300).collect::<String>()
    });
    let reply = Reply {
        note: said.as_deref().or(reply.note),
        ..reply
    };

    laravel::db::transaction(async |_| {
        ports.reimbursement().lock(scope, found.employee_id).await?;
        let Some(current) = ports.reimbursement().find(scope, id).await? else {
            return Ok(Err(Refused::Reimbursement(ReimbursementRefusal::UnknownClaim)));
        };
        let waiting = run_approvals::of(ports.approvals(), scope, Subject::Reimbursement, &[id]).await?;
        let Some(approval) = waiting.first() else {
            return Ok(Err(Refused::Reimbursement(ReimbursementRefusal::UnknownClaim)));
        };
        if reply.approved
            && let Some(amount) = agreed
            && amount > current.worth()
            && let Some(refusal) = outgrows_limits(ports, scope, &current, amount).await?
        {
            return Ok(Err(Refused::Reimbursement(refusal)));
        }
        let answered = run_approvals::decide(ports.approvals(), tenant, user, actor, approval.id, reply).await?;
        let after = match answered {
            Ok(after) => after,
            Err(refusal) => return Ok(Err(Refused::Approval(refusal))),
        };
        if reply.approved
            && let Some(refusal) = agree(ports, tenant, user, &current, agreed, reason).await?
        {
            return Ok(Err(Refused::Reimbursement(refusal)));
        }

        apply(ports, tenant, Some(user), &current, after.state).await
    })
    .await
}

/// Whether agreeing to more than the claim is worth now would go over its category's limits, now
/// that others may hold what it once held.
async fn outgrows_limits(
    ports: &impl Ports,
    scope: TenantScope,
    claim: &Claim,
    amount: i64,
) -> laravel::Result<Option<ReimbursementRefusal>> {
    let Some(category) = ports
        .reimbursement()
        .categories(scope)
        .await?
        .into_iter()
        .find(|one| one.id == claim.category_id)
    else {
        return Ok(None);
    };
    let month_from = first_of_month(claim.expense_date);
    let year_from = Date::new(claim.expense_date.year(), 1, 1)?;
    let year_to = Date::new(claim.expense_date.year(), 12, 31)?;
    let held_month = ports
        .reimbursement()
        .held(
            scope,
            claim.employee_id,
            category.id,
            month_from,
            month_from.last_of_month(),
        )
        .await?;
    let held_year = ports
        .reimbursement()
        .held(scope, claim.employee_id, category.id, year_from, year_to)
        .await?;

    // What the claim holds now is in both sums.
    Ok(check_limits(&category, amount, held_month - claim.worth(), held_year - claim.worth()).err())
}

/// Keeps what this turn agreed to on the claim, and says so in the audit when it is not what the
/// claim was worth until now. Without an amount the claim stays as it is.
async fn agree(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    claim: &Claim,
    agreed: Option<i64>,
    reason: Option<&str>,
) -> laravel::Result<Option<ReimbursementRefusal>> {
    let scope = TenantScope::of(tenant);
    let amount = agreed.unwrap_or_else(|| claim.worth());
    let note = if amount < claim.amount {
        reason.or(claim.approval_note.as_deref())
    } else {
        None
    };
    if (agreed.is_some() || claim.approved_amount.is_none())
        && !ports
            .reimbursement()
            .set_approved(scope, claim.id, amount, note)
            .await?
    {
        return Ok(Some(ReimbursementRefusal::NotPending));
    }
    if amount != claim.worth() {
        let entry = AuditEntry {
            action: AuditAction::AmountAdjusted,
            subject: format!("reimbursement_claim:{}", claim.id),
            meta: json!({
                "employee_id": claim.employee_id,
                "requested_amount": claim.amount,
                "from": claim.worth(),
                "to": amount,
            }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;
    }

    Ok(None)
}

/// What a settled approval means for the claim. `by` is `None` when a deadline gave the last answer.
async fn apply(
    ports: &impl Ports,
    tenant: &Tenant,
    by: Option<&User>,
    found: &Claim,
    state: State,
) -> laravel::Result<Result<(), Refused>> {
    let scope = TenantScope::of(tenant);
    let (status, action) = match state {
        State::Approved => (ClaimStatus::Approved, AuditAction::Approved),
        State::Rejected => (ClaimStatus::Rejected, AuditAction::Rejected),
        State::Pending | State::Cancelled => return Ok(Ok(())),
    };
    if !ports
        .reimbursement()
        .set_status(scope, found.id, ClaimStatus::Pending, status)
        .await?
    {
        return Ok(Err(Refused::Reimbursement(ReimbursementRefusal::NotPending)));
    }
    let agreed = if status == ClaimStatus::Approved {
        ports
            .reimbursement()
            .find(scope, found.id)
            .await?
            .map(|claim| claim.worth())
    } else {
        None
    };
    let entry = AuditEntry {
        action,
        subject: format!("reimbursement_claim:{}", found.id),
        meta: json!({ "employee_id": found.employee_id, "requested_amount": found.amount, "approved_amount": agreed }),
    };
    ports.journal().audit(tenant, by, entry).await?;

    Ok(Ok(()))
}

/// Takes back a claim while it waits, by whoever asked it.
pub async fn cancel(ports: &impl Ports, tenant: &Tenant, user: &User, actor: &Actor, id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.reimbursement().find(scope, id).await? else {
        return Ok(Err(ReimbursementRefusal::UnknownClaim));
    };
    let own = actor.employee_id == Some(found.employee_id) || actor.sub == found.requested_by_sub;
    if !own {
        return Ok(Err(ReimbursementRefusal::NotTheirs));
    }

    laravel::db::transaction(async |_| {
        ports.reimbursement().lock(scope, found.employee_id).await?;
        if found.status != ClaimStatus::Pending {
            return Ok(Err(ReimbursementRefusal::NotPending));
        }
        if run_approvals::cancel(ports.approvals(), tenant, user, actor, Subject::Reimbursement, id)
            .await?
            .is_err()
        {
            return Ok(Err(ReimbursementRefusal::NotPending));
        }
        if !ports
            .reimbursement()
            .set_status(scope, id, ClaimStatus::Pending, ClaimStatus::Cancelled)
            .await?
        {
            return Ok(Err(ReimbursementRefusal::NotPending));
        }
        let entry = AuditEntry {
            action: AuditAction::Cancelled,
            subject: format!("reimbursement_claim:{id}"),
            meta: json!({ "employee_id": found.employee_id }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// What is told of a paid claim: `amount` is what was paid, which is `approved_amount`; the sum that
/// was asked is `requested_amount`.
fn paid_payload(claim: &Claim, via: &str) -> serde_json::Value {
    json!({
        "claim_id": claim.id,
        "employee_id": claim.employee_id,
        "amount": claim.worth(),
        "requested_amount": claim.amount,
        "approved_amount": claim.worth(),
        "via": via,
    })
}

/// Marks an approved claim paid outside payroll, with the reference of the payment.
pub async fn mark_paid(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64, reference: &str) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.reimbursement().find(scope, id).await? else {
        return Ok(Err(ReimbursementRefusal::UnknownClaim));
    };
    if !branch_access::sees(found.employee_id) {
        return Ok(Err(ReimbursementRefusal::UnknownClaim));
    }

    laravel::db::transaction(async |_| {
        ports.reimbursement().lock(scope, found.employee_id).await?;
        if found.cutoff_id.is_some() {
            return Ok(Err(ReimbursementRefusal::InPayroll));
        }
        if !ports
            .reimbursement()
            .mark_paid(scope, id, reference.trim(), &user.sub)
            .await?
        {
            return Ok(Err(ReimbursementRefusal::NotApproved));
        }
        let entry = AuditEntry {
            action: AuditAction::Paid,
            subject: format!("reimbursement_claim:{id}"),
            meta: json!({ "employee_id": found.employee_id, "reference": reference.trim(), "via": "direct" }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;
        let payload = paid_payload(&found, "direct");
        ports
            .journal()
            .publish(tenant, Some(user), PAID, &format!("reimbursement_claim:{id}"), payload)
            .await?;

        Ok(Ok(()))
    })
    .await
}

/// The receipt behind a claim, for whoever asked it, an approver of it, or HR. Looking is recorded.
pub async fn receipt(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    actor: &Actor,
    id: u64,
) -> laravel::Result<Option<(String, Vec<u8>)>> {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.reimbursement().find(scope, id).await? else {
        return Ok(None);
    };
    let (Some(name), Some(path)) = (found.receipt_name.clone(), found.receipt_path.clone()) else {
        return Ok(None);
    };
    let approves = run_approvals::of(ports.approvals(), scope, Subject::Reimbursement, &[id])
        .await?
        .iter()
        .flat_map(|request| &request.steps)
        .any(|step| {
            step.approver_id.is_some() && step.approver_id == actor.employee_id
                || actor.finance && step.pool == Some(Pool::Finance)
        });
    let may = approves
        || actor.employee_id == Some(found.employee_id)
        || actor.manages.contains(&Subject::Reimbursement) && branch_access::sees(found.employee_id);
    if !may {
        return Ok(None);
    }
    let contents = ports.files().read(&path).await?;
    let entry = AuditEntry {
        action: AuditAction::ReceiptViewed,
        subject: format!("reimbursement_claim:{id}"),
        meta: json!({ "employee_id": found.employee_id }),
    };
    ports.journal().audit(tenant, Some(user), entry).await?;

    Ok(Some((name, contents)))
}

/// One person's claims.
pub async fn claims_of(ports: &impl Ports, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Claim>> {
    ports.reimbursement().of(scope, employee_id).await
}

/// Everyone's claims dated in a stretch, those of people this account may not see left out.
pub async fn claims_between(
    ports: &impl Ports,
    scope: TenantScope,
    from: Date,
    to: Date,
) -> laravel::Result<Vec<Claim>> {
    Ok(ports
        .reimbursement()
        .between(scope, from, to)
        .await?
        .into_iter()
        .filter(|claim| branch_access::sees(claim.employee_id))
        .collect())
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

/// Whether the person is still someone claims may be made for.
pub fn may_claim(person: &Person) -> bool {
    person.here() && !person.suspended
}

/// Approved claims no period carries yet, dated no later than `through`.
pub async fn payable(ports: &impl Ports, scope: TenantScope, through: Date) -> laravel::Result<Vec<Claim>> {
    ports.reimbursement().payable(scope, through).await
}

/// Ties approved claims to the payroll period that carries them. Returns how many it tied.
pub async fn attach_to_cutoff(
    ports: &impl Ports,
    scope: TenantScope,
    ids: &[u64],
    cutoff_id: u64,
) -> laravel::Result<u64> {
    ports.reimbursement().attach(scope, ids, cutoff_id).await
}

/// Lets go of what a period carried, as when it is opened again. Returns how many.
pub async fn detach_from_cutoff(ports: &impl Ports, scope: TenantScope, cutoff_id: u64) -> laravel::Result<u64> {
    ports.reimbursement().detach(scope, cutoff_id).await
}

/// Takes back what an acknowledged period paid, when it is opened again: the claims are approved
/// again, and a period that carries them next pays them. Returns how many.
pub async fn reverse_cutoff(ports: &impl Ports, tenant: &Tenant, actor: &User, cutoff_id: u64) -> laravel::Result<u64> {
    let scope = TenantScope::of(tenant);
    let taken_back = ports.reimbursement().reverse(scope, cutoff_id).await?;
    for claim in &taken_back {
        let entry = AuditEntry {
            action: AuditAction::PaymentReversed,
            subject: format!("reimbursement_claim:{}", claim.id),
            meta: json!({ "employee_id": claim.employee_id, "cutoff_id": cutoff_id }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
    }

    Ok(u64::try_from(taken_back.len()).unwrap_or(u64::MAX))
}

/// Pays what a period carries, when the period is acknowledged. Returns how many.
pub async fn settle_cutoff(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    cutoff_id: u64,
    reference: &str,
) -> laravel::Result<u64> {
    let scope = TenantScope::of(tenant);
    let carried = ports.reimbursement().in_cutoff(scope, cutoff_id).await?;
    let paid = ports
        .reimbursement()
        .settle(scope, cutoff_id, reference, &actor.sub)
        .await?;
    for claim in carried.iter().filter(|claim| claim.status == ClaimStatus::Approved) {
        let entry = AuditEntry {
            action: AuditAction::Paid,
            subject: format!("reimbursement_claim:{}", claim.id),
            meta: json!({ "employee_id": claim.employee_id, "reference": reference, "via": "payroll", "cutoff_id": cutoff_id }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        let payload = paid_payload(claim, "payroll");
        ports
            .journal()
            .publish(
                tenant,
                Some(actor),
                PAID,
                &format!("reimbursement_claim:{}", claim.id),
                payload,
            )
            .await?;
    }

    Ok(paid)
}
