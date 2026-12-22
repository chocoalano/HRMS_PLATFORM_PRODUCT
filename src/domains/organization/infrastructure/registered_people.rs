//! The people as whoever the application registered serves them.

use crate::domains::organization::application::ports::{Answering, NameKeepers, People};
use crate::domains::organization::domain::{Field, Person};
use crate::shared::tenancy::TenantScope;

pub struct RegisteredPeople;

impl People for RegisteredPeople {
    fn all(&self, scope: TenantScope) -> Answering<'_, Vec<Person>> {
        Box::pin(async move { laravel::resolve::<dyn People>().await?.all(scope).await })
    }

    fn rename<'a>(&'a self, scope: TenantScope, field: Field, from: &'a str, to: &'a str) -> Answering<'a, u64> {
        Box::pin(async move {
            let renamed = laravel::resolve::<dyn People>()
                .await?
                .rename(scope, field, from, to)
                .await?;
            for keeper in &laravel::resolve::<NameKeepers>().await?.0 {
                keeper.rename(scope, field, from, to).await?;
            }

            Ok(renamed)
        })
    }
}
