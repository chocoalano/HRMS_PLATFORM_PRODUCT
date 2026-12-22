//! Publications and source costs in PostgreSQL.

use laravel::model::create;

use super::records::{AtsChannelPost as PostRow, AtsSourceCost as CostRow};
use crate::domains::ats::domain::repositories::SourcingRepository;
use crate::domains::ats::domain::{ChannelPost, NewChannelPost, NewSourceCost, SourceCost};
use crate::shared::tenancy::TenantScope;

pub struct PostgresSourcingRepository;

impl SourcingRepository for PostgresSourcingRepository {
    async fn posts(&self, scope: TenantScope, requisition_id: u64) -> laravel::Result<Vec<ChannelPost>> {
        let theirs = PostRow::tenant_id.eq(scope.id()) & PostRow::requisition_id.eq(requisition_id);
        let rows = PostRow::query()
            .filter(theirs)
            .order_by(PostRow::posted_on.desc())
            .order_by(PostRow::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(ChannelPost::from).collect())
    }

    async fn add_post(&self, scope: TenantScope, new: NewChannelPost) -> laravel::Result<Option<u64>> {
        if let Some(key) = &new.client_key {
            let made = PostRow::tenant_id.eq(scope.id())
                & PostRow::created_by_sub.eq(new.created_by_sub.clone())
                & PostRow::client_key.eq(Some(key.clone()));
            if PostRow::query().filter(made).first().await?.is_some() {
                return Ok(None);
            }
        }
        let row = create!(PostRow {
            tenant_id: scope.id(),
            requisition_id: new.requisition_id,
            channel: new.channel,
            link: new.link,
            posted_on: new.posted_on,
            created_by_sub: new.created_by_sub,
            client_key: new.client_key,
        })
        .await?;

        Ok(Some(row.id))
    }

    async fn remove_post(&self, scope: TenantScope, requisition_id: u64, id: u64) -> laravel::Result<bool> {
        let one = PostRow::tenant_id.eq(scope.id()) & PostRow::requisition_id.eq(requisition_id) & PostRow::id.eq(id);

        Ok(PostRow::query().filter(one).delete().await? > 0)
    }

    async fn costs(&self, scope: TenantScope) -> laravel::Result<Vec<SourceCost>> {
        let rows = CostRow::query()
            .filter(CostRow::tenant_id.eq(scope.id()))
            .order_by(CostRow::spent_on.desc())
            .order_by(CostRow::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(SourceCost::from).collect())
    }

    async fn add_cost(&self, scope: TenantScope, new: NewSourceCost) -> laravel::Result<Option<u64>> {
        if let Some(key) = &new.client_key {
            let made = CostRow::tenant_id.eq(scope.id())
                & CostRow::recorded_by_sub.eq(new.recorded_by_sub.clone())
                & CostRow::client_key.eq(Some(key.clone()));
            if CostRow::query().filter(made).first().await?.is_some() {
                return Ok(None);
            }
        }
        let row = create!(CostRow {
            tenant_id: scope.id(),
            source: new.source,
            amount: new.amount,
            spent_on: new.spent_on,
            note: new.note,
            recorded_by_sub: new.recorded_by_sub,
            client_key: new.client_key,
        })
        .await?;

        Ok(Some(row.id))
    }

    async fn remove_cost(&self, scope: TenantScope, id: u64) -> laravel::Result<bool> {
        let one = CostRow::tenant_id.eq(scope.id()) & CostRow::id.eq(id);

        Ok(CostRow::query().filter(one).delete().await? > 0)
    }
}
