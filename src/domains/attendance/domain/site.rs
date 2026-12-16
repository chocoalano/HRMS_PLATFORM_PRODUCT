//! Where people may clock in, and who belongs where.

use laravel::prelude::Enum;
use laravel::time::civil::{Date, DateTime};
use laravel::time::{Timestamp, ToSpan, tz};
use serde::{Deserialize, Serialize};

use super::{Direction, SiteNetwork};
use crate::shared::tenancy;

/// Indonesia's three times. None of them changes with the season, so an offset says all of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    Wib,
    Wita,
    Wit,
}

impl Zone {
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "wib" => Some(Self::Wib),
            "wita" => Some(Self::Wita),
            "wit" => Some(Self::Wit),
            _ => None,
        }
    }

    /// The clock of a person who has no place of their own to clock in at: the company's, when it
    /// is one of Indonesia's three (a place that moves with the season, or lies elsewhere, has no
    /// such name here), and WIB otherwise. A site's own zone always comes first.
    pub fn fallback() -> Self {
        let company = tenancy::zone::zone();
        match company.offset_seconds(laravel::now().timestamp()) {
            28_800 => Self::Wita,
            32_400 => Self::Wit,
            _ => Self::Wib,
        }
    }

    fn time_zone(self) -> tz::TimeZone {
        let hours = match self {
            Self::Wib => 7,
            Self::Wita => 8,
            Self::Wit => 9,
        };

        tz::offset(hours).to_time_zone()
    }

    /// What the clocks and calendar there say at this moment.
    pub fn local(self, at: Timestamp) -> DateTime {
        self.time_zone().to_datetime(at)
    }

    pub fn date(self, at: Timestamp) -> Date {
        self.local(at).date()
    }

    /// The moment the clocks there show this.
    pub fn instant(self, local: DateTime) -> laravel::Result<Timestamp> {
        Ok(self.time_zone().to_timestamp(local)?)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub latitude: f64,
    pub longitude: f64,
}

const EARTH_RADIUS_M: f64 = 6_371_000.0;

/// How far apart two points are over the globe (haversine).
pub fn distance_m(from: Point, to: Point) -> f64 {
    let (from_lat, to_lat) = (from.latitude.to_radians(), to.latitude.to_radians());
    let lat = (to.latitude - from.latitude).to_radians();
    let lng = (to.longitude - from.longitude).to_radians();
    let a = (lat / 2.0).sin().powi(2) + from_lat.cos() * to_lat.cos() * (lng / 2.0).sin().powi(2);

    2.0 * EARTH_RADIUS_M * a.sqrt().asin()
}

#[derive(Clone, Debug)]
pub struct SiteDetails {
    pub name: String,
    pub branch_id: Option<u64>,
    pub point: Point,
    pub radius_m: u32,
    pub zone: Zone,
    pub network: SiteNetwork,
}

#[derive(Clone, Debug)]
pub struct Site {
    pub id: u64,
    pub details: SiteDetails,
    pub archived: bool,
}

/// That someone may clock in at a site, from a day on.
#[derive(Clone, Debug)]
pub struct Assignment {
    pub id: u64,
    pub employee_id: u64,
    pub site_id: u64,
    /// Their place is recorded but not held against the radius.
    pub flexible: bool,
    pub starts_on: Date,
    pub ends_on: Option<Date>,
}

impl Assignment {
    /// Whether it lets the person punch on the day. Someone taken off the site while at work may
    /// still leave it, a night shift included.
    pub fn serves(&self, direction: Direction, day: Date) -> bool {
        match direction {
            Direction::In => self.holds_on(day),
            Direction::Out => {
                let since = day.saturating_sub(2.days());

                self.starts_on <= day && self.ends_on.is_none_or(|last| since <= last)
            }
        }
    }

    pub fn holds_on(&self, day: Date) -> bool {
        self.starts_on <= day && self.ends_on.is_none_or(|last| day <= last)
    }
}
