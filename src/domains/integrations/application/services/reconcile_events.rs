//! Matching what HRMS published and sent against what the subscribers received: a run that finds the
//! deliveries that were never made and makes them, a run against the list of event ids a subscriber
//! gives, and sending what the subscriber lacks again. Only a person who manages integrations over
//! the whole company does any of it.

use crate::domains::integrations::application::ports::ReconciliationPorts;
use crate::domains::integrations::domain::{ReconciliationRefusal, Redelivery, Run};
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;
use laravel::time::Timestamp;

type Done<T> = laravel::Result<Result<T, ReconciliationRefusal>>;

pub async fn internal(
    ports: &impl ReconciliationPorts,
    tenant: &Tenant,
    actor: &User,
    from: Timestamp,
    to: Timestamp,
) -> Done<Run> {
    todo!("K15 internal")
}

pub async fn against_list(
    ports: &impl ReconciliationPorts,
    tenant: &Tenant,
    actor: &User,
    subscription_id: u64,
    from: Timestamp,
    to: Timestamp,
    file: &[u8],
) -> Done<Run> {
    todo!("K15 against_list")
}

pub async fn redeliver_missing(
    ports: &impl ReconciliationPorts,
    tenant: &Tenant,
    actor: &User,
    run_id: u64,
) -> Done<Redelivery> {
    todo!("K15 redeliver_missing")
}

pub async fn runs(ports: &impl ReconciliationPorts, tenant: &Tenant, actor: &User) -> Done<Vec<Run>> {
    todo!("K15 runs")
}

pub async fn run(ports: &impl ReconciliationPorts, tenant: &Tenant, actor: &User, id: u64) -> Done<Run> {
    todo!("K15 run")
}
