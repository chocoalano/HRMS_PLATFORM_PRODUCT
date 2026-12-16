//! Where someone's pay stands today, as earned wage asks for it.

use laravel::time::civil::Date;

use crate::domains::earned_wage::{Accrual, Standing};
use crate::domains::organization::Answering;
use crate::domains::payroll::application::services::figure_accrual;
use crate::domains::payroll::ports;
use crate::shared::tenancy::TenantScope;

pub struct PayrollAccrual;

impl Accrual for PayrollAccrual {
    fn standing(&self, scope: TenantScope, employee_id: u64, today: Date) -> Answering<'_, Option<Standing>> {
        Box::pin(async move { figure_accrual::standing(&ports(), scope, employee_id, today).await })
    }
}
