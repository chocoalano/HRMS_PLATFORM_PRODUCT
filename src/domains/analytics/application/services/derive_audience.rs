//! How far a person's view reaches, worked out here from what they hold and never from what they send.

use crate::domains::analytics::application::ports::{Audiences, Ports, Scoped};
use crate::domains::analytics::domain::AnalyticsRefusal;
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;

/// The audience and the people it reaches, or a refusal when the person may not look at all. Ask again
/// on every reading, a job's included: a permission taken away since is taken away here.
pub async fn run(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
) -> laravel::Result<Result<Scoped, AnalyticsRefusal>> {
    Ok(ports
        .audiences()
        .of(tenant, user)
        .await?
        .ok_or(AnalyticsRefusal::NotAllowed))
}
