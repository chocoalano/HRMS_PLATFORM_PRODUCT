//! The rows of attendance's tables. Only repositories read and write them.

use laravel::crypt::Encrypted;
use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::domains::attendance::domain::{CorrectionStatus, Direction, Review, Source, SwapStatus, Zone};

#[model]
pub struct AttendanceSite {
    pub id: u64,
    pub tenant_id: u64,
    pub name: String,
    pub branch_id: Option<u64>,
    pub latitude: f64,
    pub longitude: f64,
    pub radius_m: i32,
    pub zone: Zone,
    pub archived_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct SiteAssignment {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub site_id: u64,
    pub flexible: bool,
    pub starts_on: Date,
    pub ends_on: Option<Date>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Shift {
    pub id: u64,
    pub tenant_id: u64,
    pub code: String,
    pub name: String,
    pub start_minute: i32,
    pub end_minute: i32,
    pub break_minutes: i32,
    pub tolerance_minutes: i32,
    pub archived_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct RosterEntry {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub work_date: Date,
    pub shift_id: Option<u64>,
    pub start_minute: Option<i32>,
    pub end_minute: Option<i32>,
    pub break_minutes: i32,
    pub tolerance_minutes: i32,
    pub alerted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Punch {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub direction: Direction,
    pub source: Source,
    pub received_at: Timestamp,
    pub device_at: Option<Timestamp>,
    pub work_date: Date,
    pub roster_entry_id: Option<u64>,
    pub site_id: u64,
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy_m: Option<f64>,
    pub distance_m: i32,
    pub outside: bool,
    pub unscheduled: bool,
    pub low_accuracy: bool,
    pub mocked: bool,
    pub reason: Option<String>,
    pub review: Review,
    pub reviewed_by_sub: Option<String>,
    pub reviewed_at: Option<Timestamp>,
    pub review_note: Option<String>,
    pub selfie_path: Option<String>,
    pub selfie_purged_at: Option<Timestamp>,
    pub client_key: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AttendanceCorrection {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub work_date: Date,
    pub roster_entry_id: Option<u64>,
    pub clock_in: Option<Timestamp>,
    pub clock_out: Option<Timestamp>,
    pub reason: String,
    pub evidence_path: Option<String>,
    pub evidence_name: Option<String>,
    pub status: CorrectionStatus,
    pub requested_by_sub: String,
    pub decided_by_sub: Option<String>,
    pub decided_at: Option<Timestamp>,
    pub decision_note: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AttendanceMachine {
    pub id: u64,
    pub tenant_id: u64,
    pub site_id: u64,
    pub name: String,
    #[serde(skip)]
    pub secret: Encrypted<String>,
    pub last_seen_at: Option<Timestamp>,
    pub archived_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct MachinePin {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub pin: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ShiftSwap {
    pub id: u64,
    pub tenant_id: u64,
    pub requester_id: u64,
    pub requester_entry_id: u64,
    pub requester_date: Date,
    pub colleague_id: u64,
    pub colleague_entry_id: u64,
    pub colleague_date: Date,
    pub reason: String,
    pub status: SwapStatus,
    pub requested_by_sub: String,
    pub decided_by_sub: Option<String>,
    pub decided_at: Option<Timestamp>,
    pub decision_note: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Holiday {
    pub id: u64,
    pub tenant_id: u64,
    pub day: Date,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct WorkCalendarSetting {
    pub id: u64,
    pub tenant_id: u64,
    pub week_days: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
