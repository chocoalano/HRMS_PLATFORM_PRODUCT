//! What the calendar does to balances: automatic quotas arrive, and old days expire.

use serde_json::json;

use crate::domains::leave::application::ports::{Journal, Ports};
use crate::domains::leave::domain::repositories::LeaveRepository;
use crate::domains::leave::domain::{AuditAction, AuditEntry, LeaveStatus, LedgerEntry, due, ineligibility};
use crate::domains::organization::{People as _, Ports as _};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

/// Writes what is owed and not yet written, and returns how many movements that was. Running it
/// again writes nothing.
pub async fn run(ports: &impl Ports, tenant: &Tenant, actor: Option<&User>) -> laravel::Result<u32> {
    let scope = TenantScope::of(tenant);
    let types = ports.leave().types(scope).await?;
    let types: Vec<_> = types
        .into_iter()
        .filter(|one| !one.archived && one.details.moves_by_itself())
        .collect();
    if types.is_empty() {
        return Ok(0);
    }
    let on = tenancy::today();
    let mut written = vec![0_u32; types.len()];
    for person in ports.organization().people().all(scope).await? {
        if !person.here() {
            continue;
        }
        laravel::db::transaction(async |_| {
            ports.leave().lock(scope, person.id).await?;
            let ledger = ports.leave().ledger(scope, Some(person.id)).await?;
            let requests = ports.leave().requests_of(scope, person.id).await?;
            for (kind, count) in types.iter().zip(&mut written) {
                let theirs: Vec<LedgerEntry> = ledger
                    .iter()
                    .filter(|entry| entry.leave_type_id == kind.id)
                    .cloned()
                    .collect();
                let eligible = ineligibility(kind, person.joined_on, person.employment_type.as_deref(), on).is_none();
                let waiting: Vec<_> = requests
                    .iter()
                    .filter(|one| one.status == LeaveStatus::Pending && one.leave_type_id == kind.id)
                    .map(|one| one.starts_on)
                    .collect();
                for owed in due(kind, &theirs, on, eligible, &waiting) {
                    let entry = LedgerEntry {
                        employee_id: person.id,
                        leave_type_id: kind.id,
                        kind: owed.kind,
                        days: owed.days,
                        effective_on: owed.effective_on,
                        period: Some(owed.period),
                        request_id: None,
                        note: None,
                        recorded_by_sub: actor.map_or_else(String::new, |user| user.sub.clone()),
                    };
                    ports.leave().record(scope, &entry).await?;
                    *count += 1;
                }
            }

            Ok(())
        })
        .await?;
    }
    for (kind, count) in types.iter().zip(&written).filter(|(_, count)| **count > 0) {
        let entry = AuditEntry {
            action: AuditAction::Accrued,
            subject: format!("leave_type:{}", kind.id),
            meta: json!({ "movements": count, "on": on.to_string() }),
        };
        ports.journal().audit(tenant, actor, entry).await?;
    }

    Ok(written.iter().sum())
}
