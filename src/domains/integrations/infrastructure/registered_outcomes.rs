//! What a delivery's end means to whoever it was for, as whoever the application registered serves it.

use crate::domains::integrations::application::ports::{Answering, Outcomes};
use crate::shared::tenancy::Tenant;

pub struct RegisteredOutcomes;

impl Outcomes for RegisteredOutcomes {
    fn gave_up<'a>(&'a self, tenant: &'a Tenant, key: &'a str) -> Answering<'a, ()> {
        Box::pin(async move { laravel::resolve::<dyn Outcomes>().await?.gave_up(tenant, key).await })
    }

    fn accepted<'a>(&'a self, tenant: &'a Tenant, key: &'a str) -> Answering<'a, ()> {
        Box::pin(async move { laravel::resolve::<dyn Outcomes>().await?.accepted(tenant, key).await })
    }
}
