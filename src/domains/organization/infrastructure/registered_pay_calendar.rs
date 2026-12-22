//! The pay period's cut-off as whoever the application registered serves it.

use laravel::time::civil::Date;

use crate::domains::organization::application::ports::{Answering, PayCalendar};
use crate::shared::tenancy::TenantScope;

pub struct RegisteredPayCalendar;

impl PayCalendar for RegisteredPayCalendar {
    fn cutoff_day(&self, scope: TenantScope) -> Answering<'_, Option<u8>> {
        Box::pin(async move { laravel::resolve::<dyn PayCalendar>().await?.cutoff_day(scope).await })
    }

    fn fixed_periods(&self, scope: TenantScope) -> Answering<'_, usize> {
        Box::pin(async move { laravel::resolve::<dyn PayCalendar>().await?.fixed_periods(scope).await })
    }

    fn closed(&self, scope: TenantScope, from: Date, to: Date) -> Answering<'_, bool> {
        Box::pin(async move {
            laravel::resolve::<dyn PayCalendar>()
                .await?
                .closed(scope, from, to)
                .await
        })
    }
}
