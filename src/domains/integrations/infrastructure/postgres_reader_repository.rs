//! The receipt reader's settings in PostgreSQL. The secret is encrypted with the application's key.

use laravel::model::{create, update};

use super::records::ReceiptReaderSetting as Row;
use crate::domains::integrations::domain::repositories::{ReaderRepository, ReaderSave};
use crate::domains::integrations::domain::{ReaderSettings, ReaderTarget};
use crate::shared::tenancy::TenantScope;

pub struct PostgresReaderRepository;

impl ReaderRepository for PostgresReaderRepository {
    async fn settings(&self, scope: TenantScope) -> laravel::Result<Option<ReaderSettings>> {
        let row = Row::query().filter(Row::tenant_id.eq(scope.id())).first().await?;

        Ok(row.map(ReaderSettings::from))
    }

    async fn target(&self, scope: TenantScope) -> laravel::Result<Option<ReaderTarget>> {
        let row = Row::query().filter(Row::tenant_id.eq(scope.id())).first().await?;

        Ok(row.filter(|row| row.enabled).map(|row| ReaderTarget {
            provider: row.provider,
            url: row.url.clone(),
            secret: row.signing_secret.as_ref().map(|secret| secret.as_ref().to_owned()),
            sandbox: row.sandbox_outcome,
        }))
    }

    async fn save(&self, scope: TenantScope, save: &ReaderSave) -> laravel::Result<()> {
        let held = Row::query().filter(Row::tenant_id.eq(scope.id())).first().await?;
        let Some(row) = held else {
            create!(Row {
                tenant_id: scope.id(),
                enabled: save.enabled,
                provider: save.provider,
                url: save.url.clone(),
                signing_secret: save.secret.clone(),
                sandbox_outcome: save.sandbox,
                declared_by_sub: save.declaration.as_ref().map(|declared| declared.by_sub.clone()),
                declared_at: save.declaration.as_ref().map(|declared| declared.at),
                declaration_version: save.declaration.as_ref().map(|declared| declared.version.clone()),
            })
            .await?;

            return Ok(());
        };
        let held = Row::tenant_id.eq(scope.id()) & Row::id.eq(row.id);
        update!(Row::query().filter(held.clone()) {
            enabled: save.enabled,
            provider: save.provider,
            url: save.url.clone(),
            sandbox_outcome: save.sandbox,
        })
        .await?;
        if let Some(secret) = &save.secret {
            update!(Row::query().filter(held.clone()) {
                signing_secret: Some(secret.clone()),
            })
            .await?;
        }
        if let Some(declared) = &save.declaration {
            update!(Row::query().filter(held) {
                declared_by_sub: Some(declared.by_sub.clone()),
                declared_at: Some(declared.at),
                declaration_version: Some(declared.version.clone()),
            })
            .await?;
        }

        Ok(())
    }
}
