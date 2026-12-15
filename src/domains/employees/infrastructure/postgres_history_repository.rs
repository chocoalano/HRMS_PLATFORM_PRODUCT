//! The history of master records in PostgreSQL.

use laravel::model::create;

use super::records::{EmployeeHistory as Row, Kept};
use crate::domains::employees::domain::repositories::HistoryRepository;
use crate::domains::employees::domain::{FieldChange, HistoryEntry, Note};
use crate::shared::tenancy::TenantScope;

pub struct PostgresHistoryRepository;

impl HistoryRepository for PostgresHistoryRepository {
    async fn add(
        &self,
        scope: TenantScope,
        employee_id: u64,
        changes: &[FieldChange],
        note: &Note,
        actor_sub: Option<&str>,
    ) -> laravel::Result<()> {
        let kept = Kept {
            changes: changes.to_vec(),
        };
        create!(Row {
            tenant_id: scope.id(),
            employee_id: employee_id,
            changes: kept,
            reason: note.reason.clone(),
            effective_date: note.effective_date,
            source: note.source,
            actor_sub: actor_sub.map(str::to_owned),
        })
        .await?;

        Ok(())
    }

    async fn of_employee(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<HistoryEntry>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id))
            .order_by(Row::id.desc())
            .get()
            .await?;

        Ok(rows
            .into_iter()
            .map(|row| HistoryEntry {
                id: row.id,
                changes: row
                    .changes
                    .map(|sealed| sealed.into_inner().changes)
                    .unwrap_or_default(),
                reason: row.reason,
                effective_date: row.effective_date,
                source: row.source,
                actor_sub: row.actor_sub,
                created_at: row.created_at,
            })
            .collect())
    }
}
