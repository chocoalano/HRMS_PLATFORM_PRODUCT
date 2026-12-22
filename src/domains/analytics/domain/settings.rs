//! The few things a tenant sets about analytics. What it never saved is the code's.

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
