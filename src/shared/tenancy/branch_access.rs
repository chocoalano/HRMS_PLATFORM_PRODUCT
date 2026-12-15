//! Some people may only work with one or more branches. Who they then see is worked out once per
//! request, and read wherever the records of people are listed. Rules that need everyone, such as
//! who approves for whom, ignore it.

use std::collections::{BTreeSet, HashSet};
use std::pin::Pin;
use std::sync::Arc;

use laravel::db;
use laravel::model::{create, model};
use laravel::time::Timestamp;

use crate::shared::tenancy::TenantScope;

#[model]
pub struct BranchGrant {
    pub id: u64,
    pub tenant_id: u64,
    pub user_id: u64,
    pub branch_id: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Who someone limited to branches may see, by employee id. `None` is everyone.
pub type Seen = Option<Arc<HashSet<u64>>>;

/// Served by whoever keeps the records of people. The application registers it in the container.
pub trait Audience: Send + Sync {
    /// The people of the branches, the person themselves and those who report to them.
    fn of<'a>(
        &'a self,
        scope: TenantScope,
        user_id: u64,
        branches: &'a [u64],
    ) -> Pin<Box<dyn Future<Output = laravel::Result<HashSet<u64>>> + Send + 'a>>;
}

tokio::task_local! {
    static SEEN: Seen;
}

/// Runs the work seeing only those people.
pub async fn within<T>(seen: Seen, work: impl Future<Output = T>) -> T {
    SEEN.scope(seen, work).await
}

/// Whether the current request may show this employee. Jobs and other systems see everyone.
pub fn sees(employee_id: u64) -> bool {
    SEEN.try_with(|seen| seen.as_ref().is_none_or(|seen| seen.contains(&employee_id)))
        .unwrap_or(true)
}

/// Everyone the current request may show, for a query to filter on.
pub fn limit() -> Option<Vec<u64>> {
    SEEN.try_with(|seen| seen.as_ref().map(|seen| seen.iter().copied().collect()))
        .ok()
        .flatten()
}

/// Who the person may see in the tenant. Call it inside `tenancy::run`.
pub async fn seen_by(scope: TenantScope, user_id: u64) -> laravel::Result<Seen> {
    let branches = of(scope, user_id).await?;
    if branches.is_empty() {
        return Ok(None);
    }
    let audience = laravel::resolve::<dyn Audience>().await?;

    Ok(Some(Arc::new(audience.of(scope, user_id, &branches).await?)))
}

/// The branches the person is limited to.
pub async fn of(scope: TenantScope, user_id: u64) -> laravel::Result<Vec<u64>> {
    let grants = BranchGrant::query()
        .filter(BranchGrant::tenant_id.eq(scope.id()) & BranchGrant::user_id.eq(user_id))
        .order_by(BranchGrant::branch_id.asc())
        .get()
        .await?;

    Ok(grants.into_iter().map(|grant| grant.branch_id).collect())
}

/// Everyone who is limited to some branch.
pub async fn restricted_users(scope: TenantScope) -> laravel::Result<HashSet<u64>> {
    let grants = BranchGrant::query()
        .filter(BranchGrant::tenant_id.eq(scope.id()))
        .get()
        .await?;

    Ok(grants.into_iter().map(|grant| grant.user_id).collect())
}

/// Limits the person to these branches, or lifts the limit with none.
pub async fn save(scope: TenantScope, user_id: u64, branches: &[u64]) -> laravel::Result<()> {
    let branches: BTreeSet<u64> = branches.iter().copied().collect();

    db::transaction(async |_| {
        BranchGrant::query()
            .filter(BranchGrant::tenant_id.eq(scope.id()) & BranchGrant::user_id.eq(user_id))
            .delete()
            .await?;
        for branch_id in &branches {
            let branch_id = *branch_id;
            create!(BranchGrant {
                tenant_id: scope.id(),
                user_id,
                branch_id,
            })
            .await?;
        }

        Ok(())
    })
    .await
}
