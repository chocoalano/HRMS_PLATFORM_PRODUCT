//! What a reader made of a receipt. It is only a proposal for the person who claims, and a note for
//! the one who approves: nothing of it is a fact, and no amount is ever taken from it.

use laravel::time::civil::Date;

/// Every part may be missing: the reader says what it could read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceiptReading {
    /// Which reader made it: `sandbox` or `http_v1`.
    pub provider: String,
    pub merchant: Option<String>,
    pub date: Option<Date>,
    pub total: Option<i64>,
    /// How sure the reader is, in basis points (10 000 is certain).
    pub confidence_bps: Option<u16>,
}

impl ReceiptReading {
    pub const fn is_empty(&self) -> bool {
        self.merchant.is_none() && self.date.is_none() && self.total.is_none()
    }
}

/// Why a receipt has no reading. The claim goes on all the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unreadable {
    /// The tenant has not switched the reader on, so the file went nowhere.
    Disabled,
    /// The reader could not be reached or did not answer in its contract.
    Failed,
    /// The reader answered with nothing it could recognise.
    Nothing,
}
