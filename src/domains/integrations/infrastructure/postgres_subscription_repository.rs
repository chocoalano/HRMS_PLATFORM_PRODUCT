//! Subscriptions in PostgreSQL. A secret kept here is encrypted with the application's key.

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::time::Timestamp;

use super::records::IntegrationSubscription as Row;
use crate::domains::integrations::domain::repositories::SubscriptionRepository;
use crate::domains::integrations::domain::secret_ref::SecretRef;
use crate::domains::integrations::domain::subscription::{NewSubscription, Signing, Subscription};
use crate::shared::events;
use crate::shared::tenancy::TenantScope;

pub struct PostgresSubscriptionRepository;

fn mine(scope: TenantScope, id: u64) -> laravel::db::Condition {
    Row::tenant_id.eq(scope.id()) & Row::id.eq(id)
}

/// The two columns a reference fills: the sealed secret or the variable's name.
fn columns(secret: &SecretRef) -> (Option<String>, Option<String>) {
    match secret {
        SecretRef::Sealed(value) => (Some(value.clone()), None),
        SecretRef::Env(name) => (None, Some(name.clone())),
    }
}

fn reference(kind: &str, sealed: Option<String>, name: Option<String>) -> Option<SecretRef> {
    match kind {
        "sealed" => sealed.map(SecretRef::Sealed),
        "env" => name.map(SecretRef::Env),
        _ => None,
    }
}

async fn newest(scope: TenantScope) -> laravel::Result<i64> {
    Ok(i64::try_from(events::latest_id(scope).await?).unwrap_or(i64::MAX))
}

impl SubscriptionRepository for PostgresSubscriptionRepository {
    async fn list(&self, scope: TenantScope) -> laravel::Result<Vec<Subscription>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Subscription::from).collect())
    }

    async fn active(&self, scope: TenantScope) -> laravel::Result<Vec<Subscription>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::active.eq(true))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Subscription::from).collect())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Subscription>> {
        Ok(Row::query()
            .filter(mine(scope, id))
            .first()
            .await?
            .map(Subscription::from))
    }

    async fn count(&self, scope: TenantScope) -> laravel::Result<u64> {
        Row::query().filter(Row::tenant_id.eq(scope.id())).count().await
    }

    async fn add(&self, scope: TenantScope, new: &NewSubscription) -> laravel::Result<u64> {
        let (sealed, env_name) = columns(&new.secret);
        let receives_after = newest(scope).await?;
        let row = create!(Row {
            tenant_id: scope.id(),
            name: new.name.clone(),
            url: new.url.clone(),
            patterns: Json(new.patterns.clone()),
            secret_kind: new.secret.kind().to_owned(),
            sealed_secret: sealed,
            env_name: env_name,
            active: true,
            failures: 0,
            receives_after: receives_after,
            created_by_sub: new.created_by_sub.clone(),
        })
        .await?;

        Ok(row.id)
    }

    async fn change(
        &self,
        scope: TenantScope,
        id: u64,
        name: &str,
        url: &str,
        patterns: &[String],
    ) -> laravel::Result<()> {
        update!(Row::query().filter(mine(scope, id)) {
            name: name.to_owned(),
            url: url.to_owned(),
            patterns: Json(patterns.to_vec()),
        })
        .await?;

        Ok(())
    }

    async fn switch(&self, scope: TenantScope, id: u64, active: bool) -> laravel::Result<()> {
        if active {
            let receives_after = newest(scope).await?;
            update!(Row::query().filter(mine(scope, id)) {
                active: true,
                failures: 0,
                receives_after: receives_after,
            })
            .await?;
        } else {
            update!(Row::query().filter(mine(scope, id)) { active: false }).await?;
        }

        Ok(())
    }

    async fn signing(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Signing>> {
        let Some(row) = Row::query().filter(mine(scope, id)).first().await? else {
            return Ok(None);
        };
        let sealed = row.sealed_secret.as_ref().map(|secret| secret.as_ref().to_owned());
        let Some(current) = reference(&row.secret_kind, sealed, row.env_name.clone()) else {
            return Ok(None);
        };
        let before = row.previous_secret.as_ref().map(|secret| secret.as_ref().to_owned());
        let previous = row
            .previous_kind
            .as_deref()
            .and_then(|kind| reference(kind, before, row.previous_env_name.clone()));

        Ok(Some(Signing {
            current,
            previous,
            rotated_at: row.rotated_at,
        }))
    }

    async fn rotate(&self, scope: TenantScope, id: u64, secret: &SecretRef, at: Timestamp) -> laravel::Result<()> {
        let Some(row) = Row::query().filter(mine(scope, id)).first().await? else {
            return Ok(());
        };
        let (sealed, env_name) = columns(secret);
        update!(Row::query().filter(mine(scope, id)) {
            secret_kind: secret.kind().to_owned(),
            sealed_secret: sealed,
            env_name: env_name,
            previous_kind: Some(row.secret_kind.clone()),
            previous_secret: row.sealed_secret.as_ref().map(|secret| secret.as_ref().to_owned()),
            previous_env_name: row.env_name.clone(),
            rotated_at: Some(at),
        })
        .await?;

        Ok(())
    }

    async fn tried(&self, scope: TenantScope, id: u64, accepted: bool) -> laravel::Result<()> {
        let Some(row) = Row::query().filter(mine(scope, id)).first().await? else {
            return Ok(());
        };
        let failures = if accepted { 0 } else { row.failures.saturating_add(1) };
        update!(Row::query().filter(mine(scope, id)) { failures: failures }).await?;

        Ok(())
    }
}
