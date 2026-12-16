//! Something an employee asked for, and the turns in which it is answered.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Subject {
    Leave,
    Overtime,
    Reimbursement,
    CashAdvance,
    /// People to be hired, answered before recruitment may start.
    Requisition,
    /// Pay offered above what a requisition agreed to, answered before the offer may be sent.
    Offer,
}

impl Subject {
    pub const ALL: [Self; 6] = [
        Self::Leave,
        Self::Overtime,
        Self::Reimbursement,
        Self::CashAdvance,
        Self::Requisition,
        Self::Offer,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Leave => "leave",
            Self::Overtime => "overtime",
            Self::Reimbursement => "reimbursement",
            Self::CashAdvance => "cash_advance",
            Self::Requisition => "requisition",
            Self::Offer => "offer",
        }
    }

    /// The kind whose rule says who answers this one.
    pub const fn ruled_by(self) -> Self {
        match self {
            Self::Offer => Self::Requisition,
            other => other,
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|subject| subject.as_str() == word)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Pending,
    Approved,
    Rejected,
    Cancelled,
}

/// What becomes of a turn nobody answers in time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum OnOverdue {
    /// HR is told, and it keeps waiting.
    #[default]
    Escalate,
    /// It counts as agreed. Only where HR chose so.
    Approve,
}

impl OnOverdue {
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "escalate" => Some(Self::Escalate),
            "approve" => Some(Self::Approve),
            _ => None,
        }
    }
}

/// How long each turn may take. Without hours there is no limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Terms {
    /// Which saving of the rule these are; 0 while the tenant has saved none.
    pub version: u32,
    pub hours: Option<u16>,
    pub on_overdue: OnOverdue,
}

/// A group a rule gives a turn to, whoever in it answers first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Pool {
    Hr,
    Finance,
}

/// Who a rule asks after the managers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extra {
    pub department_head: bool,
    pub hr: bool,
    pub finance: bool,
}

/// How a kind of request is answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    pub levels: u8,
    pub extra: Extra,
    pub terms: Terms,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            levels: 1,
            extra: Extra::default(),
            terms: Terms::default(),
        }
    }
}

/// One thing an approver may want to know before answering, as it stood when asked. `ok` is false
/// where it deserves a second look.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub label: String,
    pub value: String,
    pub ok: bool,
    /// The employees `value` names, so that a reader limited to some branches is named only those.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<u64>,
}

impl Check {
    pub fn new(label: impl Into<String>, value: impl Into<String>, ok: bool) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            ok,
            people: Vec::new(),
        }
    }
}

/// Who a new turn is for. Without an approver or a pool it is HR's, for want of anyone else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Turn {
    pub approver_id: Option<u64>,
    /// The manager whose place the approver takes, when delegated.
    pub standing_in_for: Option<u64>,
    pub pool: Option<Pool>,
}

/// One turn. No approver means it is HR's, unless its pool is Finance.
#[derive(Clone, Debug)]
pub struct Step {
    pub level: u8,
    pub approver_id: Option<u64>,
    /// The manager whose place the approver takes, when delegated.
    pub standing_in_for: Option<u64>,
    pub pool: Option<Pool>,
    /// None while it waits.
    pub approved: Option<bool>,
    pub decided_by_sub: Option<String>,
    pub decided_at: Option<Timestamp>,
    pub note: Option<String>,
    /// When it is late, from the moment it became this turn.
    pub due_at: Option<Timestamp>,
    pub reminded_at: Option<Timestamp>,
    /// When HR was told it was late.
    pub overdue_at: Option<Timestamp>,
}

#[derive(Clone, Debug)]
pub struct Request {
    pub id: u64,
    pub subject: Subject,
    /// The row of the domain that owns it.
    pub subject_id: u64,
    pub employee_id: u64,
    pub requested_by_sub: String,
    /// What an approver reads, as it stood when asked.
    pub title: String,
    pub detail: String,
    /// Where the paper that backs it can be read.
    pub evidence_url: Option<String>,
    pub checks: Vec<Check>,
    /// The most an answer may agree to, for the kinds of request that are about a sum: an approver
    /// may agree to less than was asked, never more.
    pub adjustable: Option<i64>,
    pub state: State,
    pub terms: Terms,
    /// By level, the first first.
    pub steps: Vec<Step>,
    pub created_at: Timestamp,
}

impl Request {
    /// The turn that is being waited on.
    pub fn current(&self) -> Option<&Step> {
        (self.state == State::Pending)
            .then(|| self.steps.iter().find(|step| step.approved.is_none()))
            .flatten()
    }
}

/// A request as it is made.
#[derive(Clone, Debug)]
pub struct NewRequest {
    pub subject: Subject,
    pub subject_id: u64,
    pub employee_id: u64,
    pub requested_by_sub: String,
    pub title: String,
    pub detail: String,
    pub evidence_url: Option<String>,
    pub checks: Vec<Check>,
    pub adjustable: Option<i64>,
}

/// Who is looking: their own record, and the kinds of request they keep for HR.
#[derive(Clone, Debug)]
pub struct Actor {
    pub employee_id: Option<u64>,
    pub sub: String,
    pub manages: Vec<Subject>,
    /// Whether they answer the turns that are Finance's.
    pub finance: bool,
}
