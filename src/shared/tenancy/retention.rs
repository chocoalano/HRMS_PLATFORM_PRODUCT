//! How long each kind of old record is kept. Nothing is deleted until someone has chosen.

use laravel::db;
use laravel::model::{create, model};
use laravel::time::Timestamp;

use crate::shared::tenancy::TenantScope;

#[model]
pub struct RetentionRule {
    pub id: u64,
    pub tenant_id: u64,
    pub subject: String,
    pub years: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The years records of this kind are kept, or `None` to keep them for good.
pub async fn years(scope: TenantScope, subject: &str) -> laravel::Result<Option<u32>> {
    let rule = RetentionRule::query()
        .filter(RetentionRule::tenant_id.eq(scope.id()) & RetentionRule::subject.eq(subject))
        .first()
        .await?;

    Ok(rule.and_then(|rule| u32::try_from(rule.years).ok()))
}

pub async fn keep_for(scope: TenantScope, subject: &str, years: Option<u32>) -> laravel::Result<()> {
    db::transaction(async |_| {
        RetentionRule::query()
            .filter(RetentionRule::tenant_id.eq(scope.id()) & RetentionRule::subject.eq(subject))
            .delete()
            .await?;
        if let Some(years) = years {
            create!(RetentionRule {
                tenant_id: scope.id(),
                subject: subject.to_owned(),
                years: i32::try_from(years).unwrap_or(i32::MAX),
            })
            .await?;
        }

        Ok::<_, laravel::Error>(())
    })
    .await
}
