//! A performance cycle, the settings frozen when it opens, and the people who take part in it.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use super::Level;

/// Where a cycle is. It moves one step forward at a time and never back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CycleStatus {
    Draft,
    GoalSetting,
    InProgress,
    Review,
    Calibration,
    Published,
    Closed,
}

impl CycleStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::GoalSetting => "goal_setting",
            Self::InProgress => "in_progress",
            Self::Review => "review",
            Self::Calibration => "calibration",
            Self::Published => "published",
            Self::Closed => "closed",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [
            Self::Draft,
            Self::GoalSetting,
            Self::InProgress,
            Self::Review,
            Self::Calibration,
            Self::Published,
            Self::Closed,
        ]
        .into_iter()
        .find(|one| one.as_str() == text)
    }

    pub const fn next(self) -> Option<Self> {
        match self {
            Self::Draft => Some(Self::GoalSetting),
            Self::GoalSetting => Some(Self::InProgress),
            Self::InProgress => Some(Self::Review),
            Self::Review => Some(Self::Calibration),
            Self::Calibration => Some(Self::Published),
            Self::Published => Some(Self::Closed),
            Self::Closed => None,
        }
    }

    /// Whether goals may still be written, sent and answered.
    pub const fn takes_goals(self) -> bool {
        matches!(self, Self::GoalSetting | Self::InProgress)
    }

    /// Whether reviews may be written and sent.
    pub const fn takes_reviews(self) -> bool {
        matches!(self, Self::Review)
    }

    /// Whether the answers are all in: nothing more can arrive, so what they add up to may be shown.
    pub const fn reviews_closed(self) -> bool {
        matches!(self, Self::Calibration | Self::Published | Self::Closed)
    }
}

/// How often progress is expected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Cadence {
    Weekly,
    Biweekly,
    Monthly,
}

impl Cadence {
    pub const fn days(self) -> i32 {
        match self {
            Self::Weekly => 7,
            Self::Biweekly => 14,
            Self::Monthly => 30,
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "weekly" => Some(Self::Weekly),
            "biweekly" => Some(Self::Biweekly),
            "monthly" => Some(Self::Monthly),
            _ => None,
        }
    }
}

/// Whose word counts how much in a review, in percent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationWeights {
    pub manager: u32,
    pub self_assessment: u32,
    pub peer: u32,
    pub subordinate: u32,
}

/// What is fixed once a cycle leaves draft.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CycleSettings {
    /// The share of goals in the final score, in percent; the rest is competency.
    pub kpi_weight: u32,
    pub competency_weight: u32,
    /// What each point of the scale from 1 to 5 is called.
    pub scale_labels: Vec<String>,
    pub relation_weights: RelationWeights,
    /// The fewest answers of a group that are ever shown.
    pub anonymity_threshold: u32,
    /// The highest achievement a goal may count for, in percent.
    pub achievement_cap: u32,
}

impl Default for CycleSettings {
    fn default() -> Self {
        Self {
            kpi_weight: 70,
            competency_weight: 30,
            scale_labels: [
                "Jauh di bawah harapan",
                "Di bawah harapan",
                "Sesuai harapan",
                "Di atas harapan",
                "Jauh di atas harapan",
            ]
            .map(str::to_owned)
            .to_vec(),
            relation_weights: RelationWeights {
                manager: 50,
                self_assessment: 10,
                peer: 25,
                subordinate: 15,
            },
            anonymity_threshold: 3,
            achievement_cap: 120,
        }
    }
}

/// Who a cycle is for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "names", rename_all = "snake_case")]
pub enum ParticipantScope {
    All,
    /// By the department their record names.
    Departments(Vec<String>),
    /// By the branch their record names.
    Branches(Vec<String>),
}

impl ParticipantScope {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Departments(_) => "departments",
            Self::Branches(_) => "branches",
        }
    }

    pub fn names(&self) -> &[String] {
        match self {
            Self::All => &[],
            Self::Departments(names) | Self::Branches(names) => names,
        }
    }
}

/// What HR writes about a cycle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CycleDetails {
    pub name: String,
    pub starts_on: Date,
    pub ends_on: Date,
    /// Who joined after this day does not take part.
    pub join_until: Date,
    pub scope: ParticipantScope,
    pub cadence: Cadence,
    pub settings: CycleSettings,
}

#[derive(Clone, Debug)]
pub struct Cycle {
    pub id: u64,
    pub details: CycleDetails,
    pub status: CycleStatus,
    /// The day it opened for goals.
    pub opened_on: Option<Date>,
    /// The day progress started to be expected.
    pub started_on: Option<Date>,
    /// The day reviews opened.
    pub review_opened_on: Option<Date>,
    pub created_at: Timestamp,
}

/// Where one person's set of goals stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PlanStatus {
    #[default]
    Draft,
    Submitted,
    Approved,
    Returned,
}

impl PlanStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Submitted => "submitted",
            Self::Approved => "approved",
            Self::Returned => "returned",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlanState {
    pub status: PlanStatus,
    /// How many times it has been approved; a later result names the one it was built on.
    pub version: u32,
    /// What whoever returned or approved it wrote.
    pub note: Option<String>,
    pub submitted_on: Option<Date>,
    pub decided_on: Option<Date>,
    pub decided_by_sub: Option<String>,
}

/// Someone taking part in a cycle. The manager follows the reporting line of the day.
#[derive(Clone, Debug)]
pub struct Participant {
    pub id: u64,
    pub cycle_id: u64,
    pub employee_id: u64,
    pub manager_employee_id: Option<u64>,
    /// As their record said when they were added.
    pub department: Option<String>,
    pub position: Option<String>,
    pub branch: Option<String>,
    pub plan: PlanState,
    /// What their manager said of their potential, and the account that said it.
    pub potential: Option<Level>,
    pub potential_by_sub: Option<String>,
    /// Whether anyone was asked to review them when reviews opened.
    pub asked_at_opening: bool,
}

#[derive(Clone, Debug)]
pub struct NewParticipant {
    pub employee_id: u64,
    pub manager_employee_id: Option<u64>,
    pub department: Option<String>,
    pub position: Option<String>,
    pub branch: Option<String>,
}

/// Who is looking or acting.
#[derive(Clone, Copy, Debug)]
pub struct Viewer {
    /// Their employee record, when the account has one.
    pub employee_id: Option<u64>,
    /// Keeps performance for the whole company.
    pub manages: bool,
}
