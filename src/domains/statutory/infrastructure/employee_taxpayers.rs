//! What employees tell of the people it keeps, through its root.

use std::collections::HashMap;

use laravel::time::civil::Date;

use crate::domains::employees::{manage_identity, ports};
use crate::domains::statutory::application::ports::{TaxIds, Taxpayers};
use crate::domains::statutory::domain::Taxpayer;
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

pub struct EmployeeTaxpayers;

impl Taxpayers for EmployeeTaxpayers {
    async fn all(&self, scope: TenantScope) -> laravel::Result<HashMap<u64, Taxpayer>> {
        Ok(manage_identity::tax_profiles(&ports(), scope)
            .await?
            .into_iter()
            .map(|(id, profile)| {
                (
                    id,
                    Taxpayer {
                        status: profile.ptkp_status,
                        has_nik: profile.nik.is_some(),
                        has_npwp: profile.npwp.is_some(),
                    },
                )
            })
            .collect())
    }

    async fn ids(&self, scope: TenantScope) -> laravel::Result<HashMap<u64, TaxIds>> {
        Ok(manage_identity::tax_profiles(&ports(), scope)
            .await?
            .into_iter()
            .map(|(id, profile)| {
                (
                    id,
                    TaxIds {
                        nik: profile.nik,
                        npwp: profile.npwp,
                    },
                )
            })
            .collect())
    }

    async fn set_status(
        &self,
        tenant: &Tenant,
        actor: &User,
        employee_id: u64,
        status: Option<&str>,
        today: Date,
    ) -> laravel::Result<bool> {
        manage_identity::set_tax_status(&ports(), tenant, actor, employee_id, status, today).await
    }
}
