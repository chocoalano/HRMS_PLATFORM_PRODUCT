//! The competency library and the set a cycle uses of it.

use laravel::prelude::Enum;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompetencyDetails {
    pub name: String,
    pub description: String,
    /// What behaviour each point of the scale from 1 to 5 looks like.
    pub levels: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Competency {
    pub id: u64,
    pub details: CompetencyDetails,
    pub archived: bool,
}

/// Whom a competency of a cycle is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CompetencyTarget {
    All,
    Department,
    Position,
}

impl CompetencyTarget {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "all" => Some(Self::All),
            "department" => Some(Self::Department),
            "position" => Some(Self::Position),
            _ => None,
        }
    }
}

/// A competency to add to a cycle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompetencyChoice {
    pub competency_id: u64,
    pub target: CompetencyTarget,
    /// The department or position, empty for everyone.
    pub target_name: String,
}

/// A competency as a cycle holds it: a copy, so that the library may change without it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CycleCompetency {
    pub competency_id: u64,
    pub target: CompetencyTarget,
    pub target_name: String,
    pub name: String,
    pub description: String,
    pub levels: Vec<String>,
}
