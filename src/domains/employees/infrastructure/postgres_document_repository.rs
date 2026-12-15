//! Employee documents in PostgreSQL. A removed one is left out of every answer.

use laravel::model::{create, update};

use super::records::EmployeeDocument as Row;
use crate::domains::employees::domain::repositories::DocumentRepository;
use crate::domains::employees::domain::{Document, DocumentDetails, DocumentKind};
use crate::shared::tenancy::TenantScope;

pub struct PostgresDocumentRepository;

impl DocumentRepository for PostgresDocumentRepository {
    async fn of_employee(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Document>> {
        let kept = Row::tenant_id.eq(scope.id()) & Row::deleted_at.is_null();
        let rows = Row::query()
            .filter(kept & Row::employee_id.eq(employee_id))
            .order_by(Row::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Document::from).collect())
    }

    async fn every_of(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Document>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id))
            .get()
            .await?;

        Ok(rows.into_iter().map(Document::from).collect())
    }

    async fn erase(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }

    async fn kinds_held(&self, scope: TenantScope) -> laravel::Result<Vec<(u64, DocumentKind)>> {
        let kept = Row::tenant_id.eq(scope.id()) & Row::deleted_at.is_null();
        let rows = Row::query().filter(kept).get().await?;

        Ok(rows.into_iter().map(|row| (row.employee_id, row.kind)).collect())
    }

    async fn expiring(&self, scope: TenantScope) -> laravel::Result<Vec<Document>> {
        let kept = Row::tenant_id.eq(scope.id()) & Row::deleted_at.is_null();
        let rows = Row::query().filter(kept & Row::expires_on.is_not_null()).get().await?;

        Ok(rows.into_iter().map(Document::from).collect())
    }

    async fn add(
        &self,
        scope: TenantScope,
        employee_id: u64,
        details: &DocumentDetails,
        uploaded_by: &str,
    ) -> laravel::Result<Document> {
        let details = details.clone();
        let row = create!(Row {
            tenant_id: scope.id(),
            employee_id: employee_id,
            kind: details.kind,
            name: details.name,
            mime: details.mime,
            size: details.size,
            sha256: details.sha256,
            path: details.path,
            expires_on: details.expires_on,
            uploaded_by_sub: uploaded_by,
        })
        .await?;

        Ok(row.into())
    }

    async fn remove(&self, scope: TenantScope, id: u64) -> laravel::Result<bool> {
        let kept = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::deleted_at.is_null();
        let written = update!(Row::query().filter(kept) {
            deleted_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(written > 0)
    }
}
