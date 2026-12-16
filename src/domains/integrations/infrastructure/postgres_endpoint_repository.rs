//! The accounting endpoint in PostgreSQL. The secret is encrypted with the application's key.

use laravel::model::{create, update};
use laravel::time::Timestamp;

use super::records::AccountingEndpoint as Row;
use crate::domains::integrations::domain::repositories::EndpointRepository;
use crate::domains::integrations::domain::{Endpoint, Target};
use crate::shared::tenancy::TenantScope;

pub struct PostgresEndpointRepository;

impl EndpointRepository for PostgresEndpointRepository {
    async fn endpoint(&self, scope: TenantScope) -> laravel::Result<Option<Endpoint>> {
        let row = Row::query().filter(Row::tenant_id.eq(scope.id())).first().await?;

        Ok(row.map(Endpoint::from))
    }

    async fn target(&self, scope: TenantScope, active_only: bool) -> laravel::Result<Option<Target>> {
        let row = Row::query().filter(Row::tenant_id.eq(scope.id())).first().await?;

        Ok(row.filter(|row| row.active || !active_only).map(|row| Target {
            url: row.url.clone(),
            secret: row.signing_secret.as_ref().to_owned(),
        }))
    }

    async fn save(&self, scope: TenantScope, url: &str, secret: Option<&str>, active: bool) -> laravel::Result<bool> {
        let held = Row::query().filter(Row::tenant_id.eq(scope.id())).first().await?;
        let Some(row) = held else {
            let Some(secret) = secret else {
                return Err(laravel::abort_with(500, "an endpoint is made with a secret"));
            };
            create!(Row {
                tenant_id: scope.id(),
                url: url.to_owned(),
                signing_secret: secret.to_owned(),
                active: active,
            })
            .await?;

            return Ok(true);
        };
        let held = Row::tenant_id.eq(scope.id()) & Row::id.eq(row.id);
        match secret {
            Some(secret) => {
                update!(Row::query().filter(held) {
                    url: url.to_owned(),
                    signing_secret: secret.to_owned(),
                    active: active,
                })
                .await?
            }
            None => {
                update!(Row::query().filter(held) {
                    url: url.to_owned(),
                    active: active,
                })
                .await?
            }
        };

        Ok(false)
    }

    async fn tested(&self, scope: TenantScope, at: Timestamp, status: Option<i32>) -> laravel::Result<()> {
        update!(Row::query().filter(Row::tenant_id.eq(scope.id())) {
            last_test_at: Some(at),
            last_test_status: status,
        })
        .await?;

        Ok(())
    }
}
