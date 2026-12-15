//! Approved leave as whoever the application registered serves it.

use laravel::time::civil::Date;

use crate::domains::attendance::application::ports::TimeOff;
use crate::domains::attendance::domain::Away;
use crate::domains::organization::Answering;
use crate::shared::tenancy::TenantScope;

pub struct RegisteredTimeOff;

impl TimeOff for RegisteredTimeOff {
    fn away(&self, scope: TenantScope, from: Date, to: Date) -> Answering<'_, Vec<(u64, Date, Away)>> {
        Box::pin(async move { laravel::resolve::<dyn TimeOff>().await?.away(scope, from, to).await })
    }
}
