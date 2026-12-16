//! What a use case is asked to do.

use laravel::time::civil::Date;

/// A receipt as uploaded.
#[derive(Clone, Debug)]
pub struct Receipt {
    pub name: String,
    pub contents: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Asking {
    pub category_id: u64,
    pub amount: i64,
    pub expense_date: Date,
    pub description: String,
    pub receipt: Option<Receipt>,
}
