//! What someone is paid, as whoever the application registered serves it.

use crate::domains::cash_advance::application::ports::Wages;
use crate::domains::organization::Answering;
use crate::shared::tenancy::TenantScope;

pub struct RegisteredWages;

impl Wages for RegisteredWages {
    fn monthly(&self, scope: TenantScope, employee_id: u64) -> Answering<'_, Option<i64>> {
        Box::pin(async move { laravel::resolve::<dyn Wages>().await?.monthly(scope, employee_id).await })
    }
}
