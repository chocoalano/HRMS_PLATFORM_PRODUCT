//! Where someone's pay stands, as whoever the application registered serves it.

use laravel::time::civil::Date;

use crate::domains::earned_wage::application::ports::Accrual;
use crate::domains::earned_wage::domain::Standing;
use crate::domains::organization::Answering;
use crate::shared::tenancy::TenantScope;

pub struct RegisteredAccrual;

impl Accrual for RegisteredAccrual {
    fn standing(&self, scope: TenantScope, employee_id: u64, today: Date) -> Answering<'_, Option<Standing>> {
        Box::pin(async move {
            laravel::resolve::<dyn Accrual>()
                .await?
                .standing(scope, employee_id, today)
                .await
        })
    }
}
