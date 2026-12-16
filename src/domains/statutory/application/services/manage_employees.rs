//! What the module keeps about each employee: their tax status (written to their record, where it
//! lives), whether the company pays their tax, and the contributions they are left out of.

use std::collections::{HashMap, HashSet};

use serde_json::json;

use crate::domains::organization::{People as _, Person, Ports as _};
use crate::domains::statutory::application::commands::EmployeeCommand;
use crate::domains::statutory::application::ports::{Journal, Ports, Taxpayers};
use crate::domains::statutory::domain::repositories::StatutoryRepository;
use crate::domains::statutory::domain::{
    AuditAction, AuditEntry, ContributionKind, PTKP_STATUSES, Profile, Residency, StatutoryRefusal, Taxpayer,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// One employee as the page shows them.
#[derive(Debug)]
pub struct EmployeeRow {
    pub person: Person,
    pub taxpayer: Taxpayer,
    pub profile: Profile,
    pub left_out: Vec<(ContributionKind, String)>,
}

/// Everyone still employed, with what is kept about them, by name.
pub async fn employees(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<EmployeeRow>> {
    let mut people: Vec<Person> = ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .filter(|person| !person.has_left)
        .collect();
    people.sort_by(|one, other| (&one.name, one.id).cmp(&(&other.name, other.id)));
    let taxpayers = ports.taxpayers().all(scope).await?;
    let profiles: HashMap<u64, Profile> = ports
        .statutes()
        .profiles(scope)
        .await?
        .into_iter()
        .map(|profile| (profile.employee_id, profile))
        .collect();
    let mut left_out: HashMap<u64, Vec<(ContributionKind, String)>> = HashMap::new();
    for exclusion in ports.statutes().exclusions(scope).await? {
        left_out
            .entry(exclusion.employee_id)
            .or_default()
            .push((exclusion.kind, exclusion.reason));
    }

    Ok(people
        .into_iter()
        .map(|person| EmployeeRow {
            taxpayer: taxpayers.get(&person.id).cloned().unwrap_or_default(),
            profile: profiles.get(&person.id).copied().unwrap_or_default(),
            left_out: left_out.remove(&person.id).unwrap_or_default(),
            person,
        })
        .collect())
}

/// Replaces what is kept about one employee.
pub async fn save(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee_id: u64,
    command: EmployeeCommand,
) -> laravel::Result<Result<(), StatutoryRefusal>> {
    let scope = TenantScope::of(tenant);
    let status = command
        .status
        .as_deref()
        .map(str::trim)
        .filter(|status| !status.is_empty());
    if status.is_some_and(|status| !PTKP_STATUSES.contains(&status)) {
        return Ok(Err(StatutoryRefusal::BadStatus));
    }
    let Some(residency) = Residency::parse(command.residency.trim()) else {
        return Ok(Err(StatutoryRefusal::BadResidency));
    };
    if let (Some(from), Some(until)) = (command.domestic_from, command.domestic_until)
        && (until < from || until.year() != from.year())
    {
        return Ok(Err(StatutoryRefusal::BadDomesticDates));
    }
    if command.gross_up && !command.tax_borne {
        return Ok(Err(StatutoryRefusal::GrossUpNeedsBorne));
    }
    let mut left_out = Vec::new();
    let mut seen = HashSet::new();
    for (kind, reason) in &command.left_out {
        let Some(kind) = ContributionKind::parse(kind) else {
            return Ok(Err(StatutoryRefusal::BadKind));
        };
        let reason: String = reason.trim().chars().take(200).collect();
        if reason.is_empty() {
            return Ok(Err(StatutoryRefusal::NeedsReason));
        }
        if seen.insert(kind) {
            left_out.push((kind, reason));
        }
    }

    laravel::db::transaction(async |_| {
        if !ports
            .organization()
            .people()
            .all(scope)
            .await?
            .iter()
            .any(|person| person.id == employee_id)
        {
            return Ok(Err(StatutoryRefusal::UnknownEmployee));
        }
        let before = ports
            .taxpayers()
            .all(scope)
            .await?
            .remove(&employee_id)
            .unwrap_or_default();
        if before.status.as_deref() != status {
            let today = crate::shared::tenancy::today();
            if !ports
                .taxpayers()
                .set_status(tenant, actor, employee_id, status, today)
                .await?
            {
                return Ok(Err(StatutoryRefusal::UnknownEmployee));
            }
        }
        let profile = Profile {
            employee_id,
            tax_borne: command.tax_borne,
            gross_up: command.gross_up,
            foreign_national: command.foreign_national,
            residency,
            domestic_from: command.domestic_from,
            domestic_until: command.domestic_until,
        };
        ports
            .statutes()
            .save_employee(scope, profile, &left_out, &actor.sub)
            .await?;
        let entry = AuditEntry {
            action: AuditAction::EmployeeSaved,
            subject: format!("employee:{employee_id}"),
            meta: json!({
                "status_changed": before.status.as_deref() != status,
                "tax_borne": command.tax_borne,
                "gross_up": command.gross_up,
                "foreign_national": command.foreign_national,
                "residency": residency.as_str(),
                "domestic_from": command.domestic_from.map(|day| day.to_string()),
                "domestic_until": command.domestic_until.map(|day| day.to_string()),
                "left_out": left_out.iter().map(|(kind, _)| kind.as_str()).collect::<Vec<_>>(),
            }),
        };
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(Ok(()))
    })
    .await
}
