//! What cash advances tell payroll, through their root.

use std::collections::{HashMap, HashSet};

use crate::domains::cash_advance::{AdvanceStatus, Installment, InstallmentStatus, ports, request_cash_advance};
use crate::domains::payroll::application::ports::Advances;
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

pub struct LentAdvances;

impl Advances for LentAdvances {
    async fn due(&self, scope: TenantScope, period: &str) -> laravel::Result<Vec<(u64, Installment)>> {
        request_cash_advance::due(&ports(), scope, period).await
    }

    async fn deduction_percent(&self, scope: TenantScope) -> laravel::Result<u8> {
        Ok(request_cash_advance::policy(&ports(), scope).await?.deduction_percent)
    }

    async fn attach(&self, scope: TenantScope, ids: &[u64], cutoff_id: u64) -> laravel::Result<u64> {
        request_cash_advance::attach_to_cutoff(&ports(), scope, ids, cutoff_id).await
    }

    async fn fail(&self, scope: TenantScope, ids: &[u64], cutoff_id: u64) -> laravel::Result<u64> {
        request_cash_advance::fail_in_cutoff(&ports(), scope, ids, cutoff_id).await
    }

    async fn detach(&self, scope: TenantScope, cutoff_id: u64) -> laravel::Result<u64> {
        request_cash_advance::detach_from_cutoff(&ports(), scope, cutoff_id).await
    }

    async fn reverse(&self, tenant: &Tenant, actor: &User, cutoff_id: u64) -> laravel::Result<usize> {
        request_cash_advance::reverse_cutoff(&ports(), tenant, actor, cutoff_id).await
    }

    async fn deduct(&self, tenant: &Tenant, actor: &User, cutoff_id: u64) -> laravel::Result<usize> {
        request_cash_advance::deduct_cutoff(&ports(), tenant, actor, cutoff_id).await
    }

    async fn postpone(&self, tenant: &Tenant, actor: &User, installment_id: u64) -> laravel::Result<bool> {
        Ok(request_cash_advance::postpone(&ports(), tenant, actor, installment_id)
            .await?
            .is_ok())
    }

    async fn waive(&self, tenant: &Tenant, actor: &User, installment_id: u64, reason: &str) -> laravel::Result<bool> {
        Ok(
            request_cash_advance::waive(&ports(), tenant, actor, installment_id, reason)
                .await?
                .is_ok(),
        )
    }

    async fn owing(&self, scope: TenantScope) -> laravel::Result<HashSet<u64>> {
        Ok(request_cash_advance::lines_all(&ports(), scope)
            .await?
            .into_iter()
            .filter(|line| line.advance.status == AdvanceStatus::Active)
            .filter(|line| {
                line.installments
                    .iter()
                    .any(|one| matches!(one.status, InstallmentStatus::Scheduled | InstallmentStatus::Failed))
            })
            .map(|line| line.advance.employee_id)
            .collect())
    }

    async fn outstanding(&self, scope: TenantScope) -> laravel::Result<i64> {
        request_cash_advance::outstanding(&ports(), scope).await
    }

    async fn lent(&self, scope: TenantScope, period: &str) -> laravel::Result<HashMap<u64, (i64, i64)>> {
        request_cash_advance::lent_in(&ports(), scope, period).await
    }
}
