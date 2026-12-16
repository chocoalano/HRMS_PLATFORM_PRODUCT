//! What `statutory` figures, through its root.

use std::collections::HashMap;

use crate::domains::payroll::application::ports::Statutory;
use crate::domains::statutory::{self, Assessment, Profile, Request, TaxIds, Taxpayer};
use crate::shared::tenancy::TenantScope;

pub struct StatutoryRules;

impl Statutory for StatutoryRules {
    async fn enabled(&self, scope: TenantScope) -> laravel::Result<bool> {
        statutory::enabled(&statutory::ports(), scope).await
    }

    async fn assess(&self, scope: TenantScope, request: &Request) -> laravel::Result<Assessment> {
        statutory::assess_period(&statutory::ports(), scope, request).await
    }

    async fn identities(&self, scope: TenantScope) -> laravel::Result<HashMap<u64, (Taxpayer, TaxIds)>> {
        statutory::report_withholding::identities(&statutory::ports(), scope).await
    }

    async fn profiles(&self, scope: TenantScope) -> laravel::Result<HashMap<u64, Profile>> {
        statutory::report_withholding::profiles(&statutory::ports(), scope).await
    }
}
