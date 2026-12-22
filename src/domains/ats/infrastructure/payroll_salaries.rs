//! What payroll is told of a new hire, through its own use case.

use laravel::time::civil::Date;

use crate::domains::ats::application::ports::Wages;
use crate::domains::payroll::{self, SalaryCommand, run_payroll};
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;

pub struct PayrollSalaries;

impl Wages for PayrollSalaries {
    async fn record(
        &self,
        tenant: &Tenant,
        actor: &User,
        employee_id: u64,
        from: Date,
        basic: i64,
    ) -> laravel::Result<bool> {
        let salary = SalaryCommand {
            id: 0,
            employee_id,
            effective_from: from,
            basic,
            fixed_allowance: 0,
            variable_allowance: 0,
            grade: None,
        };

        Ok(run_payroll::record_salary(&payroll::ports(), tenant, actor, salary)
            .await?
            .is_ok())
    }
}
