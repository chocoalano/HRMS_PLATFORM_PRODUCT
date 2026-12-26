//! The few things a tenant sets about analytics. What it never saved is the code's.

use laravel::time::civil::{DateTime, Weekday};

use super::anomaly::{AnomalyRefusal, Thresholds};
use super::errors::AnalyticsRefusal;

pub const MIN_PRIVACY_THRESHOLD: u8 = 3;
pub const MAX_PRIVACY_THRESHOLD: u8 = 50;
pub const MIN_RETENTION_DAYS: u8 = 1;
pub const MAX_RETENTION_DAYS: u8 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// A cell of fewer people than this is hidden where it could single someone out.
    pub privacy_threshold: u8,
    /// How long the file of a report run is kept.
    pub output_retention_days: u8,
    /// Whether exporting rows about people (not their money) waits for an approval.
    pub confidential_needs_approval: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            privacy_threshold: 5,
            output_retention_days: 7,
            confidential_needs_approval: false,
        }
    }
}

impl Settings {
    pub fn check(&self) -> Result<(), AnalyticsRefusal> {
        if !(MIN_PRIVACY_THRESHOLD..=MAX_PRIVACY_THRESHOLD).contains(&self.privacy_threshold) {
            return Err(AnalyticsRefusal::BadPrivacyThreshold);
        }
        if !(MIN_RETENTION_DAYS..=MAX_RETENTION_DAYS).contains(&self.output_retention_days) {
            return Err(AnalyticsRefusal::BadRetention);
        }

        Ok(())
    }

    /// The names of what differs, never the values.
    pub fn changed(&self, other: &Self) -> Vec<&'static str> {
        [
            ("privacy_threshold", self.privacy_threshold != other.privacy_threshold),
            (
                "output_retention_days",
                self.output_retention_days != other.output_retention_days,
            ),
            (
                "confidential_needs_approval",
                self.confidential_needs_approval != other.confidential_needs_approval,
            ),
        ]
        .into_iter()
        .filter_map(|(name, differs)| differs.then_some(name))
        .collect()
    }
}

/// The company's working day for what is exported: from this hour on, until the next. Where it never
/// said otherwise it is the code's: seven to seven, and Saturday and Sunday are days of rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkingHours {
    pub from: u8,
    pub until: u8,
    /// Whether Saturday and Sunday count as outside the working day.
    pub weekend_rest: bool,
}

pub const FROM_LIMITS: (u8, u8) = (0, 23);
pub const UNTIL_LIMITS: (u8, u8) = (1, 24);

impl Default for WorkingHours {
    fn default() -> Self {
        Self {
            from: 7,
            until: 19,
            weekend_rest: true,
        }
    }
}

impl WorkingHours {
    /// The day starts before it ends, and both are hours of the day (the end may be midnight).
    pub fn check(&self) -> Result<(), AnomalyRefusal> {
        let within = |value: u8, (low, high): (u8, u8)| (low..=high).contains(&value);
        if within(self.from, FROM_LIMITS) && within(self.until, UNTIL_LIMITS) && self.from < self.until {
            return Ok(());
        }

        Err(AnomalyRefusal::BadHours)
    }

    /// Whether the clocks of the company say it is outside the working day, or a day of rest.
    pub fn is_after(&self, local: DateTime) -> bool {
        let rest = self.weekend_rest && matches!(local.weekday(), Weekday::Saturday | Weekday::Sunday);
        let hour = local.hour();

        rest || hour < i8::try_from(self.from).unwrap_or(i8::MAX) || hour >= i8::try_from(self.until).unwrap_or(i8::MAX)
    }

    /// The names of what differs, never the values.
    pub fn changed(&self, other: &Self) -> Vec<&'static str> {
        [
            ("export_hours_from", self.from != other.from),
            ("export_hours_until", self.until != other.until),
            ("export_weekend_rest", self.weekend_rest != other.weekend_rest),
        ]
        .into_iter()
        .filter_map(|(name, differs)| differs.then_some(name))
        .collect()
    }
}

/// What a tenant sets about watching access: the numbers of the rules and the working day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AccessWatch {
    pub thresholds: Thresholds,
    pub hours: WorkingHours,
}

impl AccessWatch {
    /// The numbers are looked at before the hours.
    pub fn check(&self) -> Result<(), AnomalyRefusal> {
        self.thresholds.check()?;

        self.hours.check()
    }

    pub fn changed(&self, other: &Self) -> Vec<&'static str> {
        let mut names = self.thresholds.changed(&other.thresholds);
        names.extend(self.hours.changed(&other.hours));

        names
    }
}
