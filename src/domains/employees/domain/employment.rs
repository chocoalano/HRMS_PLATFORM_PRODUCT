//! Where someone stands in their employment, and how that changes over time.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::domains::organization::{Approval, LineRefusal};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum EmployeeStatus {
    Active,
    Inactive,
    Terminated,
    Resigned,
    /// Taken on, with a first day still to come: part of the records, not yet of the workforce.
    Incoming,
}

impl EmployeeStatus {
    /// Whether the employment is over, whoever ended it.
    pub const fn has_left(self) -> bool {
        matches!(self, Self::Terminated | Self::Resigned)
    }
}

/// How many employees a tenant has, in all and in each status.
#[derive(Serialize)]
pub struct StatusCounts {
    pub all: u64,
    pub active: u64,
    pub inactive: u64,
    pub terminated: u64,
    pub resigned: u64,
    /// Not in `all`: they do not work here yet.
    pub incoming: u64,
}

/// The kind of agreement someone works under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum EmploymentType {
    /// PKWTT.
    Permanent,
    /// PKWT.
    Contract,
    Probation,
    Intern,
    Freelance,
}

/// Why someone's employment changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Movement {
    Placement,
    Renewal,
    /// Taken on for good.
    Permanent,
    Promotion,
    Mutation,
    Demotion,
    Termination,
    Resignation,
    /// Puts right what was recorded wrongly.
    Correction,
}

impl Movement {
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "placement" => Some(Self::Placement),
            "renewal" => Some(Self::Renewal),
            "permanent" => Some(Self::Permanent),
            "promotion" => Some(Self::Promotion),
            "mutation" => Some(Self::Mutation),
            "demotion" => Some(Self::Demotion),
            "termination" => Some(Self::Termination),
            "resignation" => Some(Self::Resignation),
            "correction" => Some(Self::Correction),
            _ => None,
        }
    }

    /// The status the record ends in, when the movement ends the employment.
    pub const fn ends(self) -> Option<EmployeeStatus> {
        match self {
            Self::Termination => Some(EmployeeStatus::Terminated),
            Self::Resignation => Some(EmployeeStatus::Resigned),
            _ => None,
        }
    }
}

/// Why a change can't be asked for or decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeRefusal {
    NotFound,
    NotPending,
    /// Whoever asked can't decide it.
    OwnProposal,
    /// Nobody decides a change about themselves.
    OwnRecord,
    /// An approved dismissal is not undone by whoever recorded it.
    OwnCancellation,
    UnknownDepartment,
    UnknownPosition,
    UnknownBranch,
    UnknownManager,
    /// The new manager's line can't stand.
    Manager(LineRefusal),
}

/// Why a contract end does not suit the kind of agreement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContractEndProblem {
    Missing,
    NotAllowed,
    BeforeItStarts,
}

impl EmploymentType {
    /// The stored word, or the Indonesian abbreviation a file may use.
    pub fn parse(word: &str) -> Option<Self> {
        match word.to_ascii_lowercase().as_str() {
            "permanent" | "pkwtt" => Some(Self::Permanent),
            "contract" | "pkwt" => Some(Self::Contract),
            "probation" => Some(Self::Probation),
            "intern" => Some(Self::Intern),
            "freelance" => Some(Self::Freelance),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Permanent => "permanent",
            Self::Contract => "contract",
            Self::Probation => "probation",
            Self::Intern => "intern",
            Self::Freelance => "freelance",
        }
    }

    pub fn contract_end_problem(self, effective: Date, end: Option<Date>) -> Option<ContractEndProblem> {
        match (self, end) {
            (Self::Permanent, Some(_)) => Some(ContractEndProblem::NotAllowed),
            (Self::Contract | Self::Probation | Self::Intern, None) => Some(ContractEndProblem::Missing),
            (_, Some(end)) if end < effective => Some(ContractEndProblem::BeforeItStarts),
            _ => None,
        }
    }
}

/// What HR says is changing. A position, department or branch left out stays as it is.
#[derive(Clone, Debug)]
pub struct EmploymentTerms {
    pub movement: Movement,
    pub employment_type: EmploymentType,
    pub position: Option<String>,
    pub department: Option<String>,
    pub branch_id: Option<u64>,
    /// The branch's name, filled in from the platform's list.
    pub branch: Option<String>,
    /// Who they report to from that day.
    pub manager_id: Option<u64>,
    pub contract_end: Option<Date>,
    pub effective_date: Date,
    pub reason: String,
    /// Payroll reads this with the effective date to work out a partial period.
    pub affects_salary: bool,
    /// One of the employee's documents, when the change rests on a paper.
    pub document_id: Option<u64>,
    /// Only on a change that ends the employment: the person never came to work, so the seat they held
    /// in recruitment is given back when it is applied.
    pub never_started: bool,
}

/// One change as it is kept.
#[derive(Clone, Debug)]
pub struct EmploymentChange {
    pub id: u64,
    pub employee_id: u64,
    pub terms: EmploymentTerms,
    pub approval: Approval,
    pub recorded_by_sub: String,
    pub decision_note: Option<String>,
    pub applied_at: Option<Timestamp>,
    pub cancelled_at: Option<Timestamp>,
    pub cancel_reason: Option<String>,
}

impl EmploymentChange {
    /// Not cancelled or turned down, and its day has not been dealt with.
    pub fn is_waiting(&self) -> bool {
        self.applied_at.is_none() && self.cancelled_at.is_none() && self.approval != Approval::Rejected
    }

    /// Asked for and not yet decided.
    pub fn is_pending(&self) -> bool {
        self.approval == Approval::Pending && self.cancelled_at.is_none()
    }

    fn is_in(&self) -> bool {
        self.applied_at.is_some() && self.cancelled_at.is_none()
    }

    /// Whether this one being in already keeps `other` off the record: it is for a later day, or
    /// recorded later for the same one. Leaving is only set aside by an agreement that was also
    /// recorded after it, so that a date written ahead never keeps someone who left.
    pub fn overtakes(&self, other: &Self) -> bool {
        if !self.is_in() {
            return false;
        }
        if other.terms.movement.ends().is_none() {
            return (self.terms.effective_date, self.id) > (other.terms.effective_date, other.id);
        }

        self.terms.movement.ends().is_none()
            && self.terms.effective_date > other.terms.effective_date
            && self.id > other.id
    }

    /// The change that says how someone is employed now: the applied one with the latest day, and
    /// of two on one day the later recorded. Leaving is not an agreement, so the last one held stays.
    pub fn in_force(changes: &[Self]) -> Option<&Self> {
        changes
            .iter()
            .filter(|change| change.is_in())
            .filter(|change| change.terms.movement.ends().is_none())
            .max_by_key(|change| (change.terms.effective_date, change.id))
    }
}
