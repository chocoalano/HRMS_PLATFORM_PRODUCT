//! A custom report: what it draws on, as a definition that is written once and never changed. Editing
//! a report adds a version; a run points at the version it ran, so it can be explained years later.

use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use super::dataset::{FieldKind, Value};
use super::datasets::{Allowlist, allowlist};
use super::fields::{Classification, Field, highest};
use super::settings::{MAX_RETENTION_DAYS, MIN_RETENTION_DAYS};

/// The most values a set filter may hold.
pub const MAX_SET: usize = 200;
pub const MAX_FIELDS: usize = 40;
pub const MAX_FILTERS: usize = 20;
pub const MAX_GROUPS: usize = 5;
pub const MAX_AGGREGATES: usize = 10;
pub const MAX_ORDERS: usize = 5;
pub const NAME_LENGTH: usize = 120;

/// A value in a filter, with its kind said out loud: a date is not a word that looks like one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operand {
    Text(String),
    Int(i64),
    /// Whole rupiah.
    Money(i64),
    Bool(bool),
    Date(Date),
}

impl Operand {
    pub const fn kind(&self) -> FieldKind {
        match self {
            Self::Text(_) => FieldKind::Text,
            Self::Int(_) => FieldKind::Int,
            Self::Money(_) => FieldKind::Money,
            Self::Bool(_) => FieldKind::Bool,
            Self::Date(_) => FieldKind::Date,
        }
    }

    pub fn value(&self) -> Value {
        match self {
            Self::Text(text) => Value::Text(text.clone()),
            Self::Int(number) => Value::Int(*number),
            Self::Money(rupiah) => Value::Money(*rupiah),
            Self::Bool(flag) => Value::Bool(*flag),
            Self::Date(day) => Value::Date(*day),
        }
    }
}

/// What a report narrows its rows by. A filter only narrows: what the reader may see is the server's
/// to say, and there is no filter that names a tenant or a branch the reader was not given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReportFilter {
    Is { field: String, value: Operand },
    In { field: String, values: Vec<Operand> },
    Between { field: String, from: Operand, to: Operand },
}

impl ReportFilter {
    pub fn field(&self) -> &str {
        match self {
            Self::Is { field, .. } | Self::In { field, .. } | Self::Between { field, .. } => field,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AggregateFn {
    Count,
    Sum,
    Avg,
    Min,
    Max,
}

impl AggregateFn {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Count => "count",
            Self::Sum => "sum",
            Self::Avg => "avg",
            Self::Min => "min",
            Self::Max => "max",
        }
    }
}

/// One figure of a summary report: how many rows, or the sum, average, lowest or highest of a field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Aggregation {
    pub function: AggregateFn,
    /// What `count` leaves out and the others need.
    #[serde(default)]
    pub field: Option<String>,
}

impl Aggregation {
    /// The name of the column it makes: `count`, `sum_gross`.
    pub fn column(&self) -> String {
        match &self.field {
            Some(field) => format!("{}_{field}", self.function.as_str()),
            None => self.function.as_str().to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    #[default]
    Asc,
    Desc,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Order {
    /// A column the report makes.
    pub field: String,
    #[serde(default)]
    pub direction: Direction,
}

/// What a report is made of. A detail report lists `fields`; a summary report groups and aggregates,
/// and lists nothing else.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportSpec {
    pub dataset: String,
    #[serde(default)]
    pub fields: Vec<String>,
    #[serde(default)]
    pub filters: Vec<ReportFilter>,
    #[serde(default)]
    pub group_by: Vec<String>,
    #[serde(default)]
    pub aggregates: Vec<Aggregation>,
    #[serde(default)]
    pub order_by: Vec<Order>,
    /// How many days the file of a run is kept; the tenant's setting when none.
    #[serde(default)]
    pub retain_days: Option<u8>,
}

/// What a valid spec comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    /// The most sensitive field it touches, filters included: a filter on a score tells of the score.
    pub class: Classification,
    /// The fields it selects, groups or aggregates.
    pub field_count: usize,
    /// The columns of what it makes, in order.
    pub columns: Vec<String>,
}

/// Why a spec, or what was asked of a report, was not taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReportRefusal {
    UnknownDataset,
    /// A field the dataset does not offer to reports.
    UnknownField(String),
    /// Nothing to list.
    Empty,
    /// A detail report and a summary one at once.
    MixedShape,
    /// Grouping needs a figure to give per group.
    NeedsAggregate,
    Duplicate(String),
    BadAggregate(String),
    /// A filter whose values are not of the field's kind, or whose range runs backwards.
    BadFilter(String),
    TooManyValues(String),
    /// More of a part of the report than it may have.
    TooMany(&'static str),
    BadOrder(String),
    BadRetention,
    NameBlank,
    NameTooLong,
    /// No such report for this person: not there, someone else's private one, or another tenant's.
    NotFound,
    /// Someone else's shared report: seen, not changed.
    NotOwner,
    /// Sharing is for those who may manage analytics.
    NeedsManage,
    Archived,
}

impl ReportRefusal {
    pub fn message(&self) -> String {
        match self {
            Self::UnknownDataset => "Dataset tidak dikenal.".to_owned(),
            Self::UnknownField(name) => format!("Bidang `{name}` tidak tersedia untuk laporan pada dataset ini."),
            Self::Empty => "Pilih sedikitnya satu bidang.".to_owned(),
            Self::MixedShape => "Laporan rinci dan laporan ringkasan tidak dapat digabung.".to_owned(),
            Self::NeedsAggregate => "Pengelompokan butuh sedikitnya satu agregasi.".to_owned(),
            Self::Duplicate(name) => format!("`{name}` disebut lebih dari sekali."),
            Self::BadAggregate(name) => format!("Agregasi `{name}` tidak cocok dengan jenis bidangnya."),
            Self::BadFilter(name) => format!("Filter `{name}` tidak sesuai dengan jenis bidangnya."),
            Self::TooManyValues(name) => {
                format!("Filter `{name}` memuat lebih dari {MAX_SET} nilai.")
            }
            Self::TooMany(part) => format!("Terlalu banyak {part} pada satu laporan."),
            Self::BadOrder(name) => format!("Urutan `{name}` bukan kolom laporan ini."),
            Self::BadRetention => {
                format!("Masa simpan keluaran harus antara {MIN_RETENTION_DAYS} dan {MAX_RETENTION_DAYS} hari.")
            }
            Self::NameBlank => "Isi nama laporan.".to_owned(),
            Self::NameTooLong => format!("Nama laporan paling banyak {NAME_LENGTH} karakter."),
            Self::NotFound => "Laporan tidak ditemukan.".to_owned(),
            Self::NotOwner => "Laporan ini milik orang lain.".to_owned(),
            Self::NeedsManage => "Membagikan laporan butuh izin mengelola analytics.".to_owned(),
            Self::Archived => "Laporan yang diarsipkan tidak dapat diubah.".to_owned(),
        }
    }
}

/// Checks a spec against the list of its dataset, and says what it comes to.
pub fn validate(spec: &ReportSpec, allowed: &Allowlist) -> Result<Checked, ReportRefusal> {
    for (part, count, most) in [
        ("bidang", spec.fields.len(), MAX_FIELDS),
        ("filter", spec.filters.len(), MAX_FILTERS),
        ("pengelompokan", spec.group_by.len(), MAX_GROUPS),
        ("agregasi", spec.aggregates.len(), MAX_AGGREGATES),
        ("urutan", spec.order_by.len(), MAX_ORDERS),
    ] {
        if count > most {
            return Err(ReportRefusal::TooMany(part));
        }
    }
    if let Some(days) = spec.retain_days
        && !(MIN_RETENTION_DAYS..=MAX_RETENTION_DAYS).contains(&days)
    {
        return Err(ReportRefusal::BadRetention);
    }

    let summary = !spec.group_by.is_empty() || !spec.aggregates.is_empty();
    if summary && !spec.fields.is_empty() {
        return Err(ReportRefusal::MixedShape);
    }
    if summary && spec.aggregates.is_empty() {
        return Err(ReportRefusal::NeedsAggregate);
    }
    if !summary && spec.fields.is_empty() {
        return Err(ReportRefusal::Empty);
    }

    let mut touched: Vec<Field> = Vec::new();
    for name in spec.fields.iter().chain(&spec.group_by) {
        let field = allowed
            .field(name)
            .ok_or_else(|| ReportRefusal::UnknownField(name.clone()))?;
        if touched.iter().any(|seen| seen.name == field.name) {
            return Err(ReportRefusal::Duplicate(name.clone()));
        }
        touched.push(field);
    }

    let mut columns: Vec<String> = spec.fields.iter().chain(&spec.group_by).cloned().collect();
    let mut figures: Vec<Field> = Vec::new();
    for aggregation in &spec.aggregates {
        let column = aggregation.column();
        let field = match &aggregation.field {
            Some(name) => Some(
                allowed
                    .field(name)
                    .ok_or_else(|| ReportRefusal::UnknownField(name.clone()))?,
            ),
            None => None,
        };
        if !can_aggregate(aggregation.function, field.map(|field| field.kind)) {
            return Err(ReportRefusal::BadAggregate(column));
        }
        if columns.contains(&column) {
            return Err(ReportRefusal::Duplicate(column));
        }
        columns.push(column);
        figures.extend(field);
    }

    let mut classes: Vec<Classification> = touched.iter().chain(&figures).map(|field| field.class).collect();
    for filter in &spec.filters {
        let field = allowed
            .field(filter.field())
            .ok_or_else(|| ReportRefusal::UnknownField(filter.field().to_owned()))?;
        check_filter(filter, field)?;
        classes.push(field.class);
    }

    if let Some(order) = spec.order_by.iter().find(|order| !columns.contains(&order.field)) {
        return Err(ReportRefusal::BadOrder(order.field.clone()));
    }

    let mut named: Vec<&str> = touched.iter().chain(&figures).map(|field| field.name).collect();
    named.sort_unstable();
    named.dedup();

    Ok(Checked {
        class: highest(classes),
        field_count: named.len(),
        columns,
    })
}

/// Checks the filters that come with a run, not with the report, against the fields a report may name:
/// each is on the list, of the kind its value is, and no more revealing than the report already is, so
/// that a filter cannot be used to ask about what the report does not show.
pub fn check_filters(
    filters: &[ReportFilter],
    allowed: &Allowlist,
    ceiling: Classification,
) -> Result<(), ReportRefusal> {
    if filters.len() > MAX_FILTERS {
        return Err(ReportRefusal::TooMany("filter"));
    }
    for filter in filters {
        let field = allowed
            .field(filter.field())
            .ok_or_else(|| ReportRefusal::UnknownField(filter.field().to_owned()))?;
        check_filter(filter, field)?;
        if field.class > ceiling {
            return Err(ReportRefusal::BadFilter(field.name.to_owned()));
        }
    }

    Ok(())
}

/// A count counts rows and names no field; the rest work on a field of a kind they can.
const fn can_aggregate(function: AggregateFn, kind: Option<FieldKind>) -> bool {
    matches!(
        (function, kind),
        (AggregateFn::Count, None)
            | (
                AggregateFn::Sum | AggregateFn::Avg,
                Some(FieldKind::Int | FieldKind::Money)
            )
            | (
                AggregateFn::Min | AggregateFn::Max,
                Some(FieldKind::Int | FieldKind::Money | FieldKind::Date)
            )
    )
}

fn check_filter(filter: &ReportFilter, field: Field) -> Result<(), ReportRefusal> {
    let bad = || ReportRefusal::BadFilter(field.name.to_owned());
    match filter {
        ReportFilter::Is { value, .. } => (value.kind() == field.kind).then_some(()).ok_or_else(bad),
        ReportFilter::In { values, .. } => {
            if values.len() > MAX_SET {
                return Err(ReportRefusal::TooManyValues(field.name.to_owned()));
            }
            if values.is_empty() || values.iter().any(|value| value.kind() != field.kind) {
                return Err(bad());
            }

            Ok(())
        }
        ReportFilter::Between { from, to, .. } => {
            let ordered = match (from, to) {
                (Operand::Int(from), Operand::Int(to)) | (Operand::Money(from), Operand::Money(to)) => from <= to,
                (Operand::Date(from), Operand::Date(to)) => from <= to,
                _ => false,
            };
            (ordered && from.kind() == field.kind).then_some(()).ok_or_else(bad)
        }
    }
}

/// The class of a spec, if its dataset and fields are ones the code publishes.
pub fn class_of(spec: &ReportSpec) -> Option<Classification> {
    let allowed = allowlist(&spec.dataset)?;

    validate(spec, &allowed).ok().map(|checked| checked.class)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    /// Only its owner.
    Private,
    /// Everyone who holds an analytics view.
    Shared,
}

impl Visibility {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Private => "private",
            Self::Shared => "shared",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Self::Private, Self::Shared]
            .into_iter()
            .find(|one| one.as_str() == text)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Definition {
    pub id: u64,
    /// What the outside names it by; the number is the tenant's own.
    pub public_id: String,
    pub name: String,
    pub owner_sub: String,
    pub visibility: Visibility,
    pub archived_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

impl Definition {
    /// Whether the person may open it: their own, or one that was shared.
    pub fn is_seen_by(&self, sub: &str) -> bool {
        self.visibility == Visibility::Shared || self.owner_sub == sub
    }
}

/// One saved state of a report. Written once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub version: u32,
    pub spec: ReportSpec,
    pub created_by_sub: String,
    pub created_at: Timestamp,
}

/// A report and one of its versions, the latest unless another was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub definition: Definition,
    pub version: Version,
}

/// What the repository is given to start a report with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewReport {
    pub name: String,
    pub owner_sub: String,
    pub spec: ReportSpec,
}
