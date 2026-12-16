//! The holidays THR is paid for. A holiday with its period makes a `Thr` line in that period's
//! preview for everyone employed, by what they have worked at the holiday.

use serde_json::json;

use crate::domains::statutory::application::commands::NewHoliday;
use crate::domains::statutory::application::ports::{Journal, Ports};
use crate::domains::statutory::domain::repositories::StatutoryRepository;
use crate::domains::statutory::domain::{AuditAction, AuditEntry, StatutoryRefusal, ThrEvent};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// Whether a text is a month, `YYYY-MM`.
pub fn is_month(text: &str) -> bool {
    text.split_once('-').is_some_and(|(year, month)| {
        year.len() == 4
            && month.len() == 2
            && year.chars().all(|c| c.is_ascii_digit())
            && month.parse::<u8>().is_ok_and(|month| (1..=12).contains(&month))
    })
}

pub async fn events(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<ThrEvent>> {
    ports.statutes().events(scope).await
}

pub async fn add(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    command: NewHoliday,
) -> laravel::Result<Result<ThrEvent, StatutoryRefusal>> {
    let scope = TenantScope::of(tenant);
    if !is_month(&command.period) {
        return Ok(Err(StatutoryRefusal::BadPeriod));
    }

    laravel::db::transaction(async |_| {
        let event = ports
            .statutes()
            .add_event(
                scope,
                &ThrEvent {
                    id: 0,
                    name: command.name.trim().chars().take(80).collect(),
                    holiday_on: command.holiday_on,
                    period: command.period.clone(),
                    created_by_sub: actor.sub.clone(),
                },
            )
            .await?;
        let entry = AuditEntry {
            action: AuditAction::ThrAdded,
            subject: format!("thr:{}", event.id),
            meta: json!({ "period": event.period, "holiday_on": event.holiday_on.to_string() }),
        };
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(Ok(event))
    })
    .await
}

/// Removes a holiday. A period already locked keeps the lines it made.
pub async fn remove(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
) -> laravel::Result<Result<(), StatutoryRefusal>> {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        if !ports.statutes().remove_event(scope, id).await? {
            return Ok(Err(StatutoryRefusal::UnknownEvent));
        }
        let entry = AuditEntry {
            action: AuditAction::ThrRemoved,
            subject: format!("thr:{id}"),
            meta: json!({}),
        };
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(Ok(()))
    })
    .await
}
