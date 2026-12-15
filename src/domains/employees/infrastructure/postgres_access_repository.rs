use std::collections::{HashMap, HashSet};

use laravel::db::Condition;
use laravel::model::{create, update};

use super::records::EmployeeAccess as Row;
use crate::domains::employees::domain::repositories::AccessRepository;
use crate::domains::employees::domain::{AccessChange, AccessStatus, LoginAccess};
use crate::shared::tenancy::TenantScope;

pub struct PostgresAccessRepository;

fn of(scope: TenantScope, employee_id: u64) -> Condition {
    Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id)
}

fn revoking(scope: TenantScope, employee_id: u64) -> Condition {
    of(scope, employee_id) & Row::status.eq(AccessStatus::Revoking)
}

impl AccessRepository for PostgresAccessRepository {
    async fn of_employees(&self, scope: TenantScope, ids: Vec<u64>) -> laravel::Result<HashMap<u64, LoginAccess>> {
        Ok(Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::employee_id.is_in(ids))
            .get()
            .await?
            .into_iter()
            .map(|row| (row.employee_id, row.into()))
            .collect())
    }

    async fn asked_for(&self, scope: TenantScope) -> laravel::Result<HashSet<u64>> {
        Ok(Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::status.ne(AccessStatus::Failed))
            .pluck(Row::employee_id)
            .await?
            .into_iter()
            .collect())
    }

    async fn with_status(&self, scope: TenantScope, statuses: [AccessStatus; 2]) -> laravel::Result<Vec<LoginAccess>> {
        Ok(Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::status.is_in(statuses))
            .get()
            .await?
            .into_iter()
            .map(LoginAccess::from)
            .collect())
    }

    async fn record(&self, scope: TenantScope, employee_id: u64, change: AccessChange) -> laravel::Result<()> {
        let mine = of(scope, employee_id);
        if Row::query().filter(mine.clone()).exists().await? {
            update!(Row::query().filter(mine) {
                email: change.email,
                status: change.status,
                message: change.message,
                sub: change.sub,
            })
            .await?;
        } else {
            create!(Row {
                tenant_id: scope.id(),
                employee_id: employee_id,
                email: change.email,
                status: change.status,
                message: change.message,
                sub: change.sub,
            })
            .await?;
        }

        Ok(())
    }

    async fn note(&self, scope: TenantScope, id: u64, message: String) -> laravel::Result<()> {
        update!(Row::query().filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id)) {
            message: Some(message),
        })
        .await?;

        Ok(())
    }

    async fn remove(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }

    async fn exists(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<bool> {
        Row::query().filter(of(scope, employee_id)).exists().await
    }

    async fn is_revoking(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<bool> {
        Row::query().filter(revoking(scope, employee_id)).exists().await
    }

    async fn revoked(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<()> {
        update!(Row::query().filter(revoking(scope, employee_id)) {
            status: AccessStatus::Revoked,
            message: None::<String>,
            sub: None::<String>,
        })
        .await?;

        Ok(())
    }

    async fn revoke_failed(&self, scope: TenantScope, employee_id: u64, why: String) -> laravel::Result<()> {
        update!(Row::query().filter(revoking(scope, employee_id)) {
            status: AccessStatus::RevokeFailed,
            message: Some(why),
        })
        .await?;

        Ok(())
    }

    async fn forget_revoking(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<()> {
        Row::query().filter(revoking(scope, employee_id)).delete().await?;

        Ok(())
    }
}
