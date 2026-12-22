//! Reimbursement categories and claims in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::{
    ReimbursementCategory as CategoryRow, ReimbursementClaim as ClaimRow, ReimbursementReceiptReading as ReadingRow,
};
use crate::domains::reimbursement::domain::repositories::ReimbursementRepository;
use crate::domains::reimbursement::domain::{Category, CategoryDetails, Claim, ClaimStatus, ReceiptReading};
use crate::shared::tenancy::TenantScope;

pub struct PostgresReimbursementRepository;

/// Rows of the tenant that still hold a part of a limit.
fn counting(scope: TenantScope) -> laravel::db::Condition {
    ClaimRow::tenant_id.eq(scope.id())
        & (ClaimRow::status.eq(ClaimStatus::Pending)
            | ClaimRow::status.eq(ClaimStatus::Approved)
            | ClaimRow::status.eq(ClaimStatus::Paid))
}

impl ReimbursementRepository for PostgresReimbursementRepository {
    async fn lock(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<()> {
        let key = format!("reimbursement:{}:{employee_id}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn lock_receipt(&self, scope: TenantScope, hash: &str) -> laravel::Result<()> {
        let key = format!("reimbursement_receipt:{}:{hash}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn categories(&self, scope: TenantScope) -> laravel::Result<Vec<Category>> {
        let rows = CategoryRow::query()
            .filter(CategoryRow::tenant_id.eq(scope.id()))
            .order_by(CategoryRow::name.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Category::from).collect())
    }

    async fn save_category(
        &self,
        scope: TenantScope,
        id: Option<u64>,
        details: &CategoryDetails,
    ) -> laravel::Result<Option<Category>> {
        let details = details.clone();
        let Some(id) = id else {
            let row = create!(CategoryRow {
                tenant_id: scope.id(),
                name: details.name,
                per_claim: details.per_claim,
                per_month: details.per_month,
                per_year: details.per_year,
                needs_receipt: details.needs_receipt,
                taxable: details.taxable,
                min_service_months: details.min_service_months,
            })
            .await?;

            return Ok(Some(row.into()));
        };
        let held = CategoryRow::tenant_id.eq(scope.id()) & CategoryRow::id.eq(id);
        let written = update!(CategoryRow::query().filter(held) {
            name: details.name,
            per_claim: details.per_claim,
            per_month: details.per_month,
            per_year: details.per_year,
            needs_receipt: details.needs_receipt,
            taxable: details.taxable,
            min_service_months: details.min_service_months,
        })
        .await?;
        if written == 0 {
            return Ok(None);
        }

        Ok(CategoryRow::query()
            .filter(CategoryRow::tenant_id.eq(scope.id()) & CategoryRow::id.eq(id))
            .first()
            .await?
            .map(Category::from))
    }

    async fn archive_category(&self, scope: TenantScope, id: u64) -> laravel::Result<bool> {
        let held = CategoryRow::tenant_id.eq(scope.id()) & CategoryRow::id.eq(id) & CategoryRow::archived_at.is_null();
        let written = update!(CategoryRow::query().filter(held) {
            archived_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(written > 0)
    }

    async fn add(&self, scope: TenantScope, claim: Claim) -> laravel::Result<Claim> {
        let row = create!(ClaimRow {
            tenant_id: scope.id(),
            employee_id: claim.employee_id,
            category_id: claim.category_id,
            amount: claim.amount,
            expense_date: claim.expense_date,
            description: claim.description,
            receipt_name: claim.receipt_name,
            receipt_path: claim.receipt_path,
            receipt_sha256: claim.receipt_sha256,
            status: claim.status,
            requested_by_sub: claim.requested_by_sub,
        })
        .await?;

        Ok(row.into())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Claim>> {
        let row = ClaimRow::query()
            .filter(ClaimRow::tenant_id.eq(scope.id()) & ClaimRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Claim::from))
    }

    async fn of(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Claim>> {
        let rows = ClaimRow::query()
            .filter(ClaimRow::tenant_id.eq(scope.id()) & ClaimRow::employee_id.eq(employee_id))
            .order_by(ClaimRow::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Claim::from).collect())
    }

    async fn between(&self, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<Claim>> {
        let rows = ClaimRow::query()
            .filter(
                ClaimRow::tenant_id.eq(scope.id()) & ClaimRow::expense_date.ge(from) & ClaimRow::expense_date.le(to),
            )
            .order_by(ClaimRow::expense_date.asc())
            .order_by(ClaimRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Claim::from).collect())
    }

    async fn pending(&self, scope: TenantScope) -> laravel::Result<Vec<Claim>> {
        let rows = ClaimRow::query()
            .filter(ClaimRow::tenant_id.eq(scope.id()) & ClaimRow::status.eq(ClaimStatus::Pending))
            .order_by(ClaimRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Claim::from).collect())
    }

    async fn held(
        &self,
        scope: TenantScope,
        employee_id: u64,
        category_id: u64,
        from: Date,
        to: Date,
    ) -> laravel::Result<i64> {
        let rows = ClaimRow::query()
            .filter(
                counting(scope)
                    & ClaimRow::employee_id.eq(employee_id)
                    & ClaimRow::category_id.eq(category_id)
                    & ClaimRow::expense_date.ge(from)
                    & ClaimRow::expense_date.le(to),
            )
            .get()
            .await?;

        Ok(rows.iter().map(|row| row.approved_amount.unwrap_or(row.amount)).sum())
    }

    async fn keep_reading(
        &self,
        scope: TenantScope,
        employee_id: u64,
        sha256: &str,
        reading: &ReceiptReading,
    ) -> laravel::Result<()> {
        let held = ReadingRow::tenant_id.eq(scope.id())
            & ReadingRow::employee_id.eq(employee_id)
            & ReadingRow::sha256.eq(sha256.to_owned());
        let confidence = reading.confidence_bps.map(i32::from);
        let written = update!(ReadingRow::query().filter(held) {
            provider: reading.provider.clone(),
            merchant: reading.merchant.clone(),
            receipt_date: reading.date,
            total: reading.total,
            confidence_bps: confidence,
        })
        .await?;
        if written == 0 {
            create!(ReadingRow {
                tenant_id: scope.id(),
                employee_id: employee_id,
                sha256: sha256.to_owned(),
                provider: reading.provider.clone(),
                merchant: reading.merchant.clone(),
                receipt_date: reading.date,
                total: reading.total,
                confidence_bps: confidence,
            })
            .await?;
        }

        Ok(())
    }

    async fn reading_of(
        &self,
        scope: TenantScope,
        employee_id: u64,
        sha256: &str,
    ) -> laravel::Result<Option<ReceiptReading>> {
        Ok(ReadingRow::query()
            .filter(
                ReadingRow::tenant_id.eq(scope.id())
                    & ReadingRow::employee_id.eq(employee_id)
                    & ReadingRow::sha256.eq(sha256.to_owned()),
            )
            .first()
            .await?
            .map(ReceiptReading::from))
    }

    async fn link_reading(
        &self,
        scope: TenantScope,
        employee_id: u64,
        sha256: &str,
        claim_id: u64,
    ) -> laravel::Result<()> {
        let held = ReadingRow::tenant_id.eq(scope.id())
            & ReadingRow::employee_id.eq(employee_id)
            & ReadingRow::sha256.eq(sha256.to_owned());
        update!(ReadingRow::query().filter(held) { claim_id: Some(claim_id) }).await?;

        Ok(())
    }

    async fn receipt_taken(&self, scope: TenantScope, sha256: &str) -> laravel::Result<bool> {
        let found = ClaimRow::query()
            .filter(counting(scope) & ClaimRow::receipt_sha256.eq(sha256.to_owned()))
            .first()
            .await?;

        Ok(found.is_some())
    }

    async fn same_claim(
        &self,
        scope: TenantScope,
        employee_id: u64,
        category_id: u64,
        expense_date: Date,
        amount: i64,
    ) -> laravel::Result<bool> {
        let found = ClaimRow::query()
            .filter(
                counting(scope)
                    & ClaimRow::employee_id.eq(employee_id)
                    & ClaimRow::category_id.eq(category_id)
                    & ClaimRow::expense_date.eq(expense_date)
                    & ClaimRow::amount.eq(amount),
            )
            .first()
            .await?;

        Ok(found.is_some())
    }

    async fn set_status(
        &self,
        scope: TenantScope,
        id: u64,
        from: ClaimStatus,
        to: ClaimStatus,
    ) -> laravel::Result<bool> {
        let held = ClaimRow::tenant_id.eq(scope.id()) & ClaimRow::id.eq(id) & ClaimRow::status.eq(from);
        let written = if to == ClaimStatus::Rejected {
            // Nothing is agreed to in what is turned down, even if an earlier turn had agreed to a part.
            update!(ClaimRow::query().filter(held) {
                status: to,
                approved_amount: None::<i64>,
                approval_note: None::<String>,
            })
            .await?
        } else {
            update!(ClaimRow::query().filter(held) {
                status: to,
            })
            .await?
        };

        Ok(written > 0)
    }

    async fn set_approved(
        &self,
        scope: TenantScope,
        id: u64,
        amount: i64,
        note: Option<&str>,
    ) -> laravel::Result<bool> {
        let held = ClaimRow::tenant_id.eq(scope.id()) & ClaimRow::id.eq(id) & ClaimRow::status.eq(ClaimStatus::Pending);
        let written = update!(ClaimRow::query().filter(held) {
            approved_amount: Some(amount),
            approval_note: note.map(str::to_owned),
        })
        .await?;

        Ok(written > 0)
    }

    async fn mark_paid(&self, scope: TenantScope, id: u64, reference: &str, by_sub: &str) -> laravel::Result<bool> {
        let held = ClaimRow::tenant_id.eq(scope.id())
            & ClaimRow::id.eq(id)
            & ClaimRow::status.eq(ClaimStatus::Approved)
            & ClaimRow::cutoff_id.is_null();
        let written = update!(ClaimRow::query().filter(held) {
            status: ClaimStatus::Paid,
            paid_at: Some(laravel::now().timestamp()),
            paid_ref: Some(reference.to_owned()),
            paid_by_sub: Some(by_sub.to_owned()),
        })
        .await?;

        Ok(written > 0)
    }

    async fn payable(&self, scope: TenantScope, through: Date) -> laravel::Result<Vec<Claim>> {
        let rows = ClaimRow::query()
            .filter(
                ClaimRow::tenant_id.eq(scope.id())
                    & ClaimRow::status.eq(ClaimStatus::Approved)
                    & ClaimRow::cutoff_id.is_null()
                    & ClaimRow::expense_date.le(through),
            )
            .order_by(ClaimRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Claim::from).collect())
    }

    async fn in_cutoff(&self, scope: TenantScope, cutoff_id: u64) -> laravel::Result<Vec<Claim>> {
        let rows = ClaimRow::query()
            .filter(ClaimRow::tenant_id.eq(scope.id()) & ClaimRow::cutoff_id.eq(cutoff_id))
            .order_by(ClaimRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Claim::from).collect())
    }

    async fn attach(&self, scope: TenantScope, ids: &[u64], cutoff_id: u64) -> laravel::Result<u64> {
        let held = ClaimRow::tenant_id.eq(scope.id())
            & ClaimRow::id.is_in(ids.to_vec())
            & ClaimRow::status.eq(ClaimStatus::Approved)
            & ClaimRow::cutoff_id.is_null();

        update!(ClaimRow::query().filter(held) {
            cutoff_id: Some(cutoff_id),
        })
        .await
    }

    async fn detach(&self, scope: TenantScope, cutoff_id: u64) -> laravel::Result<u64> {
        let held = ClaimRow::tenant_id.eq(scope.id())
            & ClaimRow::cutoff_id.eq(cutoff_id)
            & ClaimRow::status.eq(ClaimStatus::Approved);

        update!(ClaimRow::query().filter(held) {
            cutoff_id: None::<u64>,
        })
        .await
    }

    async fn reverse(&self, scope: TenantScope, cutoff_id: u64) -> laravel::Result<Vec<Claim>> {
        let held = ClaimRow::tenant_id.eq(scope.id())
            & ClaimRow::cutoff_id.eq(cutoff_id)
            & ClaimRow::status.eq(ClaimStatus::Paid);
        let rows = ClaimRow::query()
            .filter(held.clone())
            .order_by(ClaimRow::id.asc())
            .get()
            .await?;
        update!(ClaimRow::query().filter(held) {
            status: ClaimStatus::Approved,
            paid_at: None::<laravel::time::Timestamp>,
            paid_ref: None::<String>,
            paid_by_sub: None::<String>,
        })
        .await?;

        Ok(rows.into_iter().map(Claim::from).collect())
    }

    async fn settle(&self, scope: TenantScope, cutoff_id: u64, reference: &str, by_sub: &str) -> laravel::Result<u64> {
        let held = ClaimRow::tenant_id.eq(scope.id())
            & ClaimRow::cutoff_id.eq(cutoff_id)
            & ClaimRow::status.eq(ClaimStatus::Approved);

        update!(ClaimRow::query().filter(held) {
            status: ClaimStatus::Paid,
            paid_at: Some(laravel::now().timestamp()),
            paid_ref: Some(reference.to_owned()),
            paid_by_sub: Some(by_sub.to_owned()),
        })
        .await
    }
}
