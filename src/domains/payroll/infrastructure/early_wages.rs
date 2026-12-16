//! What earned wage tells payroll, through its root.

use std::collections::HashSet;

use crate::domains::earned_wage::{Withdrawal, ports, repay_by_payroll};
use crate::domains::payroll::application::ports::EarnedWages;
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

pub struct EarlyWages;

impl EarnedWages for EarlyWages {
    async fn due(&self, scope: TenantScope, period: &str) -> laravel::Result<Vec<Withdrawal>> {
        repay_by_payroll::due(&ports(), scope, period).await
    }

    async fn attach(&self, scope: TenantScope, ids: &[u64], cutoff_id: u64) -> laravel::Result<u64> {
        repay_by_payroll::attach_to_cutoff(&ports(), scope, ids, cutoff_id).await
    }

    async fn fail(&self, scope: TenantScope, ids: &[u64], cutoff_id: u64) -> laravel::Result<u64> {
        repay_by_payroll::fail_in_cutoff(&ports(), scope, ids, cutoff_id).await
    }

    async fn detach(&self, scope: TenantScope, cutoff_id: u64) -> laravel::Result<u64> {
        repay_by_payroll::detach_from_cutoff(&ports(), scope, cutoff_id).await
    }

    async fn deduct(&self, tenant: &Tenant, actor: &User, cutoff_id: u64) -> laravel::Result<usize> {
        repay_by_payroll::deduct_cutoff(&ports(), tenant, actor, cutoff_id).await
    }

    async fn reverse(&self, tenant: &Tenant, actor: &User, cutoff_id: u64) -> laravel::Result<usize> {
        repay_by_payroll::reverse_cutoff(&ports(), tenant, actor, cutoff_id).await
    }

    async fn postpone(
        &self,
        tenant: &Tenant,
        actor: &User,
        withdrawal_id: u64,
        failed_in: &str,
    ) -> laravel::Result<bool> {
        repay_by_payroll::postpone(&ports(), tenant, actor, withdrawal_id, failed_in).await
    }

    async fn waive(&self, tenant: &Tenant, actor: &User, withdrawal_id: u64, reason: &str) -> laravel::Result<bool> {
        repay_by_payroll::waive(&ports(), tenant, actor, withdrawal_id, reason).await
    }

    async fn unsettled(&self, scope: TenantScope) -> laravel::Result<usize> {
        repay_by_payroll::unsettled(&ports(), scope).await
    }

    async fn owing(&self, scope: TenantScope) -> laravel::Result<HashSet<u64>> {
        repay_by_payroll::owing(&ports(), scope).await
    }
}
