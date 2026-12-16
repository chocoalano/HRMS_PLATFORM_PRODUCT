//! What someone is paid, as cash advances ask for it.

use crate::domains::cash_advance::Wages;
use crate::domains::organization::Answering;
use crate::domains::payroll::domain::repositories::PayrollRepository;
use crate::domains::payroll::domain::salary_on;
use crate::domains::payroll::infrastructure::postgres_payroll_repository::PostgresPayrollRepository;
use crate::shared::tenancy;
use crate::shared::tenancy::TenantScope;

pub struct PayrollWages;

impl Wages for PayrollWages {
    /// The basic wage and fixed allowances in force today: what an advance is figured on.
    fn monthly(&self, scope: TenantScope, employee_id: u64) -> Answering<'_, Option<i64>> {
        Box::pin(async move {
            let salaries: Vec<_> = PostgresPayrollRepository
                .salaries(scope)
                .await?
                .into_iter()
                .filter(|one| one.employee_id == employee_id)
                .collect();

            Ok(salary_on(&salaries, tenancy::today()).map(|one| one.basic + one.fixed_allowance))
        })
    }
}
