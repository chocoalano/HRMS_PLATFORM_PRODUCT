//! Salaries and settings in PostgreSQL.

use laravel::model::{create, update};

use super::records::{PayrollSetting, Salary as SalaryRow};
use crate::domains::payroll::domain::Salary;
use crate::domains::payroll::domain::repositories::PayrollRepository;
use crate::shared::tenancy::TenantScope;

pub struct PostgresPayrollRepository;

impl PayrollRepository for PostgresPayrollRepository {
    async fn salaries(&self, scope: TenantScope) -> laravel::Result<Vec<Salary>> {
        let rows = SalaryRow::query()
            .filter(SalaryRow::tenant_id.eq(scope.id()))
            .order_by(SalaryRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Salary::from).collect())
    }

    async fn add_salary(&self, scope: TenantScope, salary: &Salary, by_sub: &str) -> laravel::Result<Salary> {
        let salary = salary.clone();
        let row = create!(SalaryRow {
            tenant_id: scope.id(),
            employee_id: salary.employee_id,
            effective_from: salary.effective_from,
            basic: salary.basic,
            fixed_allowance: salary.fixed_allowance,
            variable_allowance: salary.variable_allowance,
            grade: salary.grade,
            recorded_by_sub: by_sub.to_owned(),
        })
        .await?;

        Ok(row.into())
    }

    async fn cutoff_day(&self, scope: TenantScope) -> laravel::Result<Option<u8>> {
        let row = PayrollSetting::query()
            .filter(PayrollSetting::tenant_id.eq(scope.id()))
            .first()
            .await?;

        Ok(row
            .and_then(|row| row.cutoff_day)
            .and_then(|day| u8::try_from(day).ok()))
    }

    async fn save_cutoff_day(&self, scope: TenantScope, day: Option<u8>) -> laravel::Result<()> {
        let written = update!(PayrollSetting::query().filter(PayrollSetting::tenant_id.eq(scope.id())) {
            cutoff_day: day.map(i32::from),
        })
        .await?;
        if written == 0 {
            create!(PayrollSetting {
                tenant_id: scope.id(),
                cutoff_day: day.map(i32::from),
            })
            .await?;
        }

        Ok(())
    }
}
