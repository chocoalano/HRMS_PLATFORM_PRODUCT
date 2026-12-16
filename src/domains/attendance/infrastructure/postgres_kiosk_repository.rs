//! Kiosks, and the faces kept to check them against, in PostgreSQL. A face is sealed with the
//! application's key.

use laravel::model::{create, update};

use super::records::{FaceReferenceRow as FaceRow, KioskDevice as Row};
use crate::domains::attendance::domain::repositories::{FaceRepository, KioskRepository};
use crate::domains::attendance::domain::{FacePolicy, FaceReference, Kiosk, StoredFace};
use crate::shared::tenancy::TenantScope;

pub struct PostgresKioskRepository;

impl KioskRepository for PostgresKioskRepository {
    async fn kiosks(&self, scope: TenantScope) -> laravel::Result<Vec<Kiosk>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()))
            .order_by(Row::name.asc())
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Kiosk::from).collect())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Kiosk>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Kiosk::from))
    }

    async fn add(&self, scope: TenantScope, name: &str, site_id: u64, policy: FacePolicy) -> laravel::Result<Kiosk> {
        let row = create!(Row {
            tenant_id: scope.id(),
            site_id: site_id,
            name: name.to_owned(),
            face_policy: policy,
        })
        .await?;

        Ok(row.into())
    }

    async fn change(&self, scope: TenantScope, id: u64, name: &str, policy: FacePolicy) -> laravel::Result<()> {
        let row = Row::tenant_id.eq(scope.id()) & Row::id.eq(id);
        update!(Row::query().filter(row) {
            name: name.to_owned(),
            face_policy: policy,
        })
        .await?;

        Ok(())
    }

    async fn archive(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let row = Row::tenant_id.eq(scope.id()) & Row::id.eq(id);
        update!(Row::query().filter(row) {
            archived_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }

    async fn seen(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let row = Row::tenant_id.eq(scope.id()) & Row::id.eq(id);
        update!(Row::query().filter(row) {
            last_seen_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }
}

fn face_of(row: FaceRow) -> laravel::Result<StoredFace> {
    let reference: FaceReference = serde_json::from_str(&row.reference.into_inner())?;

    Ok(StoredFace {
        employee_id: row.employee_id,
        provider: row.provider,
        reference,
        consented_by_sub: row.consented_by_sub,
        enrolled_at: row.updated_at,
    })
}

impl FaceRepository for PostgresKioskRepository {
    async fn all(&self, scope: TenantScope) -> laravel::Result<Vec<StoredFace>> {
        let rows = FaceRow::query()
            .filter(FaceRow::tenant_id.eq(scope.id()))
            .order_by(FaceRow::id.asc())
            .get()
            .await?;

        rows.into_iter().map(face_of).collect()
    }

    async fn of(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Option<StoredFace>> {
        let row = FaceRow::query()
            .filter(FaceRow::tenant_id.eq(scope.id()) & FaceRow::employee_id.eq(employee_id))
            .first()
            .await?;

        row.map(face_of).transpose()
    }

    async fn keep(&self, scope: TenantScope, face: &StoredFace) -> laravel::Result<()> {
        let sealed = serde_json::to_string(&face.reference)?;
        let held = FaceRow::query()
            .filter(FaceRow::tenant_id.eq(scope.id()) & FaceRow::employee_id.eq(face.employee_id))
            .first()
            .await?;
        match held {
            Some(held) => {
                update!(FaceRow::query().filter(FaceRow::id.eq(held.id)) {
                    provider: face.provider.clone(),
                    reference: sealed,
                    consented_by_sub: face.consented_by_sub.clone(),
                })
                .await?;
            }
            None => {
                create!(FaceRow {
                    tenant_id: scope.id(),
                    employee_id: face.employee_id,
                    provider: face.provider.clone(),
                    reference: sealed,
                    consented_by_sub: face.consented_by_sub.clone(),
                })
                .await?;
            }
        }

        Ok(())
    }

    async fn remove(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<bool> {
        let removed = FaceRow::query()
            .filter(FaceRow::tenant_id.eq(scope.id()) & FaceRow::employee_id.eq(employee_id))
            .delete()
            .await?;

        Ok(removed > 0)
    }
}
