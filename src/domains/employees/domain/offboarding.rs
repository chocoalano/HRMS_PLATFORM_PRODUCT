//! What has to be settled for someone who left.

use laravel::time::Timestamp;
use serde::Serialize;

use super::AccessStatus;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OffboardingItem {
    Assets,
    Access,
    Reports,
    Payroll,
    Handover,
    Retention,
}

impl OffboardingItem {
    /// Those a person confirms, because no record says so.
    const MANUAL: [Self; 3] = [Self::Payroll, Self::Handover, Self::Retention];

    pub fn manual(name: &str) -> Option<Self> {
        Self::MANUAL.into_iter().find(|item| item.as_str() == name)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Assets => "assets",
            Self::Access => "access",
            Self::Reports => "reports",
            Self::Payroll => "payroll",
            Self::Handover => "handover",
            Self::Retention => "retention",
        }
    }
}

/// Who confirmed an item, and when.
#[derive(Clone, Debug)]
pub struct Tick {
    pub item: String,
    pub by: String,
    pub at: Timestamp,
}

#[derive(Clone, Debug)]
pub struct OffboardingLine {
    pub item: OffboardingItem,
    pub manual: bool,
    pub done: bool,
    /// How many are still open, for those that are counted.
    pub remaining: Option<usize>,
    pub tick: Option<Tick>,
}

/// Whether nothing is left to take away. Without a row, only someone with no account has none.
pub fn access_gone(user_id: Option<u64>, status: Option<AccessStatus>) -> bool {
    match status {
        Some(status) => status == AccessStatus::Revoked,
        None => user_id.is_none(),
    }
}

pub fn checklist(open_assets: usize, access_gone: bool, reports: usize, ticks: &[Tick]) -> Vec<OffboardingLine> {
    let counted = |item, open: usize| OffboardingLine {
        item,
        manual: false,
        done: open == 0,
        remaining: Some(open),
        tick: None,
    };
    let mut lines = vec![
        counted(OffboardingItem::Assets, open_assets),
        OffboardingLine {
            item: OffboardingItem::Access,
            manual: false,
            done: access_gone,
            remaining: None,
            tick: None,
        },
        counted(OffboardingItem::Reports, reports),
    ];
    lines.extend(OffboardingItem::MANUAL.into_iter().map(|item| {
        let tick = ticks.iter().find(|tick| tick.item == item.as_str()).cloned();

        OffboardingLine {
            item,
            manual: true,
            done: tick.is_some(),
            remaining: None,
            tick,
        }
    }));

    lines
}
