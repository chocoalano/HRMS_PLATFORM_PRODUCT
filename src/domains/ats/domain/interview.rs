//! Interviews, what is judged at them, and what each interviewer scored.

use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// Something judged at an interview, and how much it counts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Criterion {
    pub name: String,
    pub weight: u32,
}

/// A criterion with what an interviewer gave it, from 1 to 5.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Score {
    pub name: String,
    pub weight: u32,
    pub score: u8,
}

#[derive(Clone, Debug)]
pub struct Interview {
    pub id: u64,
    pub application_id: u64,
    pub starts_at: Timestamp,
    pub ends_at: Timestamp,
    pub place: String,
    pub note: String,
    pub criteria: Vec<Criterion>,
    /// Employee ids.
    pub interviewers: Vec<u64>,
    pub cancelled_at: Option<Timestamp>,
    /// How many times it was moved.
    pub revision: u32,
}

/// Where and when a moved interview is now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    pub starts_at: Timestamp,
    pub ends_at: Timestamp,
    pub place: String,
    pub note: String,
}

#[derive(Clone, Debug)]
pub struct NewInterview {
    pub application_id: u64,
    pub starts_at: Timestamp,
    pub ends_at: Timestamp,
    pub place: String,
    pub note: String,
    pub criteria: Vec<Criterion>,
    pub interviewers: Vec<u64>,
    pub client_key: Option<String>,
    pub created_by_sub: String,
}

#[derive(Clone, Debug)]
pub struct Scorecard {
    pub id: u64,
    pub application_id: u64,
    pub interview_id: u64,
    pub evaluator_employee_id: u64,
    pub scores: Vec<Score>,
    /// The weighted score, out of 100.
    pub total: u32,
    pub note: String,
    pub submitted_at: Timestamp,
}

#[derive(Clone, Debug)]
pub struct NewScorecard {
    pub application_id: u64,
    pub interview_id: u64,
    pub evaluator_employee_id: u64,
    pub scores: Vec<Score>,
    pub total: u32,
    pub note: String,
    pub submitted_at: Timestamp,
}

/// Who is looking at the scorecards of one application.
#[derive(Clone, Debug)]
pub struct Viewer {
    pub employee_id: Option<u64>,
    /// The interviews of the application they are an interviewer of.
    pub interviews: Vec<u64>,
    pub recruits: bool,
}
