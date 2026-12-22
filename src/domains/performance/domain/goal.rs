//! Goals: KPIs and OKRs of the company, a department and a person, each with what is measured of it,
//! and the answers given to a person's set of them.

use std::fmt;

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

const SCALE: i64 = 10_000;
/// The largest number a target or a record may be.
const LARGEST: i64 = 10_000_000_000_000;

/// A number with four places, kept as ten-thousandths, so that targets and achievements are exact.
/// It is never negative.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Decimal(i64);

impl Decimal {
    pub const ZERO: Self = Self(0);
    pub const HUNDRED: Self = Self::whole(100);

    pub const fn whole(number: i64) -> Self {
        Self(number * SCALE)
    }

    /// From ten-thousandths, as it is stored.
    pub const fn from_raw(raw: i64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> i64 {
        self.0
    }

    /// Digits with at most four places after a point or a comma.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (whole, part) = text.split_once(['.', ',']).unwrap_or((text, ""));
        let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
        if whole.is_empty() && part.is_empty() || part.len() > 4 || !digits(whole) || !digits(part) {
            return None;
        }
        let whole: i64 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
        if whole > LARGEST {
            return None;
        }
        let part: i64 = format!("{part:0<4}").parse().ok()?;

        Some(Self(whole * SCALE + part))
    }

    /// `numerator / denominator`, rounded half up.
    pub(crate) fn ratio(numerator: i128, denominator: i128) -> Self {
        if denominator <= 0 {
            return Self::ZERO;
        }

        Self(i64::try_from((numerator + denominator / 2) / denominator).unwrap_or(i64::MAX))
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (whole, part) = (self.0 / SCALE, self.0 % SCALE);
        if part == 0 {
            return write!(out, "{whole}");
        }

        write!(out, "{whole}.{}", format!("{part:04}").trim_end_matches('0'))
    }
}

/// As text, so that nothing is lost on the way to the page.
impl Serialize for Decimal {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Decimal {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;

        Self::parse(&text).ok_or_else(|| de::Error::custom("not a number"))
    }
}

/// Which way a measure is good.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// More is better.
    Maximize,
    /// Less is better.
    Minimize,
    /// Done or not.
    Binary,
}

impl Direction {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "maximize" => Some(Self::Maximize),
            "minimize" => Some(Self::Minimize),
            "binary" => Some(Self::Binary),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GoalLevel {
    Company,
    Department,
    Individual,
}

impl GoalLevel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Company => "company",
            Self::Department => "department",
            Self::Individual => "individual",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "company" => Some(Self::Company),
            "department" => Some(Self::Department),
            "individual" => Some(Self::Individual),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GoalKind {
    /// One thing measured.
    Kpi,
    /// An objective measured by its key results.
    Okr,
}

impl GoalKind {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "kpi" => Some(Self::Kpi),
            "okr" => Some(Self::Okr),
            _ => None,
        }
    }
}

/// One thing measured: a KPI's, or a key result of an objective.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Measure {
    pub id: u64,
    pub title: String,
    pub direction: Direction,
    pub target: Decimal,
    pub unit: String,
    /// The latest recorded; `None` until a check-in says.
    pub actual: Option<Decimal>,
    pub actual_on: Option<Date>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeasureDetails {
    /// Set to keep a measure the goal already has, with what was recorded for it.
    pub id: Option<u64>,
    pub title: String,
    pub direction: Direction,
    pub target: Decimal,
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoalDetails {
    pub parent_id: Option<u64>,
    pub kind: GoalKind,
    pub title: String,
    pub description: String,
    /// In percent of a person's goals; company and department goals have none.
    pub weight: u32,
    pub measures: Vec<MeasureDetails>,
}

#[derive(Clone, Debug)]
pub struct NewGoal {
    pub cycle_id: u64,
    pub level: GoalLevel,
    /// Whose department goal it is.
    pub department: Option<String>,
    /// Whose individual goal it is.
    pub employee_id: Option<u64>,
    pub details: GoalDetails,
    pub client_key: Option<String>,
    pub created_by_sub: String,
}

#[derive(Clone, Debug)]
pub struct Goal {
    pub id: u64,
    pub cycle_id: u64,
    pub level: GoalLevel,
    pub department: Option<String>,
    pub employee_id: Option<u64>,
    pub parent_id: Option<u64>,
    pub kind: GoalKind,
    pub title: String,
    pub description: String,
    pub weight: u32,
    pub measures: Vec<Measure>,
}

/// What was done to a person's set of goals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PlanAction {
    Submitted,
    Approved,
    Returned,
}

/// A goal as it stood when the set was sent or answered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotGoal {
    pub title: String,
    pub weight: u32,
    /// Each measure with its target, as a sentence.
    pub measures: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct NewPlanReview {
    pub cycle_id: u64,
    pub employee_id: u64,
    pub action: PlanAction,
    pub version: u32,
    pub note: Option<String>,
    pub actor_sub: String,
    /// Their employee record, when the account has one, so the history can name them.
    pub actor_employee_id: Option<u64>,
    pub snapshot: Vec<SnapshotGoal>,
}

/// One line of the history of a person's set of goals.
#[derive(Clone, Debug)]
pub struct PlanReview {
    pub action: PlanAction,
    pub version: u32,
    pub note: Option<String>,
    pub actor_sub: String,
    /// Their employee record, when the account has one, so the history can name them.
    pub actor_employee_id: Option<u64>,
    pub snapshot: Vec<SnapshotGoal>,
    pub at: Timestamp,
}
