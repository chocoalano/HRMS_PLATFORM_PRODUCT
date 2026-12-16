//! What reimbursement tells payroll, through its root.

use std::collections::HashSet;

use laravel::time::civil::Date;

use crate::domains::payroll::application::ports::{CategoryUse, Claims};
use crate::domains::reimbursement::{Claim, ClaimStatus, ports, request_reimbursement};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

pub struct ReimbursedClaims;

impl Claims for ReimbursedClaims {
    async fn payable(&self, scope: TenantScope, through: Date) -> laravel::Result<Vec<Claim>> {
        request_reimbursement::payable(&ports(), scope, through).await
    }

    async fn taxable(&self, scope: TenantScope) -> laravel::Result<HashSet<u64>> {
        Ok(request_reimbursement::categories(&ports(), scope)
            .await?
            .into_iter()
            .filter(|category| category.taxable)
            .map(|category| category.id)
            .collect())
    }

    async fn category_use(&self, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<CategoryUse>> {
        let ports = ports();
        let claims = request_reimbursement::claims_between(&ports, scope, from, to).await?;

        Ok(request_reimbursement::categories(&ports, scope)
            .await?
            .into_iter()
            .map(|category| CategoryUse {
                used: claims
                    .iter()
                    .filter(|claim| claim.category_id == category.id && claim.status.counts())
                    .map(Claim::worth)
                    .sum(),
                name: category.name,
                per_year: category.per_year,
            })
            .collect())
    }

    async fn pending_between(&self, scope: TenantScope, from: Date, to: Date) -> laravel::Result<usize> {
        Ok(request_reimbursement::claims_between(&ports(), scope, from, to)
            .await?
            .iter()
            .filter(|claim| claim.status == ClaimStatus::Pending)
            .count())
    }

    async fn attach(&self, scope: TenantScope, ids: &[u64], cutoff_id: u64) -> laravel::Result<u64> {
        request_reimbursement::attach_to_cutoff(&ports(), scope, ids, cutoff_id).await
    }

    async fn detach(&self, scope: TenantScope, cutoff_id: u64) -> laravel::Result<u64> {
        request_reimbursement::detach_from_cutoff(&ports(), scope, cutoff_id).await
    }

    async fn reverse(&self, tenant: &Tenant, actor: &User, cutoff_id: u64) -> laravel::Result<u64> {
        request_reimbursement::reverse_cutoff(&ports(), tenant, actor, cutoff_id).await
    }

    async fn settle(&self, tenant: &Tenant, actor: &User, cutoff_id: u64, reference: &str) -> laravel::Result<u64> {
        request_reimbursement::settle_cutoff(&ports(), tenant, actor, cutoff_id, reference).await
    }
}
