//! The pay period's cut-off, as the organization asks for it.

use crate::domains::organization::{Answering, PayCalendar};
use crate::domains::payroll::domain::CutoffState;
use crate::domains::payroll::domain::repositories::{CutoffRepository, PayrollRepository};
use crate::domains::payroll::infrastructure::postgres_cutoff_repository::PostgresCutoffRepository;
use crate::domains::payroll::infrastructure::postgres_payroll_repository::PostgresPayrollRepository;
use crate::shared::tenancy::TenantScope;

pub struct PayrollCalendar;

impl PayCalendar for PayrollCalendar {
    fn cutoff_day(&self, scope: TenantScope) -> Answering<'_, Option<u8>> {
        Box::pin(async move { PostgresPayrollRepository.cutoff_day(scope).await })
    }

    fn fixed_periods(&self, scope: TenantScope) -> Answering<'_, usize> {
        Box::pin(async move {
            let periods = PostgresCutoffRepository.cutoffs(scope).await?;

            Ok(periods
                .iter()
                .filter(|period| matches!(period.state, CutoffState::Locked | CutoffState::Exported))
                .count())
        })
    }
}
