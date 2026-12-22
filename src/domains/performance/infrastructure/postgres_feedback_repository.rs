//! Feedback in PostgreSQL. What it says is encrypted.

use laravel::db;
use laravel::model::create;

use super::records::PerformanceFeedback as Row;
use crate::domains::performance::domain::repositories::FeedbackRepository;
use crate::domains::performance::domain::{Feedback, NewFeedback, Visibility};
use crate::shared::tenancy::TenantScope;

pub struct PostgresFeedbackRepository;

/// Ids are from 1, so this is above all of them.
fn older_than(before: Option<u64>) -> u64 {
    before.unwrap_or(i64::MAX as u64)
}

impl FeedbackRepository for PostgresFeedbackRepository {
    async fn lock(&self, scope: TenantScope, author_sub: &str) -> laravel::Result<()> {
        let key = format!("performance_feedback:{}:{author_sub}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Feedback>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Feedback::from))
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

    async fn add(&self, scope: TenantScope, new: NewFeedback) -> laravel::Result<u64> {
        let row = create!(Row {
            tenant_id: scope.id(),
            author_employee_id: new.author_employee_id,
            author_sub: new.author_sub,
            recipient_employee_id: new.recipient_employee_id,
            recipient_sub: new.recipient_sub,
            visibility: new.visibility,
            body: new.body,
            given_on: new.given_on,
            client_key: new.client_key,
        })
        .await?;

        Ok(row.id)
    }

    async fn remove(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }

    async fn received(
        &self,
        scope: TenantScope,
        employee_id: u64,
        sub: &str,
        before: Option<u64>,
        limit: u64,
    ) -> laravel::Result<Vec<Feedback>> {
        let rows = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::recipient_employee_id.eq(employee_id)
                    & Row::recipient_sub.eq(sub.to_owned())
                    & Row::id.lt(older_than(before)),
            )
            .order_by(Row::id.desc())
            .limit(limit)
            .get()
            .await?;

        Ok(rows.into_iter().map(Feedback::from).collect())
    }

    async fn sent(
        &self,
        scope: TenantScope,
        author_sub: &str,
        before: Option<u64>,
        limit: u64,
    ) -> laravel::Result<Vec<Feedback>> {
        let rows = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::author_sub.eq(author_sub.to_owned())
                    & Row::id.lt(older_than(before)),
            )
            .order_by(Row::id.desc())
            .limit(limit)
            .get()
            .await?;

        Ok(rows.into_iter().map(Feedback::from).collect())
    }

    async fn shared_with_managers(
        &self,
        scope: TenantScope,
        recipient_ids: &[u64],
        before: Option<u64>,
        limit: u64,
    ) -> laravel::Result<Vec<Feedback>> {
        if recipient_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::visibility.eq(Visibility::Manager)
                    & Row::recipient_employee_id.is_in(recipient_ids.to_vec())
                    & Row::id.lt(older_than(before)),
            )
            .order_by(Row::id.desc())
            .limit(limit)
            .get()
            .await?;

        Ok(rows.into_iter().map(Feedback::from).collect())
    }

    async fn public(&self, scope: TenantScope, before: Option<u64>, limit: u64) -> laravel::Result<Vec<Feedback>> {
        let rows = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::visibility.eq(Visibility::Company)
                    & Row::id.lt(older_than(before)),
            )
            .order_by(Row::id.desc())
            .limit(limit)
            .get()
            .await?;

        Ok(rows.into_iter().map(Feedback::from).collect())
    }
}
