//! What becomes of the scores once reviews close: the figures kept for each person, the committee
//! that may adjust them, every adjustment and its reason, and what is handed on once published.

use laravel::prelude::Enum;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use super::{Decimal, Group, ShownGroup};

/// Low, medium or high: the potential a manager gives, and the band a score falls in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Low,
    Medium,
    High,
}

impl Level {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Self::Low, Self::Medium, Self::High]
            .into_iter()
            .find(|one| one.as_str() == text)
    }
}

/// One competency of one person, made only of the groups that may be shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompetencyResult {
    pub competency_id: u64,
    pub name: String,
    /// The mean of each group shown, from 1 to 5.
    pub groups: Vec<(Group, Decimal)>,
    pub score: Option<Decimal>,
    /// What the groups shown wrote, each in alphabetical order, which says nothing of who or when.
    pub comments: Vec<(Group, String)>,
}

/// What stood behind a score when reviews closed. A group too small to be shown is not in here at
/// all, so nothing made from this can give it away.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultSheet {
    pub groups: Vec<ShownGroup>,
    pub competencies: Vec<CompetencyResult>,
    pub summaries: Vec<(Group, String)>,
}

#[derive(Clone, Debug)]
pub struct NewResult {
    pub employee_id: u64,
    pub department: Option<String>,
    pub plan_version: u32,
    pub kpi: Option<Decimal>,
    pub competency: Option<Decimal>,
    pub raw: Option<Decimal>,
    /// What the manager gave.
    pub potential: Option<Level>,
    pub sheet: ResultSheet,
}

/// One person's result in a cycle.
#[derive(Clone, Debug)]
pub struct ResultRecord {
    pub id: u64,
    pub cycle_id: u64,
    pub employee_id: u64,
    /// As their record said when they were added to the cycle.
    pub department: Option<String>,
    pub plan_version: u32,
    pub kpi: Option<Decimal>,
    pub competency: Option<Decimal>,
    /// As computed when reviews closed. It is never written again.
    pub raw: Option<Decimal>,
    pub potential: Option<Level>,
    pub calibrated_score: Option<Decimal>,
    pub calibrated_potential: Option<Level>,
    /// How many times the committee has changed it.
    pub revision: u32,
    pub sheet: ResultSheet,
    /// The box of the nine, fixed at publication.
    pub box_number: Option<u8>,
    pub published_on: Option<Date>,
    pub acknowledged_on: Option<Date>,
    /// What the person answered when acknowledging.
    pub response: Option<String>,
}

impl ResultRecord {
    /// The calibrated score, or else the computed one.
    pub fn final_score(&self) -> Option<Decimal> {
        self.calibrated_score.or(self.raw)
    }

    pub fn final_potential(&self) -> Option<Level> {
        self.calibrated_potential.or(self.potential)
    }
}

/// Someone who calibrates a cycle, for every department or for those named.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitteeMember {
    pub cycle_id: u64,
    pub employee_id: u64,
    pub member_sub: String,
    /// `None` is every department.
    pub departments: Option<Vec<String>>,
}

/// One change of the committee.
#[derive(Clone, Debug)]
pub struct NewCalibration {
    pub employee_id: u64,
    pub by_employee_id: u64,
    pub by_sub: String,
    pub score_before: Option<Decimal>,
    pub score_after: Option<Decimal>,
    pub potential_before: Option<Level>,
    pub potential_after: Option<Level>,
    pub reason: String,
    pub made_on: Date,
}

#[derive(Clone, Debug)]
pub struct Calibration {
    pub by_employee_id: u64,
    pub score_before: Option<Decimal>,
    pub score_after: Option<Decimal>,
    pub potential_before: Option<Level>,
    pub potential_after: Option<Level>,
    pub reason: String,
    pub made_on: Date,
}

/// What a published cycle hands to whatever decides bonuses or promotions. Nothing here writes to
/// payroll.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ApprovedResult {
    pub cycle_id: u64,
    pub employee_id: u64,
    pub score: Decimal,
    /// The box of the nine, when a potential was given.
    pub box_number: Option<u8>,
    /// Goes up with each change the committee made before publishing, from 1.
    pub version: u32,
}
