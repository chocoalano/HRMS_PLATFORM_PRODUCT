//! The pay period's cut-off, as the organization asks for it.

use laravel::db;
use laravel::time::civil::Date;

use crate::domains::organization::{Answering, PayCalendar};
use crate::domains::payroll::domain::CutoffState;
use crate::domains::payroll::domain::repositories::{CutoffRepository, PayrollRepository};
use crate::domains::payroll::infrastructure::postgres_cutoff_repository::{PostgresCutoffRepository, inputs_key};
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

    fn closed(&self, scope: TenantScope, from: Date, to: Date) -> Answering<'_, bool> {
        Box::pin(async move {
            // Shared, so that only fixing a period waits and is waited for.
            let key = inputs_key(scope);
            db::query!("SELECT pg_advisory_xact_lock_shared(hashtext({key}))")
                .statement()
                .await?;
            let periods = PostgresCutoffRepository.cutoffs(scope).await?;

            Ok(periods
                .iter()
                .any(|period| period.state.is_fixed() && period.from <= to && period.to >= from))
        })
    }
}
