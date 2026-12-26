//! How the connections to other systems are doing, worked out when somebody looks. Nothing is
//! written, and nothing that was sent or received is shown: only counts, times, and verdicts.

use laravel::time::ToSpan;

use crate::domains::integrations::application::ports::{HealthPorts, HealthProbes, Operators};
use crate::domains::integrations::domain::health::{
    ConnectionKind, Health, WINDOW_HOURS, assess, assess_machines, platform_managed,
};
use crate::domains::integrations::domain::{Connection, HealthRefusal};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// Every connection of the tenant, with the verdict on each. Only a person who manages integrations
/// over the whole company may look.
pub async fn read(
    ports: &impl HealthPorts,
    tenant: &Tenant,
    actor: &User,
) -> laravel::Result<Result<Health, HealthRefusal>> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(HealthRefusal::NotAllowed));
    }
    let scope = TenantScope::of(tenant);
    let now = laravel::now().timestamp();
    let since = now - WINDOW_HOURS.hours();
    let probes = ports.probes();

    let mut connections = vec![assess(
        now,
        "outbox",
        ConnectionKind::Outbox,
        "Webhook platform",
        &probes.outbox(scope, since).await?,
    )];
    let subscriptions = probes.subscriptions(scope, since).await?;
    if subscriptions.is_empty() {
        connections.push(Connection::not_configured(
            "subscriptions",
            ConnectionKind::Subscription,
            "Langganan webhook",
        ));
    }
    for watched in &subscriptions {
        connections.push(assess(
            now,
            &format!("subscription:{}", watched.id),
            ConnectionKind::Subscription,
            &watched.name,
            &watched.sample,
        ));
    }
    connections.push(assess(
        now,
        "accounting",
        ConnectionKind::Accounting,
        "Sistem akuntansi",
        &probes.accounting(scope, since).await?,
    ));
    connections.push(assess(
        now,
        "inbox",
        ConnectionKind::Inbox,
        "Webhook masuk e-sign",
        &probes.inbox(scope, since).await?,
    ));
    connections.push(assess_machines(now, &probes.machines(scope).await?));
    connections.push(assess(
        now,
        "email",
        ConnectionKind::Email,
        "Email notifikasi",
        &probes.email(tenant, since).await?,
    ));
    let accounts = probes.accounts_put_aside(scope).await?;
    connections.push(platform_managed(accounts.suspended, accounts.deleted));

    Ok(Ok(Health { at: now, connections }))
}
