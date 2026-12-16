//! A payroll period, from its preview to what finance acknowledged.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

/// Where a period stands. A period nobody has previewed has no row at all, and that is "open".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CutoffState {
    Preview,
    Locked,
    Exported,
    Acknowledged,
}

impl CutoffState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Preview => "preview",
            Self::Locked => "locked",
            Self::Exported => "exported",
            Self::Acknowledged => "acknowledged",
        }
    }

    /// From the moment of locking, the figures are fixed.
    pub const fn is_fixed(self) -> bool {
        !matches!(self, Self::Preview)
    }

    /// A period may be opened again from any state that fixed its figures.
    pub const fn may_reopen(self) -> bool {
        self.is_fixed()
    }
}

/// The only way on from a state. Opening a period again is not one of these: it is an exception,
/// with a permission and a reason of its own.
pub const fn next_allowed(from: CutoffState) -> &'static [CutoffState] {
    match from {
        CutoffState::Preview => &[CutoffState::Locked],
        CutoffState::Locked => &[CutoffState::Exported],
        CutoffState::Exported => &[CutoffState::Acknowledged],
        CutoffState::Acknowledged => &[],
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cutoff {
    pub id: u64,
    /// `YYYY-MM`: the month that names it.
    pub period: String,
    /// Starts at one, and goes up each time the period is opened again.
    pub version: u32,
    pub state: CutoffState,
    pub from: Date,
    pub to: Date,
    /// Who composed the snapshot last; the one who locks must be someone else.
    pub prepared_by_sub: Option<String>,
    pub prepared_at: Option<Timestamp>,
    pub locked_by_sub: Option<String>,
    pub locked_at: Option<Timestamp>,
    pub reopen_reason: Option<String>,
    pub reopened_by_sub: Option<String>,
}

/// The key that makes an export the same export however often it is asked for.
pub fn idempotency_key(tenant: &str, period: &str, version: u32) -> String {
    format!("{tenant}:{period}:v{version}")
}

/// The month before a `YYYY-MM` one.
pub fn previous_period(period: &str) -> Option<String> {
    let (year, month) = period.split_once('-')?;
    let (year, month): (i32, u8) = (year.parse().ok()?, month.parse().ok()?);
    if !(1..=12).contains(&month) {
        return None;
    }

    Some(if month == 1 {
        format!("{:04}-12", year - 1)
    } else {
        format!("{year:04}-{:02}", month - 1)
    })
}
