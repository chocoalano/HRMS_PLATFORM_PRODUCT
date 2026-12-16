//! What the reimbursement pages are given.

use std::collections::HashMap;

use serde::Serialize;

use crate::domains::approvals::{ProgressView, Request};
use crate::domains::reimbursement::domain::{Category, Claim, ClaimStatus};

#[derive(Serialize)]
pub struct ClaimView {
    pub id: u64,
    pub who: String,
    pub category: String,
    pub amount: i64,
    pub expense_date: String,
    pub description: String,
    pub receipt: Option<String>,
    pub status: ClaimStatus,
    /// What an approver agreed to pay, once one has; `amount` is what was asked.
    pub approved_amount: Option<i64>,
    /// Why it is less than was asked.
    pub approval_note: Option<String>,
    pub progress: Option<ProgressView>,
    /// A payroll period carries it, and pays it when the period is acknowledged.
    pub in_payroll: bool,
    pub paid_ref: Option<String>,
}

impl ClaimView {
    pub fn of(
        claim: Claim,
        names: &HashMap<u64, String>,
        categories: &HashMap<u64, String>,
        approvals: &[Request],
    ) -> Self {
        Self {
            id: claim.id,
            who: names.get(&claim.employee_id).cloned().unwrap_or_default(),
            category: categories.get(&claim.category_id).cloned().unwrap_or_default(),
            amount: claim.amount,
            expense_date: claim.expense_date.to_string(),
            description: claim.description,
            receipt: claim.receipt_name,
            status: claim.status,
            approved_amount: claim.approved_amount,
            approval_note: claim.approval_note,
            progress: approvals
                .iter()
                .find(|one| one.subject_id == claim.id)
                .map(ProgressView::from),
            in_payroll: claim.cutoff_id.is_some(),
            paid_ref: claim.paid_ref,
        }
    }
}

#[derive(Serialize)]
pub struct CategoryView {
    pub id: u64,
    pub name: String,
    pub per_claim: Option<i64>,
    pub per_month: Option<i64>,
    pub per_year: Option<i64>,
    pub needs_receipt: bool,
    pub taxable: bool,
    pub min_service_months: i32,
    pub archived: bool,
}

impl From<Category> for CategoryView {
    fn from(category: Category) -> Self {
        Self {
            id: category.id,
            name: category.name,
            per_claim: category.per_claim,
            per_month: category.per_month,
            per_year: category.per_year,
            needs_receipt: category.needs_receipt,
            taxable: category.taxable,
            min_service_months: category.min_service_months,
            archived: category.archived,
        }
    }
}
