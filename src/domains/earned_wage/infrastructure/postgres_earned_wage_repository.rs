//! Earned wage terms, agreements and withdrawals in PostgreSQL. The provider's secret is encrypted
//! with the application's key.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::Timestamp;

use super::records::{EarnedWageConsent as ConsentRow, EarnedWageSetting as SettingRow, EarnedWageWithdrawal as Row};
use crate::domains::earned_wage::domain::repositories::{EarnedWageRepository, NewWithdrawal, PolicySave, Settlement};
use crate::domains::earned_wage::domain::{Policy, ProviderTarget, Repayment, Withdrawal, WithdrawalStatus};
use crate::shared::tenancy::TenantScope;

pub struct PostgresEarnedWageRepository;

fn rows(found: Vec<Row>) -> Vec<Withdrawal> {
    found.into_iter().map(Withdrawal::from).collect()
}

impl EarnedWageRepository for PostgresEarnedWageRepository {
    async fn lock(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<()> {
        let key = format!("earned_wage:{}:{employee_id}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn policy(&self, scope: TenantScope) -> laravel::Result<Policy> {
        let row = SettingRow::query()
            .filter(SettingRow::tenant_id.eq(scope.id()))
            .first()
            .await?;

        Ok(row.map_or_else(Policy::default, Policy::from))
    }

    async fn target(&self, scope: TenantScope) -> laravel::Result<Option<ProviderTarget>> {
        let row = SettingRow::query()
            .filter(SettingRow::tenant_id.eq(scope.id()))
            .first()
            .await?;

        Ok(row.filter(|row| row.enabled).map(|row| ProviderTarget {
            kind: row.provider,
            url: row.provider_url.clone(),
            secret: row.provider_secret.as_ref().map(|secret| secret.as_ref().to_owned()),
            sandbox: row.sandbox_outcome,
        }))
    }

    async fn save_policy(&self, scope: TenantScope, save: &PolicySave) -> laravel::Result<()> {
        let policy = &save.policy;
        let held = SettingRow::query()
            .filter(SettingRow::tenant_id.eq(scope.id()))
            .first()
            .await?;
        let Some(row) = held else {
            create!(SettingRow {
                tenant_id: scope.id(),
                enabled: policy.enabled,
                provider: policy.provider,
                provider_url: policy.provider_url.clone(),
                provider_secret: save.secret.clone(),
                sandbox_outcome: policy.sandbox,
                percent_cap: i32::from(policy.percent_cap),
                min_amount: policy.min_amount,
                max_amount: policy.max_amount,
                max_per_period: i32::from(policy.max_per_period),
                min_service_months: i32::from(policy.min_service_months),
                fee_kind: policy.fee_kind,
                fee_value: policy.fee_value,
                fee_bearer: policy.fee_bearer,
                terms_text: policy.terms_text.clone(),
                terms_version: i32::try_from(policy.terms_version).unwrap_or(1),
                declared_by_sub: policy.declared_by_sub.clone(),
                declared_at: policy.declared_at,
                declaration_version: policy.declaration_version.clone(),
            })
            .await?;

            return Ok(());
        };
        let held = SettingRow::tenant_id.eq(scope.id()) & SettingRow::id.eq(row.id);
        update!(SettingRow::query().filter(held.clone()) {
            enabled: policy.enabled,
            provider: policy.provider,
            provider_url: policy.provider_url.clone(),
            sandbox_outcome: policy.sandbox,
            percent_cap: i32::from(policy.percent_cap),
            min_amount: policy.min_amount,
            max_amount: policy.max_amount,
            max_per_period: i32::from(policy.max_per_period),
            min_service_months: i32::from(policy.min_service_months),
            fee_kind: policy.fee_kind,
            fee_value: policy.fee_value,
            fee_bearer: policy.fee_bearer,
            terms_text: policy.terms_text.clone(),
            terms_version: i32::try_from(policy.terms_version).unwrap_or(1),
            declared_by_sub: policy.declared_by_sub.clone(),
            declared_at: policy.declared_at,
            declaration_version: policy.declaration_version.clone(),
        })
        .await?;
        if let Some(secret) = &save.secret {
            update!(SettingRow::query().filter(held) {
                provider_secret: Some(secret.clone()),
            })
            .await?;
        }

        Ok(())
    }

    async fn consent(
        &self,
        scope: TenantScope,
        employee_id: u64,
        version: u32,
        by_sub: &str,
        at: Timestamp,
    ) -> laravel::Result<bool> {
        if self.consented(scope, employee_id, version).await? {
            return Ok(false);
        }
        create!(ConsentRow {
            tenant_id: scope.id(),
            employee_id: employee_id,
            terms_version: i32::try_from(version).unwrap_or(i32::MAX),
            accepted_by_sub: by_sub.to_owned(),
            accepted_at: at,
        })
        .await?;

        Ok(true)
    }

    async fn consented(&self, scope: TenantScope, employee_id: u64, version: u32) -> laravel::Result<bool> {
        let found = ConsentRow::query()
            .filter(
                ConsentRow::tenant_id.eq(scope.id())
                    & ConsentRow::employee_id.eq(employee_id)
                    & ConsentRow::terms_version.eq(i32::try_from(version).unwrap_or(i32::MAX)),
            )
            .first()
            .await?;

        Ok(found.is_some())
    }

    async fn add(&self, scope: TenantScope, new: &NewWithdrawal) -> laravel::Result<Withdrawal> {
        let row = create!(Row {
            tenant_id: scope.id(),
            employee_id: new.employee_id,
            period: new.period.clone(),
            requested_on: new.requested_on,
            amount: new.amount,
            fee: new.fee,
            fee_bearer: new.fee_bearer,
            status: WithdrawalStatus::Requested,
            repayment: Repayment::Open,
            reference: new.reference.clone(),
            client_key: new.client_key.clone(),
            provider: new.provider,
            attempts: 0,
            terms_version: i32::try_from(new.terms_version).unwrap_or(1),
            requested_by_sub: new.requested_by_sub.clone(),
        })
        .await?;

        Ok(row.into())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Withdrawal>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Withdrawal::from))
    }

    async fn by_client_key(
        &self,
        scope: TenantScope,
        employee_id: u64,
        client_key: &str,
    ) -> laravel::Result<Option<Withdrawal>> {
        let row = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::employee_id.eq(employee_id)
                    & Row::client_key.eq(client_key.to_owned()),
            )
            .first()
            .await?;

        Ok(row.map(Withdrawal::from))
    }

    async fn of(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Withdrawal>> {
        let found = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id))
            .order_by(Row::id.desc())
            .get()
            .await?;

        Ok(rows(found))
    }

    async fn all(&self, scope: TenantScope) -> laravel::Result<Vec<Withdrawal>> {
        let found = Row::query()
            .filter(Row::tenant_id.eq(scope.id()))
            .order_by(Row::id.desc())
            .get()
            .await?;

        Ok(rows(found))
    }

    async fn claim_first_try(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Withdrawal>> {
        let held = Row::tenant_id.eq(scope.id())
            & Row::id.eq(id)
            & Row::status.eq(WithdrawalStatus::Requested)
            & Row::attempts.eq(0);
        let taken = update!(Row::query().filter(held) {
            attempts: 1,
        })
        .await?;
        if taken == 0 {
            return Ok(None);
        }

        self.find(scope, id).await
    }

    async fn claim_retry(&self, scope: TenantScope, id: u64, seen: u32) -> laravel::Result<bool> {
        let seen = i32::try_from(seen).unwrap_or(i32::MAX);
        let held = Row::tenant_id.eq(scope.id())
            & Row::id.eq(id)
            & Row::attempts.eq(seen)
            & Row::status.is_in(vec![WithdrawalStatus::Requested, WithdrawalStatus::Unknown]);
        let taken = update!(Row::query().filter(held) {
            attempts: seen + 1,
        })
        .await?;

        Ok(taken > 0)
    }

    async fn settle(&self, scope: TenantScope, id: u64, settlement: &Settlement) -> laravel::Result<bool> {
        let held = Row::tenant_id.eq(scope.id())
            & Row::id.eq(id)
            & Row::status.is_in(vec![WithdrawalStatus::Requested, WithdrawalStatus::Unknown]);
        let ended = matches!(settlement.status, WithdrawalStatus::Paid | WithdrawalStatus::Failed);
        let written = update!(Row::query().filter(held) {
            status: settlement.status,
            provider_reference: settlement.provider_reference.clone(),
            last_error: settlement.error.map(str::to_owned),
            settled_at: ended.then_some(settlement.at),
        })
        .await?;

        Ok(written > 0)
    }

    async fn unsettled(&self, scope: TenantScope, before: Timestamp) -> laravel::Result<Vec<Withdrawal>> {
        let found = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::status.is_in(vec![WithdrawalStatus::Requested, WithdrawalStatus::Unknown])
                    & Row::updated_at.le(before),
            )
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows(found))
    }

    async fn close(
        &self,
        scope: TenantScope,
        id: u64,
        note: &str,
        at: Timestamp,
        by_sub: &str,
    ) -> laravel::Result<bool> {
        let held = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::closed_at.is_null();
        let written = update!(Row::query().filter(held) {
            closed_at: Some(at),
            closed_by_sub: Some(by_sub.to_owned()),
            note: Some(note.to_owned()),
        })
        .await?;

        Ok(written > 0)
    }

    async fn held_in(&self, scope: TenantScope, employee_id: u64, period: &str) -> laravel::Result<Vec<Withdrawal>> {
        let found = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id) & Row::period.eq(period.to_owned()),
            )
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows(found).into_iter().filter(Withdrawal::holds_room).collect())
    }

    async fn repayable(&self, scope: TenantScope, through: &str) -> laravel::Result<Vec<Withdrawal>> {
        let found = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::status.eq(WithdrawalStatus::Paid)
                    & Row::repayment.eq(Repayment::Open)
                    & Row::cutoff_id.is_null()
                    & Row::period.le(through.to_owned()),
            )
            .order_by(Row::period.asc())
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows(found))
    }

    async fn attach(&self, scope: TenantScope, ids: &[u64], cutoff_id: u64) -> laravel::Result<u64> {
        let held = Row::tenant_id.eq(scope.id())
            & Row::id.is_in(ids.to_vec())
            & Row::status.eq(WithdrawalStatus::Paid)
            & Row::repayment.eq(Repayment::Open)
            & Row::cutoff_id.is_null();

        update!(Row::query().filter(held) {
            repayment: Repayment::Carried,
            cutoff_id: Some(cutoff_id),
        })
        .await
    }

    async fn fail(&self, scope: TenantScope, ids: &[u64], cutoff_id: u64) -> laravel::Result<u64> {
        let held = Row::tenant_id.eq(scope.id())
            & Row::id.is_in(ids.to_vec())
            & Row::status.eq(WithdrawalStatus::Paid)
            & Row::repayment.eq(Repayment::Open)
            & Row::cutoff_id.is_null();

        update!(Row::query().filter(held) {
            repayment: Repayment::Failed,
            cutoff_id: Some(cutoff_id),
        })
        .await
    }

    async fn detach(&self, scope: TenantScope, cutoff_id: u64) -> laravel::Result<u64> {
        let held = Row::tenant_id.eq(scope.id())
            & Row::cutoff_id.eq(cutoff_id)
            & Row::repayment.is_in(vec![Repayment::Carried, Repayment::Failed]);

        update!(Row::query().filter(held) {
            repayment: Repayment::Open,
            cutoff_id: None::<u64>,
        })
        .await
    }

    async fn deduct(&self, scope: TenantScope, cutoff_id: u64) -> laravel::Result<Vec<Withdrawal>> {
        let held = Row::tenant_id.eq(scope.id()) & Row::cutoff_id.eq(cutoff_id) & Row::repayment.eq(Repayment::Carried);
        let found = Row::query().filter(held.clone()).get().await?;
        update!(Row::query().filter(held) {
            repayment: Repayment::Deducted,
        })
        .await?;

        Ok(rows(found))
    }

    async fn reverse(&self, scope: TenantScope, cutoff_id: u64) -> laravel::Result<Vec<Withdrawal>> {
        let held =
            Row::tenant_id.eq(scope.id()) & Row::cutoff_id.eq(cutoff_id) & Row::repayment.eq(Repayment::Deducted);
        let found = Row::query().filter(held.clone()).get().await?;
        update!(Row::query().filter(held) {
            repayment: Repayment::Carried,
        })
        .await?;

        Ok(rows(found))
    }

    async fn postpone(&self, scope: TenantScope, id: u64, to_period: &str) -> laravel::Result<bool> {
        let held = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::repayment.eq(Repayment::Failed);
        let written = update!(Row::query().filter(held) {
            repayment: Repayment::Open,
            cutoff_id: None::<u64>,
            period: to_period.to_owned(),
        })
        .await?;

        Ok(written > 0)
    }

    async fn waive(&self, scope: TenantScope, id: u64, reason: &str) -> laravel::Result<bool> {
        let held = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::repayment.eq(Repayment::Failed);
        let written = update!(Row::query().filter(held) {
            repayment: Repayment::Waived,
            note: Some(reason.to_owned()),
        })
        .await?;

        Ok(written > 0)
    }
}
