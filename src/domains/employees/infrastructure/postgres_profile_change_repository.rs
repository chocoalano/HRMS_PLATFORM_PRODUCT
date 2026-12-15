//! Requests to change a profile, in PostgreSQL.

use laravel::model::{create, update};

use super::records::{ProfileChangeRequest as Row, ProposedChange};
use crate::domains::employees::domain::repositories::ProfileChangeRepository;
use crate::domains::employees::domain::{Evidence, ProfileChange, ProfileRequest, ProfileRequestState};
use crate::shared::tenancy::TenantScope;

pub struct PostgresProfileChangeRepository;

/// How many of a person's past requests are shown.
const SHOWN: u64 = 20;

impl ProfileChangeRepository for PostgresProfileChangeRepository {
    async fn add(
        &self,
        scope: TenantScope,
        employee_id: u64,
        requested_by_sub: &str,
        change: &ProfileChange,
        evidence: Option<&Evidence>,
    ) -> laravel::Result<ProfileRequest> {
        let data = ProposedChange { change: change.clone() };
        let row = create!(Row {
            tenant_id: scope.id(),
            employee_id: employee_id,
            requested_by_sub: requested_by_sub,
            data: data,
            evidence_path: evidence.map(|one| one.path.clone()),
            evidence_name: evidence.map(|one| one.name.clone()),
            evidence_mime: evidence.map(|one| one.mime.clone()),
            state: ProfileRequestState::Pending,
        })
        .await?;

        Ok(row.into())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<ProfileRequest>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .first()
            .await?;

        Ok(row.map(ProfileRequest::from))
    }

    async fn of_employee(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<ProfileRequest>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id))
            .order_by(Row::id.desc())
            .limit(SHOWN)
            .get()
            .await?;

        Ok(rows.into_iter().map(ProfileRequest::from).collect())
    }

    async fn pending(&self, scope: TenantScope) -> laravel::Result<Vec<ProfileRequest>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::state.eq(ProfileRequestState::Pending))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(ProfileRequest::from).collect())
    }

    async fn settle(
        &self,
        scope: TenantScope,
        id: u64,
        state: ProfileRequestState,
        by_sub: &str,
        note: Option<&str>,
    ) -> laravel::Result<bool> {
        let waiting = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::state.eq(ProfileRequestState::Pending);
        let written = update!(Row::query().filter(waiting) {
            state: state,
            note: note.map(str::to_owned),
            decided_by_sub: Some(by_sub.to_owned()),
            decided_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(written > 0)
    }

    async fn every_of(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<ProfileRequest>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id))
            .get()
            .await?;

        Ok(rows.into_iter().map(ProfileRequest::from).collect())
    }

    async fn erase(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }
}
