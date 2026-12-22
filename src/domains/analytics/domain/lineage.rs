//! Where a figure came from, so that two figures that differ can be traced to why.

use laravel::time::Timestamp;

use super::metrics::MetricKey;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lineage {
    pub dataset: &'static str,
    /// When the rows were read.
    pub as_of: Timestamp,
    /// How many rows the figure was made of, after the reader's view narrowed them.
    pub rows: usize,
    /// The version of each formula applied.
    pub metric_versions: Vec<(MetricKey, u32)>,
    /// The locked payroll period a money figure rests on; none for a live reading.
    pub snapshot: Option<String>,
}
