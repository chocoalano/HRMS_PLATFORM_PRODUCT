//! A request for people to be hired, and how far it has come.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RequisitionStatus {
    Draft,
    Pending,
    Approved,
    /// Recruiting: candidates may be kept against it.
    Open,
    OnHold,
    /// As many were hired as it asked for.
    Filled,
    Closed,
    Cancelled,
    Rejected,
}

impl RequisitionStatus {
    pub const ALL: [Self; 9] = [
        Self::Draft,
        Self::Pending,
        Self::Approved,
        Self::Open,
        Self::OnHold,
        Self::Filled,
        Self::Closed,
        Self::Cancelled,
        Self::Rejected,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Open => "open",
            Self::OnHold => "on_hold",
            Self::Filled => "filled",
            Self::Closed => "closed",
            Self::Cancelled => "cancelled",
            Self::Rejected => "rejected",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.as_str() == word)
    }
}

/// Why the people are wanted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum HiringReason {
    NewPosition,
    Replacement,
    Expansion,
    Other,
}

impl HiringReason {
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "new_position" => Some(Self::NewPosition),
            "replacement" => Some(Self::Replacement),
            "expansion" => Some(Self::Expansion),
            "other" => Some(Self::Other),
            _ => None,
        }
    }
}

/// What is asked for, as the form gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Details {
    pub title: String,
    pub department_id: Option<u64>,
    pub position_title: String,
    pub headcount: u32,
    pub reason: HiringReason,
    pub reason_note: String,
    /// Gross pay a month for one person, in whole rupiah.
    pub salary_min: i64,
    pub salary_max: i64,
    pub target_date: Date,
}

/// A request as it is first kept.
#[derive(Clone, Debug)]
pub struct NewRequisition {
    pub number: String,
    pub details: Details,
    pub client_key: Option<String>,
    pub requested_by_sub: String,
    pub requested_by_employee_id: u64,
}

#[derive(Clone, Debug)]
pub struct Requisition {
    pub id: u64,
    pub number: String,
    pub details: Details,
    pub hired_count: u32,
    pub status: RequisitionStatus,
    pub requested_by_sub: String,
    pub requested_by_employee_id: u64,
    pub approval_request_id: Option<u64>,
    pub decided_by_sub: Option<String>,
    pub decided_at: Option<Timestamp>,
    pub decision_note: Option<String>,
    pub opened_at: Option<Timestamp>,
    pub closed_at: Option<Timestamp>,
    pub close_reason: Option<String>,
    /// Whether it was on hold when its last seat was taken; says something only while it is filled.
    pub filled_while_held: bool,
    pub created_at: Timestamp,
}

impl Requisition {
    pub fn within(&self, reach: &Reach) -> bool {
        match reach {
            Reach::Everything => true,
            Reach::Own(sub) => *sub == self.requested_by_sub,
        }
    }
}

/// How far someone's view of requisitions goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    Everything,
    /// Only what this account asked for.
    Own(String),
}

/// What a change of status sets beside the status.
#[derive(Clone, Debug)]
pub enum Stamp {
    None,
    Submitted {
        approval_request_id: u64,
    },
    Decided {
        by_sub: String,
        at: Timestamp,
        note: Option<String>,
    },
    Opened(Timestamp),
    Closed {
        at: Timestamp,
        reason: String,
    },
}
