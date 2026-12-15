//! One clock-in or clock-out, and where and for what it counts.

use laravel::prelude::Enum;
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use super::{Point, PunchRefusal, Site, distance_m};

/// Worse than this, what the device says of its place proves little.
pub const LOW_ACCURACY_M: f64 = 100.0;

/// How long a punch may wait in a browser before it is too old to send.
const KEPT_HOURS: i64 = 72;

/// How far a device's clock may run ahead of the server's and still be believed.
const AHEAD_MINUTES: i64 = 5;

/// When a punch kept offline counts: the device's time, which is all there is.
pub fn kept_time(device_at: Option<Timestamp>, now: Timestamp) -> Result<Timestamp, PunchRefusal> {
    let Some(at) = device_at else {
        return Err(PunchRefusal::NoDeviceTime);
    };
    let ahead = now.checked_add(AHEAD_MINUTES.minutes()).unwrap_or(now);
    let oldest = now.checked_sub(KEPT_HOURS.hours()).unwrap_or(now);
    if at > ahead {
        return Err(PunchRefusal::ClockAhead);
    }
    if at < oldest {
        return Err(PunchRefusal::KeptTooLong);
    }

    Ok(at.min(now))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    In,
    Out,
}

/// How it reached the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Web,
    Api,
    /// Kept in a browser with no connection and sent later.
    Offline,
    /// Recorded by an attendance machine.
    Machine,
}

/// Whether someone has to look at it, and what they said.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Review {
    None,
    Pending,
    Approved,
    Rejected,
}

#[derive(Clone, Debug)]
pub struct Punch {
    /// 0 until it is kept.
    pub id: u64,
    pub employee_id: u64,
    pub direction: Direction,
    pub source: Source,
    /// When it counts: by the server's clock, except one kept offline, which counts by the device's.
    pub received_at: Timestamp,
    /// When it reached the server.
    pub arrived_at: Timestamp,
    /// What the device claimed, kept as evidence only.
    pub device_at: Option<Timestamp>,
    /// The day it counts for: the one its shift starts on.
    pub work_date: Date,
    pub roster_entry_id: Option<u64>,
    pub site_id: u64,
    pub point: Point,
    pub accuracy_m: Option<f64>,
    pub distance_m: u32,
    pub outside: bool,
    pub unscheduled: bool,
    pub low_accuracy: bool,
    pub mocked: bool,
    pub reason: Option<String>,
    pub review: Review,
    pub selfie_path: Option<String>,
    /// Sent by the client, so that sending again does not punch again.
    pub client_key: String,
}

/// Which of someone's sites a place is held against.
#[derive(Clone, Copy, Debug)]
pub struct Judged<'a> {
    pub site: &'a Site,
    pub distance_m: u32,
    /// Beyond every site that would have to take them.
    pub outside: bool,
}

/// The nearest site that accepts the place; failing that, the nearest of all. A flexible
/// assignment accepts any place.
pub fn judge<'a>(places: &[(&'a Site, bool)], at: Point) -> Option<Judged<'a>> {
    places
        .iter()
        .map(|&(site, flexible)| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let away = distance_m(site.details.point, at).round() as u32;

            Judged {
                site,
                distance_m: away,
                outside: !flexible && away > site.details.radius_m,
            }
        })
        .min_by_key(|judged| (judged.outside, judged.distance_m))
}
