//! The numbers a person is taxed by, for the yearly file of withholding data. Payroll holds the
//! figures; this holds who they are.

use std::collections::HashMap;

use crate::domains::statutory::application::ports::{Ports, TaxIds, Taxpayers};
use crate::domains::statutory::domain::repositories::StatutoryRepository;
use crate::domains::statutory::domain::{Profile, Taxpayer};
use crate::shared::tenancy::TenantScope;

/// Each person's NIK and NPWP in full, and their tax status.
pub async fn identities(ports: &impl Ports, scope: TenantScope) -> laravel::Result<HashMap<u64, (Taxpayer, TaxIds)>> {
    let mut ids = ports.taxpayers().ids(scope).await?;
    let all = ports.taxpayers().all(scope).await?;

    Ok(all
        .into_iter()
        .map(|(id, taxpayer)| (id, (taxpayer, ids.remove(&id).unwrap_or_default())))
        .collect())
}

/// What is kept about each person's tax besides their numbers, by employee: whether they are a
/// foreign national and whether their tax is grossed up, which the withholding data says.
pub async fn profiles(ports: &impl Ports, scope: TenantScope) -> laravel::Result<HashMap<u64, Profile>> {
    Ok(ports
        .statutes()
        .profiles(scope)
        .await?
        .into_iter()
        .map(|profile| (profile.employee_id, profile))
        .collect())
}
