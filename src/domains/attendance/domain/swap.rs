//! One person asking a colleague to take their shift and give them theirs.

use laravel::prelude::Enum;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SwapStatus {
    /// Waits for the colleague.
    Asked,
    /// Waits for whoever decides.
    Agreed,
    Approved,
    /// The colleague said no.
    Declined,
    Rejected,
    Cancelled,
}

impl SwapStatus {
    pub fn open(self) -> bool {
        matches!(self, Self::Asked | Self::Agreed)
    }
}

/// One of the two shifts, and whose it was when the swap was asked for.
#[derive(Clone, Copy, Debug)]
pub struct SwapSide {
    pub employee_id: u64,
    pub entry_id: u64,
    pub date: Date,
}

#[derive(Clone, Debug)]
pub struct Swap {
    /// 0 until it is kept.
    pub id: u64,
    pub requester: SwapSide,
    pub colleague: SwapSide,
    pub reason: String,
    pub status: SwapStatus,
    pub requested_by_sub: String,
    pub note: Option<String>,
}

impl Swap {
    pub fn shares_a_shift_with(&self, entry_id: u64) -> bool {
        self.requester.entry_id == entry_id || self.colleague.entry_id == entry_id
    }
}
