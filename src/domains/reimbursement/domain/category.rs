//! A kind of expense the company reimburses, and what limits it.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category {
    pub id: u64,
    pub name: String,
    /// Whole rupiah. Without a limit, a claim of any size may be made.
    pub per_claim: Option<i64>,
    pub per_month: Option<i64>,
    pub per_year: Option<i64>,
    pub needs_receipt: bool,
    /// Kept for payroll to carry; nothing here computes tax.
    pub taxable: bool,
    pub min_service_months: i32,
    pub archived: bool,
}

/// What HR fills in for a category.
#[derive(Clone, Debug)]
pub struct CategoryDetails {
    pub name: String,
    pub per_claim: Option<i64>,
    pub per_month: Option<i64>,
    pub per_year: Option<i64>,
    pub needs_receipt: bool,
    pub taxable: bool,
    pub min_service_months: i32,
}
