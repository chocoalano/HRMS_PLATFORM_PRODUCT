//! What a use case is asked to do.

use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::domains::attendance::domain::{Direction, Point, Source};

/// Puts one shift, or a day off, on the chosen weekdays of a period for several people.
#[derive(Clone, Debug)]
pub struct FillRoster {
    pub employee_ids: Vec<u64>,
    pub from: Date,
    pub to: Date,
    /// 1 is Monday and 7 Sunday.
    pub weekdays: Vec<u8>,
    /// No shift means a day off.
    pub shift_id: Option<u64>,
    /// Keeps the day's other shifts and adds this one. Otherwise it takes their place.
    pub split: bool,
}

/// A clock-in or clock-out as a client sends it. When it happened is the server's to say.
#[derive(Clone, Debug)]
pub struct ClockCommand {
    pub direction: Direction,
    pub source: Source,
    pub point: Point,
    pub accuracy_m: Option<f64>,
    /// The client itself says the place was made up.
    pub mocked: bool,
    pub reason: Option<String>,
    pub device_at: Option<Timestamp>,
    pub client_key: String,
    pub selfie: Vec<u8>,
}

/// What someone says the times of a day were, as the clocks at their site show them.
#[derive(Clone, Debug)]
pub struct CorrectionCommand {
    pub work_date: Date,
    /// Which shift, when the day has more than one.
    pub entry_id: Option<u64>,
    /// Minutes from midnight.
    pub clock_in: Option<u16>,
    pub clock_out: Option<u16>,
    pub reason: String,
    pub evidence: Option<Evidence>,
}

#[derive(Clone, Debug)]
pub struct Evidence {
    pub name: String,
    pub contents: Vec<u8>,
}
