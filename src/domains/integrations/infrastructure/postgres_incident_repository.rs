//! The incidents of support, and the targets of their service level, in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::Timestamp;

use super::records::{SupportIncidentRow as Row, SupportSlaTargetRow as TargetRow};
use crate::domains::integrations::domain::incident::{Incident, IncidentStatus, NewIncident, Severity, Targets};
use crate::domains::integrations::domain::repositories::IncidentRepository;
use crate::shared::tenancy::TenantScope;

pub struct PostgresIncidentRepository;

fn mine(scope: TenantScope, id: u64) -> db::Condition {
    Row::tenant_id.eq(scope.id()) & Row::id.eq(id)
}

fn in_status(scope: TenantScope, id: u64, status: IncidentStatus) -> db::Condition {
    mine(scope, id) & Row::status.eq(status.as_str().to_owned())
}

fn minutes(value: Option<i32>) -> Option<u32> {
    value.and_then(|value| u32::try_from(value).ok())
}

fn stored(value: Option<u32>) -> Option<i32> {
    value.and_then(|value| i32::try_from(value).ok())
}

impl IncidentRepository for PostgresIncidentRepository {
    async fn add(&self, scope: TenantScope, new: &NewIncident) -> laravel::Result<u64> {
        let row = create!(Row {
            tenant_id: scope.id(),
            kind: new.kind.as_str().to_owned(),
            severity: new.severity.as_str().to_owned(),
            title: new.title.clone(),
            reference_kind: new
                .reference
                .as_ref()
                .map(|reference| reference.kind.as_str().to_owned()),
            reference: new.reference.as_ref().map(|reference| reference.id.clone()),
            status: IncidentStatus::Open.as_str().to_owned(),
            opened_by_sub: new.opened_by_sub.clone(),
            auto_key: new.auto_key.clone(),
            opened_at: new.opened_at,
        })
        .await?;

        Ok(row.id)
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Incident>> {
        Ok(Row::query().filter(mine(scope, id)).first().await?.map(Incident::from))
    }

    async fn recent(&self, scope: TenantScope, limit: u64) -> laravel::Result<Vec<Incident>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()))
            .order_by(Row::id.desc())
            .limit(limit)
            .get()
            .await?;

        Ok(rows.into_iter().map(Incident::from).collect())
    }

    async fn unresolved(&self, scope: TenantScope) -> laravel::Result<Vec<Incident>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & !Row::status.eq(IncidentStatus::Resolved.as_str().to_owned()))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Incident::from).collect())
    }

    async fn automatic(&self, scope: TenantScope, key: &str) -> laravel::Result<Option<Incident>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::auto_key.eq(key.to_owned()))
            .first()
            .await?;

        Ok(row.map(Incident::from))
    }

    async fn acknowledge(&self, scope: TenantScope, id: u64, by_sub: &str, now: Timestamp) -> laravel::Result<bool> {
        let taken = update!(Row::query().filter(in_status(scope, id, IncidentStatus::Open)) {
            status: IncidentStatus::Acknowledged.as_str().to_owned(),
            responded_at: Some(now),
            responded_by_sub: Some(by_sub.to_owned()),
        })
        .await?;

        Ok(taken > 0)
    }

    async fn mitigate(
        &self,
        scope: TenantScope,
        id: u64,
        by_sub: &str,
        note: &str,
        now: Timestamp,
    ) -> laravel::Result<bool> {
        // Taken up for the first time: that is its response too.
        let first = update!(Row::query().filter(in_status(scope, id, IncidentStatus::Open)) {
            status: IncidentStatus::Mitigated.as_str().to_owned(),
            responded_at: Some(now),
            responded_by_sub: Some(by_sub.to_owned()),
            mitigated_at: Some(now),
            mitigated_by_sub: Some(by_sub.to_owned()),
            mitigation: Some(note.to_owned()),
        })
        .await?;
        if first > 0 {
            return Ok(true);
        }
        let later = update!(Row::query().filter(in_status(scope, id, IncidentStatus::Acknowledged)) {
            status: IncidentStatus::Mitigated.as_str().to_owned(),
            mitigated_at: Some(now),
            mitigated_by_sub: Some(by_sub.to_owned()),
            mitigation: Some(note.to_owned()),
        })
        .await?;

        Ok(later > 0)
    }

    async fn resolve(
        &self,
        scope: TenantScope,
        id: u64,
        by_sub: &str,
        note: &str,
        now: Timestamp,
    ) -> laravel::Result<bool> {
        let first = update!(Row::query().filter(in_status(scope, id, IncidentStatus::Open)) {
            status: IncidentStatus::Resolved.as_str().to_owned(),
            responded_at: Some(now),
            responded_by_sub: Some(by_sub.to_owned()),
            resolved_at: Some(now),
            resolved_by_sub: Some(by_sub.to_owned()),
            resolution: Some(note.to_owned()),
            auto_key: None::<String>,
        })
        .await?;
        if first > 0 {
            return Ok(true);
        }
        let taken_up =
            in_status(scope, id, IncidentStatus::Acknowledged) | in_status(scope, id, IncidentStatus::Mitigated);
        let later = update!(Row::query().filter(taken_up) {
            status: IncidentStatus::Resolved.as_str().to_owned(),
            resolved_at: Some(now),
            resolved_by_sub: Some(by_sub.to_owned()),
            resolution: Some(note.to_owned()),
            auto_key: None::<String>,
        })
        .await?;

        Ok(later > 0)
    }

    async fn targets(&self, scope: TenantScope, severity: Severity) -> laravel::Result<Targets> {
        let row = TargetRow::query()
            .filter(TargetRow::tenant_id.eq(scope.id()) & TargetRow::severity.eq(severity.as_str().to_owned()))
            .first()
            .await?;

        Ok(row.map_or_else(Targets::default, |row| Targets {
            respond_minutes: minutes(row.respond_minutes),
            restore_minutes: minutes(row.restore_minutes),
        }))
    }

    async fn set_targets(&self, scope: TenantScope, severity: Severity, targets: &Targets) -> laravel::Result<()> {
        // Two first saves at once would both find no row; the second waits and updates the first's.
        let key = format!("support_sla_targets:{}:{}", scope.id(), severity.as_str());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;
        let mine = TargetRow::tenant_id.eq(scope.id()) & TargetRow::severity.eq(severity.as_str().to_owned());
        let written = update!(TargetRow::query().filter(mine) {
            respond_minutes: stored(targets.respond_minutes),
            restore_minutes: stored(targets.restore_minutes),
        })
        .await?;
        if written == 0 {
            create!(TargetRow {
                tenant_id: scope.id(),
                severity: severity.as_str().to_owned(),
                respond_minutes: stored(targets.respond_minutes),
                restore_minutes: stored(targets.restore_minutes),
            })
            .await?;
        }

        Ok(())
    }
}
