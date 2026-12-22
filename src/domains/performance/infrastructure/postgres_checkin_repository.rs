//! Check-ins in PostgreSQL. A check-in's note is encrypted.

use laravel::db::Json;
use laravel::model::create;

use super::records::PerformanceCheckin as Row;
use crate::domains::performance::domain::repositories::CheckinRepository;
use crate::domains::performance::domain::{Checkin, NewCheckin};
use crate::shared::tenancy::TenantScope;

pub struct PostgresCheckinRepository;

impl CheckinRepository for PostgresCheckinRepository {
    async fn add(&self, scope: TenantScope, new: NewCheckin) -> laravel::Result<u64> {
        let evidence = new.evidence;
        let row = create!(Row {
            tenant_id: scope.id(),
            cycle_id: new.cycle_id,
            goal_id: new.goal_id,
            author_sub: new.author_sub,
            author_employee_id: new.author_employee_id,
            checked_on: new.checked_on,
            note: Some(new.note).filter(|note| !note.is_empty()),
            recorded: Json(new.values),
            evidence_path: evidence.as_ref().map(|file| file.path.clone()),
            evidence_name: evidence.as_ref().map(|file| file.name.clone()),
            evidence_mime: evidence.as_ref().map(|file| file.mime.clone()),
            evidence_sha256: evidence.map(|file| file.sha256),
            client_key: new.client_key,
        })
        .await?;

        Ok(row.id)
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Checkin>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Checkin::from))
    }

    async fn by_client_key(
        &self,
        scope: TenantScope,
        author_sub: &str,
        client_key: &str,
    ) -> laravel::Result<Option<u64>> {
        let row = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::author_sub.eq(author_sub.to_owned())
                    & Row::client_key.eq(client_key.to_owned()),
            )
            .first()
            .await?;

        Ok(row.map(|row| row.id))
    }

    async fn of_goals(&self, scope: TenantScope, goal_ids: &[u64]) -> laravel::Result<Vec<Checkin>> {
        if goal_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::goal_id.is_in(goal_ids.to_vec()))
            .order_by(Row::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Checkin::from).collect())
    }
}
