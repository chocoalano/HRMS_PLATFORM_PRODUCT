//! What the overtime pages are given.

use std::collections::HashMap;

use serde::Serialize;

use crate::domains::approvals::{ProgressView, Request};
use crate::domains::overtime::request_overtime::{Line, clock};
use crate::domains::overtime::{DayType, Flag, OvertimeStatus, minutes_between};

#[derive(Serialize)]
pub struct LineView {
    pub id: u64,
    pub who: String,
    pub work_date: String,
    pub starts: String,
    pub ends: String,
    pub minutes: u32,
    pub reason: String,
    pub status: OvertimeStatus,
    pub progress: Option<ProgressView>,
    /// The kind of day, the minutes to pay and the hours after the multipliers, once worked.
    pub day: Option<DayType>,
    pub paid_minutes: Option<u32>,
    pub multiplied_hours: Option<f64>,
    pub flag: Option<Flag>,
}

impl LineView {
    pub fn of(line: Line, names: &HashMap<u64, String>, approvals: &[Request]) -> Self {
        let request = line.request;

        Self {
            id: request.id,
            who: names.get(&request.employee_id).cloned().unwrap_or_default(),
            work_date: request.work_date.to_string(),
            starts: clock(request.start_minute),
            ends: clock(request.end_minute),
            minutes: minutes_between(request.start_minute, request.end_minute),
            reason: request.reason,
            status: request.status,
            progress: approvals
                .iter()
                .find(|one| one.subject_id == request.id)
                .map(ProgressView::from),
            day: line.worth.map(|worth| worth.day),
            paid_minutes: line.worth.map(|worth| worth.minutes),
            multiplied_hours: line.worth.map(|worth| f64::from(worth.weighted) / 120.0),
            flag: line.worth.and_then(|worth| worth.flag),
        }
    }
}
