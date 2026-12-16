//! The time zone a company's calendar days are read by.

use laravel::db;
use serde_json::json;

use crate::domains::organization::application::ports::{Journal, PayCalendar, Ports};
use crate::domains::organization::domain::repositories::{StructureRepository, TimeZoneRepository};
use crate::domains::organization::domain::{AuditAction, AuditEntry, TIME_ZONE_CHANGED, ZoneRefusal};
use crate::shared::auth::User;
use crate::shared::tenancy::zone::{self, Choice, TenantZone};
use crate::shared::tenancy::{Tenant, TenantScope};

/// What the setting page shows.
pub struct Overview {
    pub zone: TenantZone,
    /// Every zone there is to choose from.
    pub choices: Vec<Choice>,
    /// Periods whose figures are fixed and not yet acknowledged, which the change would meet.
    pub fixed_periods: usize,
}

pub async fn overview(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Overview> {
    let now = laravel::now().timestamp();

    Ok(Overview {
        zone: ports.zones().current(scope).await?,
        choices: zone::choices(now),
        fixed_periods: ports.pay().fixed_periods(scope).await?,
    })
}

/// Chooses the zone. Days already kept stay as they are; days read from now on follow the new one.
/// While periods are fixed and unacknowledged the change needs `knows`: the person said they know
/// what it does to them. It is not a ban, because a company that picked the wrong zone must be able
/// to put it right however long a period waits for finance.
pub async fn change(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    asked: &str,
    knows: bool,
) -> laravel::Result<Result<(), ZoneRefusal>> {
    let scope = TenantScope::of(tenant);
    let Some(to) = TenantZone::named(asked) else {
        return Ok(Err(ZoneRefusal::Unknown));
    };

    db::transaction(async |_| {
        ports.structure().lock(scope).await?;
        let from = ports.zones().current(scope).await?;
        if from.name() == to.name() {
            return Ok(Ok(()));
        }
        let fixed = ports.pay().fixed_periods(scope).await?;
        if fixed > 0 && !knows {
            return Ok(Err(ZoneRefusal::PeriodsFixed(fixed)));
        }

        ports.zones().save(scope, &to).await?;
        let subject = "time_zone".to_owned();
        let entry = AuditEntry {
            action: AuditAction::TimeZoneChanged,
            subject: subject.clone(),
            meta: json!({ "from": from.name(), "to": to.name(), "fixed_periods": fixed }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        ports
            .journal()
            .publish(
                tenant,
                Some(actor),
                TIME_ZONE_CHANGED,
                &subject,
                json!({ "from": from.name(), "to": to.name() }),
            )
            .await?;

        Ok(Ok(()))
    })
    .await
}
