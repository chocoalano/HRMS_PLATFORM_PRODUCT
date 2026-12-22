//! What someone is paid, as whoever the application registered serves it.

use crate::domains::cash_advance::application::ports::Wages;
use crate::domains::organization::Answering;
use crate::shared::tenancy::TenantScope;

pub struct RegisteredWages;

impl Wages for RegisteredWages {
    fn monthly(&self, scope: TenantScope, employee_id: u64) -> Answering<'_, Option<i64>> {
        Box::pin(async move { laravel::resolve::<dyn Wages>().await?.monthly(scope, employee_id).await })
    }

    fn paid_off(&self, scope: TenantScope, installment_ids: Vec<u64>, by_sub: String) -> Answering<'_, ()> {
        Box::pin(async move {
            laravel::resolve::<dyn Wages>()
                .await?
                .paid_off(scope, installment_ids, by_sub)
                .await
        })
    }
}
