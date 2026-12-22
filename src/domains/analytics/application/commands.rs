//! What people send to the use cases.

use crate::domains::analytics::domain::export::ExportFormat;
use crate::domains::analytics::domain::governance::{CorrectionKind, HoldScope};
use crate::domains::analytics::domain::report::ReportSpec;
use crate::domains::analytics::domain::run::RunParams;
use crate::domains::analytics::domain::taxonomy::Category;

/// Certifies the metric the key names, at the version the code has now.
#[derive(Clone, Debug)]
pub struct Certify {
    pub metric: String,
    /// What the figure was checked against; needed for money and the law.
    pub validation_note: String,
}

/// Names the person who answers for a metric.
#[derive(Clone, Debug)]
pub struct AssignOwner {
    pub metric: String,
    pub owner_sub: String,
}

/// Saves a report: a new one when no id is given, else the next version of that one.
#[derive(Clone, Debug)]
pub struct SaveReport {
    pub id: Option<String>,
    pub name: String,
    pub spec: ReportSpec,
}

/// Runs a report: the version asked for, or the latest.
#[derive(Clone, Debug)]
pub struct RunReport {
    pub report_id: String,
    pub version: Option<u32>,
    pub params: RunParams,
    pub purpose: Option<String>,
}

/// Asks for the file of a run of a report.
#[derive(Clone, Debug)]
pub struct RequestExport {
    pub report_id: String,
    pub run_id: String,
    /// What the file is for; some classes need it said.
    pub purpose: Option<String>,
    pub format: ExportFormat,
}

/// What is done with a request for an export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ruling {
    Approve,
    Reject,
    /// Takes back what was approved and not yet used.
    Revoke,
}

#[derive(Clone, Debug)]
pub struct DecideExport {
    pub report_id: String,
    pub run_id: String,
    pub export_id: u64,
    pub ruling: Ruling,
}

/// Takes the file a grant gives.
#[derive(Clone, Debug)]
pub struct TakeExport {
    pub report_id: String,
    pub run_id: String,
    pub export_id: u64,
}

/// Writes a note beside a row of the trail.
#[derive(Clone, Debug)]
pub struct Correct {
    pub audit_event_id: u64,
    pub kind: CorrectionKind,
    pub reason: String,
}

/// How long the rows of a category are kept.
#[derive(Clone, Copy, Debug)]
pub struct SetRetention {
    pub category: Category,
    pub years: u32,
}

/// Keeps what the scope names from being disposed of.
#[derive(Clone, Debug)]
pub struct PlaceHold {
    pub scope: HoldScope,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct ReleaseHold {
    pub hold_id: u64,
    pub reason: String,
}

/// Deals with a finding of unusual access, with a note that says how.
#[derive(Clone, Debug)]
pub struct DecideFinding {
    pub finding_id: String,
    pub note: String,
}
