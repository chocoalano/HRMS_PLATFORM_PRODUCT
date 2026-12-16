//! How withdrawals are taken back out of pay. Payroll asks for what is due in a period, ties it to
//! the period when it locks, takes it when the period is acknowledged, and lets go of it when the
//! period is opened again. A repayment the pay could not carry waits for finance to move it to a
//! later period or forgive it.

use serde_json::json;

use crate::domains::earned_wage::application::ports::{Journal, Ports};
use crate::domains::earned_wage::domain::policies::following;
use crate::domains::earned_wage::domain::repositories::EarnedWageRepository;
use crate::domains::earned_wage::domain::{AuditAction, AuditEntry, Withdrawal, WithdrawalStatus};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

pub const REPAID: &str = "hrms.earned_wage.repaid.v1";

/// Paid withdrawals no period carries, drawn in or before the pay period `through`.
pub async fn due(ports: &impl Ports, scope: TenantScope, through: &str) -> laravel::Result<Vec<Withdrawal>> {
    ports.earned_wage().repayable(scope, through).await
}

pub async fn attach_to_cutoff(
    ports: &impl Ports,
    scope: TenantScope,
    ids: &[u64],
    cutoff_id: u64,
) -> laravel::Result<u64> {
    ports.earned_wage().attach(scope, ids, cutoff_id).await
}

pub async fn fail_in_cutoff(
    ports: &impl Ports,
    scope: TenantScope,
    ids: &[u64],
    cutoff_id: u64,
) -> laravel::Result<u64> {
    ports.earned_wage().fail(scope, ids, cutoff_id).await
}

pub async fn detach_from_cutoff(ports: &impl Ports, scope: TenantScope, cutoff_id: u64) -> laravel::Result<u64> {
    ports.earned_wage().detach(scope, cutoff_id).await
}

/// Takes what an acknowledged period carried. Returns how many repayments it took.
pub async fn deduct_cutoff(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    cutoff_id: u64,
) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let taken = ports.earned_wage().deduct(scope, cutoff_id).await?;
    if taken.is_empty() {
        return Ok(0);
    }
    let total: i64 = taken.iter().map(Withdrawal::owed).sum();
    let entry = AuditEntry {
        action: AuditAction::Repaid,
        subject: format!("payroll_cutoff:{cutoff_id}"),
        meta: json!({ "withdrawals": taken.iter().map(|one| one.id).collect::<Vec<_>>(), "total": total }),
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;
    let payload = json!({ "cutoff_id": cutoff_id, "withdrawals": taken.len(), "total": total });
    ports
        .journal()
        .publish(
            tenant,
            Some(actor),
            REPAID,
            &format!("payroll_cutoff:{cutoff_id}"),
            payload,
        )
        .await?;

    Ok(taken.len())
}

/// Puts back what an acknowledged period had taken, as when it is opened again.
pub async fn reverse_cutoff(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    cutoff_id: u64,
) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let back = ports.earned_wage().reverse(scope, cutoff_id).await?;
    if !back.is_empty() {
        let entry = AuditEntry {
            action: AuditAction::RepaymentReversed,
            subject: format!("payroll_cutoff:{cutoff_id}"),
            meta: json!({ "withdrawals": back.iter().map(|one| one.id).collect::<Vec<_>>() }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
    }

    Ok(back.len())
}

/// Moves a failed repayment to the pay period after the one it failed in. `false` when it cannot be
/// moved.
pub async fn postpone(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    failed_in: &str,
) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);
    let Some(withdrawal) = ports.earned_wage().find(scope, id).await? else {
        return Ok(false);
    };
    let later = failed_in.max(withdrawal.period.as_str());
    let Some(to) = following(later) else {
        return Ok(false);
    };
    if !ports.earned_wage().postpone(scope, id, &to).await? {
        return Ok(false);
    }
    let entry = AuditEntry {
        action: AuditAction::RepaymentPostponed,
        subject: format!("earned_wage:{id}"),
        meta: json!({ "from": withdrawal.period, "to": to }),
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;

    Ok(true)
}

/// Forgives a failed repayment, with the reason. `false` when it cannot be forgiven.
pub async fn waive(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64, reason: &str) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);
    if !ports.earned_wage().waive(scope, id, reason.trim()).await? {
        return Ok(false);
    }
    let entry = AuditEntry {
        action: AuditAction::RepaymentWaived,
        subject: format!("earned_wage:{id}"),
        meta: json!({ "reason": reason.trim() }),
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;

    Ok(true)
}

/// How many withdrawals have not been answered for or are not known: what a period should not be
/// locked blind to.
pub async fn unsettled(ports: &impl Ports, scope: TenantScope) -> laravel::Result<usize> {
    Ok(ports
        .earned_wage()
        .all(scope)
        .await?
        .iter()
        .filter(|one| matches!(one.status, WithdrawalStatus::Requested | WithdrawalStatus::Unknown))
        .count())
}

/// What is owed back by someone who owes and may leave: the employees with a withdrawal still to be
/// taken out of pay.
pub async fn owing(ports: &impl Ports, scope: TenantScope) -> laravel::Result<std::collections::HashSet<u64>> {
    Ok(ports
        .earned_wage()
        .all(scope)
        .await?
        .iter()
        .filter(|one| one.status == WithdrawalStatus::Paid && one.repayment.owes())
        .map(|one| one.employee_id)
        .collect())
}

/// What is owed back in all.
pub async fn outstanding(ports: &impl Ports, scope: TenantScope) -> laravel::Result<i64> {
    Ok(ports
        .earned_wage()
        .all(scope)
        .await?
        .iter()
        .filter(|one| one.status == WithdrawalStatus::Paid && one.repayment.owes())
        .map(Withdrawal::owed)
        .sum())
}
