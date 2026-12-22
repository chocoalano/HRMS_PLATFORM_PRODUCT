//! What someone is paid, as cash advances ask for it.

use crate::domains::cash_advance::Wages;
use crate::domains::organization::Answering;
use crate::domains::payroll::domain::repositories::{CutoffRepository, PayrollRepository};
use crate::domains::payroll::domain::salary_on;
use crate::domains::payroll::infrastructure::postgres_cutoff_repository::PostgresCutoffRepository;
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

    fn paid_off(&self, scope: TenantScope, installment_ids: Vec<u64>, by_sub: String) -> Answering<'_, ()> {
        Box::pin(async move {
            for id in installment_ids {
                PostgresCutoffRepository
                    .resolve_paid_off(scope, id, "Kasbon sudah dilunasi lebih awal", &by_sub)
                    .await?;
            }

            Ok(())
        })
    }
}
