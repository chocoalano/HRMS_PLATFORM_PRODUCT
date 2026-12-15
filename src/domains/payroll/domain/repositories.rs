//! What the use cases read and write. Implementations are in the infrastructure layer.

use super::Salary;
use crate::shared::tenancy::TenantScope;

pub trait PayrollRepository: Send + Sync {
    /// Every salary ever recorded.
    fn salaries(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Salary>>> + Send;

    fn add_salary(
        &self,
        scope: TenantScope,
        salary: &Salary,
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<Salary>> + Send;

    fn cutoff_day(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Option<u8>>> + Send;

    fn save_cutoff_day(&self, scope: TenantScope, day: Option<u8>) -> impl Future<Output = laravel::Result<()>> + Send;
}
