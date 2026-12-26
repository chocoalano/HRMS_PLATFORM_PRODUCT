//! A run of a report: what was asked, how far the asker's view reached, where the figures came from, and
//! the table that came of it. The row of a run stays; only the file of its output has a life.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use super::audience::Audience;
use super::certification::{Certification, is_official};
use super::dataset::{Row, TOO_MANY_ROWS, Value};
use super::errors::AnalyticsRefusal;
use super::metrics::{MetricClass, catalog};
use super::report::{AggregateFn, Aggregation, Direction, Operand, ReportFilter, ReportRefusal, ReportSpec};

/// The most rows a preview shows.
pub const PREVIEW_ROWS: usize = 50;
/// The longest stretch of days one run may read.
pub const MAX_PERIOD_DAYS: i32 = 366;
pub const PURPOSE_LENGTH: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunKind {
    /// Fifty rows, now, and no file.
    Preview,
    /// The whole table, made by a job into a file.
    Run,
}

impl RunKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Preview => "preview",
            Self::Run => "run",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Self::Preview, Self::Run]
            .into_iter()
            .find(|kind| kind.as_str() == text)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunStatus {
    Queued,
    Running,
    Succeeded,
    Failed,
    /// The file is gone; the row and what it says stay.
    Expired,
    Cancelled,
}

impl RunStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Expired => "expired",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [
            Self::Queued,
            Self::Running,
            Self::Succeeded,
            Self::Failed,
            Self::Expired,
            Self::Cancelled,
        ]
        .into_iter()
        .find(|status| status.as_str() == text)
    }

    /// Whether a run in this state may be moved to `next`. Nothing moves back, and a run that ended
    /// is only ever expired.
    pub const fn can_become(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Queued, Self::Running | Self::Failed | Self::Cancelled)
                | (Self::Running, Self::Succeeded | Self::Failed)
                | (Self::Succeeded, Self::Expired)
        )
    }
}

/// The days a run reads, as sent or as filled in when it was queued.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunPeriod {
    pub from: Date,
    pub to: Date,
}

impl RunPeriod {
    pub fn check(self) -> Result<Self, RunRefusal> {
        match self.from.until(self.to) {
            Ok(span) if (0..=MAX_PERIOD_DAYS).contains(&span.get_days()) => Ok(self),
            _ => Err(RunRefusal::BadPeriod),
        }
    }
}

/// What the client chose about a run. It only narrows: there is no place in it to name a tenant, a
/// branch, or anyone's view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunParams {
    #[serde(default)]
    pub period: Option<RunPeriod>,
    #[serde(default)]
    pub filters: Vec<ReportFilter>,
}

/// How far the asker's view reached when the run read: the server's answer, not the client's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EffectiveScope {
    pub audience: Audience,
    /// How many people it reached; `None` is everyone.
    pub people: Option<usize>,
    /// The branches a grant limited the asker to; none when no grant did.
    pub branches: Vec<u64>,
}

/// Whether the figures may be called the company's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    /// Every metric of the dataset is certified at the version in force.
    Certified,
    Uncertified,
}

impl Label {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Certified => "certified",
            Self::Uncertified => "uncertified",
        }
    }
}

/// How a report on a dataset stands with what the tenant certified. Money is not put
/// into a report before the metrics made of the same rows are certified; the rest is run and labelled
/// (the one legal metric shares the roster dataset with the plain list of people, so it labels).
pub fn label_of(dataset: &str, kept: &[Certification]) -> Result<Label, RunRefusal> {
    let on: Vec<_> = catalog().iter().filter(|metric| metric.dataset == dataset).collect();
    let official =
        |metric: &&super::metrics::MetricDefinition| is_official(metric, kept.iter().find(|row| row.key == metric.key));
    if on
        .iter()
        .any(|metric| metric.class == MetricClass::Payroll && !official(metric))
    {
        return Err(RunRefusal::NotCertified);
    }

    Ok(if !on.is_empty() && on.iter().all(official) {
        Label::Certified
    } else {
        Label::Uncertified
    })
}

/// Why a report was not run, or a run not shown. What the person reads is a fixed sentence: it names
/// nothing of any other tenant, and no row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunRefusal {
    /// No such report or run for this person.
    NotFound,
    Archived,
    NotAllowed,
    NotCertified,
    BadPeriod,
    /// A filter of the client's that is not for this report to be narrowed by.
    BadFilter(String),
    PurposeTooLong,
    BeyondScope,
    TooManyRows,
    /// The saved report no longer passes what a report must.
    Report(ReportRefusal),
    /// The queue did not take the job.
    NotQueued,
    /// Something broke; the log of the run's correlation id says what.
    Broken,
    /// The job that had it is gone: it ran out of time, or it never began.
    TimedOut,
}

/// How long a run may stay `queued` or `running` without moving before it is given up, in minutes: twice
/// the `timeout` of the job (600 seconds). The worker cancels a job at its next `await` after that time,
/// and work that holds the processor can pass it once more.
pub const STUCK_AFTER_MINUTES: i64 = 20;

impl RunRefusal {
    pub fn message(&self) -> String {
        match self {
            Self::NotFound => "Laporan atau run tidak ditemukan.".to_owned(),
            Self::Archived => "Laporan yang diarsipkan tidak dapat dijalankan.".to_owned(),
            Self::NotAllowed => "Anda tidak berhak menjalankan laporan ini.".to_owned(),
            Self::NotCertified => "Laporan ini memuat angka uang yang metriknya belum disertifikasi.".to_owned(),
            Self::BadPeriod => format!("Periode harus maju dan paling lama {MAX_PERIOD_DAYS} hari."),
            Self::BadFilter(name) => format!("Filter `{name}` tidak dapat dipakai pada laporan ini."),
            Self::PurposeTooLong => format!("Keperluan paling banyak {PURPOSE_LENGTH} karakter."),
            Self::BeyondScope => "Laporan ini di luar lingkup tampilan Anda.".to_owned(),
            Self::TooManyRows => TOO_MANY_ROWS.to_owned(),
            Self::Report(refusal) => format!("Susunan laporan tidak lagi sah. {}", refusal.message()),
            Self::NotQueued => "Run belum dapat diantre. Coba lagi.".to_owned(),
            Self::Broken => "Laporan gagal dijalankan. Sebutkan ID run ini kepada admin.".to_owned(),
            Self::TimedOut => {
                "Run tidak selesai dalam batas waktu dan dihentikan. Jalankan lagi; bila terulang, persempit periode atau filter."
                    .to_owned()
            }
        }
    }
}

impl From<AnalyticsRefusal> for RunRefusal {
    fn from(refusal: AnalyticsRefusal) -> Self {
        match refusal {
            AnalyticsRefusal::NotAllowed => Self::NotAllowed,
            AnalyticsRefusal::BeyondScope => Self::BeyondScope,
            AnalyticsRefusal::TooManyRows => Self::TooManyRows,
            AnalyticsRefusal::NotCertified => Self::NotCertified,
            _ => Self::Broken,
        }
    }
}

/// A run, as the table keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub id: u64,
    pub public_id: String,
    pub definition_id: u64,
    pub report_version: u32,
    pub dataset: String,
    pub kind: RunKind,
    pub status: RunStatus,
    pub requested_by_sub: String,
    pub params: RunParams,
    pub effective_scope: Option<serde_json::Value>,
    pub purpose: Option<String>,
    pub row_count: Option<u32>,
    pub as_of: Option<Timestamp>,
    pub lineage: Option<serde_json::Value>,
    pub certification: Option<String>,
    pub output_file: Option<String>,
    pub output_expires_at: Option<Timestamp>,
    pub error: Option<String>,
    pub correlation_id: Option<String>,
    pub finished_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

/// What the repository is given to start a run with.
#[derive(Clone, Debug, PartialEq)]
pub struct NewRun {
    pub definition_id: u64,
    pub report_version: u32,
    pub dataset: String,
    pub kind: RunKind,
    pub requested_by_sub: String,
    pub params: RunParams,
    pub purpose: Option<String>,
    pub correlation_id: String,
    /// Queued when it has none; a preview is over when it is made.
    pub outcome: Option<Outcome>,
}

/// How a run ended, as the row keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub status: RunStatus,
    pub effective_scope: Option<serde_json::Value>,
    pub row_count: Option<u32>,
    pub as_of: Option<Timestamp>,
    pub lineage: Option<serde_json::Value>,
    pub certification: Option<String>,
    pub output_file: Option<String>,
    pub output_expires_at: Option<Timestamp>,
    pub error: Option<String>,
}

/// What a report makes: named columns, and rows of cells in their order.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
}

/// The rows the client's `between` filters let through. The others narrow what the dataset is asked
/// for; this one the feeds do not know, so it is applied here, to what the reader's view already cut
/// down.
pub fn between(filters: &[ReportFilter], rows: Vec<Row>) -> Vec<Row> {
    rows.into_iter()
        .filter(|row| {
            filters.iter().all(|filter| match filter {
                ReportFilter::Between { field, from, to } => within(row.get(field), from, to),
                _ => true,
            })
        })
        .collect()
}

fn within(cell: Option<&Value>, from: &Operand, to: &Operand) -> bool {
    let (Some(cell), from, to) = (cell, from.value(), to.value()) else {
        return false;
    };
    if *cell == Value::Null {
        return false;
    }

    order(cell, &from) != Ordering::Less && order(cell, &to) != Ordering::Greater
}

fn rank(value: &Value) -> u8 {
    match value {
        Value::Null => 0,
        Value::Bool(_) => 1,
        Value::Int(_) => 2,
        Value::Money(_) => 3,
        Value::Text(_) => 4,
        Value::Date(_) => 5,
    }
}

/// Cells in one order: nothing first, then each kind by its own order.
pub fn order(a: &Value, b: &Value) -> Ordering {
    match (a, b) {
        (Value::Bool(a), Value::Bool(b)) => a.cmp(b),
        (Value::Int(a), Value::Int(b)) | (Value::Money(a), Value::Money(b)) => a.cmp(b),
        (Value::Text(a), Value::Text(b)) => a.cmp(b),
        (Value::Date(a), Value::Date(b)) => a.cmp(b),
        _ => rank(a).cmp(&rank(b)),
    }
}

/// The table a spec makes of rows that are already the reader's, narrowed, and past the dataset's
/// contract. A detail report lists its fields; a summary one groups and aggregates. A group of fewer
/// than `threshold` people has its figures hidden: they would tell who is in it. Datasets whose rows
/// are not people (`employee_id` is not one of their fields) have no such group.
pub fn shape(spec: &ReportSpec, rows: &[Row], threshold: u8) -> Table {
    let summary = !spec.aggregates.is_empty();
    let mut columns: Vec<String> = spec.fields.iter().chain(&spec.group_by).cloned().collect();
    columns.extend(spec.aggregates.iter().map(Aggregation::column));

    let mut made: Vec<Vec<Value>> = if summary {
        groups(spec, rows, threshold)
    } else {
        rows.iter()
            .map(|row| {
                spec.fields
                    .iter()
                    .map(|name| row.get(name).cloned().unwrap_or(Value::Null))
                    .collect()
            })
            .collect()
    };

    let orders: Vec<(usize, Direction)> = spec
        .order_by
        .iter()
        .filter_map(|order| {
            columns
                .iter()
                .position(|column| *column == order.field)
                .map(|place| (place, order.direction))
        })
        .collect();
    // Groups come out in the order of what they are grouped by when no order was asked for.
    let by_default: Vec<(usize, Direction)> = (0..spec.group_by.len())
        .map(|place| (spec.fields.len() + place, Direction::Asc))
        .collect();
    let sorting = if orders.is_empty() && summary {
        by_default
    } else {
        orders
    };
    if !sorting.is_empty() {
        made.sort_by(|a, b| {
            sorting
                .iter()
                .map(|(place, direction)| {
                    let found = order(&a[*place], &b[*place]);
                    if *direction == Direction::Desc {
                        found.reverse()
                    } else {
                        found
                    }
                })
                .find(|found| *found != Ordering::Equal)
                .unwrap_or(Ordering::Equal)
        });
    }

    Table { columns, rows: made }
}

fn groups(spec: &ReportSpec, rows: &[Row], threshold: u8) -> Vec<Vec<Value>> {
    let mut kept: BTreeMap<Vec<String>, (Vec<Value>, Vec<&Row>)> = BTreeMap::new();
    for row in rows {
        let key: Vec<Value> = spec
            .group_by
            .iter()
            .map(|name| row.get(name).cloned().unwrap_or(Value::Null))
            .collect();
        let name: Vec<String> = key.iter().map(|value| format!("{value:?}")).collect();
        kept.entry(name).or_insert_with(|| (key, Vec::new())).1.push(row);
    }
    // Without grouping there is still the one group of everything.
    if kept.is_empty() && spec.group_by.is_empty() {
        kept.insert(Vec::new(), (Vec::new(), Vec::new()));
    }

    kept.into_values()
        .map(|(key, members)| {
            let people: Option<u64> = members.iter().all(|row| row.int("employee_id").is_some()).then(|| {
                let mut seen: Vec<i64> = members.iter().filter_map(|row| row.int("employee_id")).collect();
                seen.sort_unstable();
                seen.dedup();
                seen.len() as u64
            });
            let hidden = people.is_some_and(|people| super::privacy::is_small(people, threshold));
            let mut cells = key;
            for aggregation in &spec.aggregates {
                cells.push(if hidden {
                    Value::Text(format!("<{threshold}"))
                } else {
                    aggregate(aggregation, &members)
                });
            }

            cells
        })
        .collect()
}

fn aggregate(aggregation: &Aggregation, members: &[&Row]) -> Value {
    let Some(field) = aggregation.field.as_deref() else {
        return Value::Int(i64::try_from(members.len()).unwrap_or(i64::MAX));
    };
    let present: Vec<&Value> = members
        .iter()
        .filter_map(|row| row.get(field))
        .filter(|value| **value != Value::Null)
        .collect();
    let (Some(first), count) = (present.first(), present.len()) else {
        return Value::Null;
    };
    let money = matches!(first, Value::Money(_));
    let make = |sum: i64| if money { Value::Money(sum) } else { Value::Int(sum) };
    let number = |value: &&Value| match value {
        Value::Int(number) | Value::Money(number) => *number,
        _ => 0,
    };

    match aggregation.function {
        AggregateFn::Count => Value::Int(i64::try_from(count).unwrap_or(i64::MAX)),
        AggregateFn::Sum => make(present.iter().map(number).fold(0_i64, i64::saturating_add)),
        AggregateFn::Avg => {
            let total: i128 = present.iter().map(|value| i128::from(number(value))).sum();
            let count = count as i128;
            // To the nearest whole number, halves away from nothing.
            make(i64::try_from((total * 2 + count).div_euclid(count * 2)).unwrap_or(i64::MAX))
        }
        AggregateFn::Min => present
            .iter()
            .copied()
            .min_by(|a, b| order(a, b))
            .cloned()
            .unwrap_or(Value::Null),
        AggregateFn::Max => present
            .iter()
            .copied()
            .max_by(|a, b| order(a, b))
            .cloned()
            .unwrap_or(Value::Null),
    }
}
