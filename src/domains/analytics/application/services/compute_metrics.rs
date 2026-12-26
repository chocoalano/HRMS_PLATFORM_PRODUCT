//! The metrics of the catalog, worked out from the rows of their dataset. Each formula is a plain
//! function of the rows, so that a dashboard and a report that read the same rows show the same figure.

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::domains::analytics::application::ports::{Ports, Scoped};
use crate::domains::analytics::application::services::read_dataset::Dataset;
use crate::domains::analytics::application::services::read_dataset::narrowed;
use crate::domains::analytics::application::services::{derive_audience, read_dataset};
use crate::domains::analytics::domain::certification::{Standing, standing};
use crate::domains::analytics::domain::dataset::{DatasetSpec, FeedQuery, Period, Row, Value, dataset};
use crate::domains::analytics::domain::metrics::{MetricDefinition, MetricKey, definition};
use crate::domains::analytics::domain::privacy::{Shown, is_small, shown};
use crate::domains::analytics::domain::repositories::{CertificationRepository, SettingsRepository};
use crate::domains::analytics::domain::{AnalyticsRefusal, Audience, Lineage};
use crate::shared::auth::User;
use crate::shared::tenancy::branch_access::Seen;
use crate::shared::tenancy::{Tenant, TenantScope};
use laravel::time::ToSpan;
use laravel::time::civil::Date;

/// What a figure says.
#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    Count(u64),
    /// A percentage to one decimal.
    Rate(f64),
    /// Hours to two decimals.
    Hours(f64),
    /// Days, in halves.
    Days(f64),
    /// Too few people stand behind it to say.
    Hidden {
        below: u8,
    },
    Breakdown(Vec<Slice>),
    /// Whole rupiah.
    Money(i64),
    /// What the latest locked period came to against the one before it; none when no period was locked.
    Variance(Option<Variance>),
    /// Whole days, averaged; none when there was nobody to average.
    Elapsed(Option<u32>),
    /// How far applications got, stage by stage.
    Funnel(Vec<FunnelStage>),
}

/// One locked payroll period against the one locked before it.
#[derive(Clone, Debug, PartialEq)]
pub struct Variance {
    pub period: String,
    pub previous_period: Option<String>,
    pub gross: i64,
    pub previous_gross: Option<i64>,
    pub change: Option<i64>,
    /// Of the previous period's gross, to one decimal; none when there is nothing to compare to.
    pub percent: Option<f64>,
}

/// One stage of the pipeline: how many applications got there, and of those that came in, the share.
#[derive(Clone, Debug, PartialEq)]
pub struct FunnelStage {
    pub name: String,
    pub reached: Shown,
    /// None while too few got there to say.
    pub rate: Option<f64>,
}

/// One group of a breakdown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slice {
    pub dimension: &'static str,
    pub key: String,
    pub people: Shown,
}

/// A metric for a period, as one person is shown it.
#[derive(Clone, Debug)]
pub struct Figure {
    pub key: MetricKey,
    pub version: u32,
    pub standing: Standing,
    pub audience: Audience,
    pub period: Period,
    pub reading: Reading,
    pub lineage: Lineage,
}

/// A metric cut by the branch of the people it counts.
#[derive(Clone, Debug)]
pub struct BranchFigure {
    pub key: MetricKey,
    pub version: u32,
    pub standing: Standing,
    pub audience: Audience,
    pub period: Period,
    /// By branch; `Tanpa cabang` for those without one.
    pub groups: Vec<BranchReading>,
    pub lineage: Lineage,
}

/// What one branch came to: its people, and the figure unless they are too few to say it of.
#[derive(Clone, Debug, PartialEq)]
pub struct BranchReading {
    pub branch_id: Option<i64>,
    pub branch: String,
    pub people: Shown,
    pub reading: Option<Reading>,
}

const NO_BRANCH: &str = "Tanpa cabang";

/// A department of the people a figure counts, and what it came to there.
#[derive(Clone, Debug, PartialEq)]
pub struct DepartmentReading {
    pub department: String,
    pub people: Shown,
    pub reading: Option<Reading>,
}

const NO_DEPARTMENT: &str = "Tanpa departemen";

/// What a metric is worked out from: the person's view, how far it stands certified, and the rows.
struct Prepared {
    one: &'static MetricDefinition,
    standing: Standing,
    audience: Audience,
    read: Arc<Dataset>,
    threshold: u8,
}

/// One person's reading of the metrics: the view they have, how few people a group may have, and the
/// datasets already read for it. Ask for the view once and read many metrics and months through it;
/// what is read twice for the same days is read once.
pub struct Reader {
    scope: TenantScope,
    audience: Audience,
    people: Seen,
    branches: Vec<u64>,
    threshold: u8,
    memo: HashMap<(&'static str, Period), Arc<Dataset>>,
}

impl Reader {
    /// Refused when the person may not look at analytics at all.
    pub async fn of(
        ports: &impl Ports,
        tenant: &Tenant,
        user: &User,
    ) -> laravel::Result<Result<Self, AnalyticsRefusal>> {
        let scope = TenantScope::of(tenant);
        let scoped = match derive_audience::run(ports, tenant, user).await? {
            Ok(scoped) => scoped,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let threshold = ports.settings().get(scope).await?.privacy_threshold;

        Ok(Ok(Self {
            scope,
            audience: scoped.audience,
            people: scoped.people,
            branches: scoped.branches,
            threshold,
            memo: HashMap::new(),
        }))
    }

    pub const fn audience(&self) -> Audience {
        self.audience
    }

    pub const fn threshold(&self) -> u8 {
        self.threshold
    }

    /// Who this reading reaches, in a few characters that differ when the people differ: what is kept
    /// of a reading is kept under it, and never served to a view that reaches other people.
    pub fn view_key(&self) -> String {
        let name = serde_json::to_value(self.audience)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_default();
        match narrowed(self.people.clone()) {
            None => format!("{name}:all"),
            Some(people) => {
                let mut ids: Vec<u64> = people.iter().copied().collect();
                ids.sort_unstable();
                let mut hasher = DefaultHasher::new();
                ids.hash(&mut hasher);

                format!("{name}:{}:{:016x}", ids.len(), hasher.finish())
            }
        }
    }

    /// The definition of a metric and how the tenant has it certified, when this view may be shown it:
    /// refused when the metric is narrower than the view, and when money or the law is not certified.
    pub async fn admit(
        &self,
        ports: &impl Ports,
        key: MetricKey,
    ) -> laravel::Result<Result<(&'static MetricDefinition, Standing), AnalyticsRefusal>> {
        let one = definition(key);
        if !self.audience.reaches(one.floor) {
            return Ok(Err(AnalyticsRefusal::BeyondScope));
        }
        let kept = ports.certifications().find(self.scope, key).await?;
        let standing = standing(one, kept.as_ref());
        if standing == Standing::Hidden {
            return Ok(Err(AnalyticsRefusal::NotCertified));
        }

        Ok(Ok((one, standing)))
    }

    async fn rows(
        &mut self,
        ports: &impl Ports,
        spec: &DatasetSpec,
        period: Period,
    ) -> laravel::Result<Result<Arc<Dataset>, AnalyticsRefusal>> {
        if let Some(read) = self.memo.get(&(spec.key, period)) {
            return Ok(Ok(read.clone()));
        }
        let scoped = Scoped {
            audience: self.audience,
            people: self.people.clone(),
            branches: self.branches.clone(),
        };
        let read = match read_dataset::read(ports, self.scope, scoped, spec, &FeedQuery::new(period)).await? {
            Ok(read) => Arc::new(read),
            Err(refusal) => return Ok(Err(refusal)),
        };
        self.memo.insert((spec.key, period), read.clone());

        Ok(Ok(read))
    }

    /// Refused when the person may not look, when the metric is narrower than their view, when money or
    /// the law has not been certified, or when its dataset is not published yet.
    async fn prepare(
        &mut self,
        ports: &impl Ports,
        key: MetricKey,
        period: Period,
    ) -> laravel::Result<Result<Prepared, AnalyticsRefusal>> {
        let (one, standing) = match self.admit(ports, key).await? {
            Ok(admitted) => admitted,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let Some(spec) = dataset(one.dataset) else {
            return Ok(Err(AnalyticsRefusal::NotComputable));
        };
        let read = match self.rows(ports, spec, period).await? {
            Ok(read) => read,
            Err(refusal) => return Ok(Err(refusal)),
        };

        Ok(Ok(Prepared {
            one,
            standing,
            audience: self.audience,
            read,
            threshold: self.threshold,
        }))
    }

    /// The figure of a metric for a period, within the view of this reader.
    pub async fn figure(
        &mut self,
        ports: &impl Ports,
        key: MetricKey,
        period: Period,
    ) -> laravel::Result<Result<Figure, AnalyticsRefusal>> {
        let prepared = match self.prepare(ports, key, period).await? {
            Ok(prepared) => prepared,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let reading = match compute(prepared.one, &prepared.read.rows, period, prepared.threshold) {
            Ok(reading) => reading,
            Err(refusal) => return Ok(Err(refusal)),
        };

        Ok(Ok(Figure {
            key,
            version: prepared.one.version,
            standing: prepared.standing,
            audience: prepared.audience,
            period,
            reading,
            lineage: lineage_of(&prepared, period),
        }))
    }

    /// The same figure, one for each branch among the people this reader may see.
    pub async fn by_branch(
        &mut self,
        ports: &impl Ports,
        key: MetricKey,
        period: Period,
    ) -> laravel::Result<Result<BranchFigure, AnalyticsRefusal>> {
        let prepared = match self.prepare(ports, key, period).await? {
            Ok(prepared) => prepared,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let groups = match by_branch(prepared.one, &prepared.read.rows, period, prepared.threshold) {
            Ok(groups) => groups,
            Err(refusal) => return Ok(Err(refusal)),
        };

        Ok(Ok(BranchFigure {
            key,
            version: prepared.one.version,
            standing: prepared.standing,
            audience: prepared.audience,
            period,
            groups,
            lineage: lineage_of(&prepared, period),
        }))
    }

    /// The same figure, one for each department among the people this reader may see.
    pub async fn by_department(
        &mut self,
        ports: &impl Ports,
        key: MetricKey,
        period: Period,
    ) -> laravel::Result<Result<Vec<DepartmentReading>, AnalyticsRefusal>> {
        let prepared = match self.prepare(ports, key, period).await? {
            Ok(prepared) => prepared,
            Err(refusal) => return Ok(Err(refusal)),
        };

        Ok(by_department(
            prepared.one,
            &prepared.read.rows,
            period,
            prepared.threshold,
        ))
    }
}

fn lineage_of(prepared: &Prepared, period: Period) -> Lineage {
    Lineage {
        metric_versions: vec![(prepared.one.key, prepared.one.version)],
        snapshot: snapshot_of(prepared.one, &prepared.read.rows, period),
        ..prepared.read.lineage.clone()
    }
}

/// The figure of a metric for a period, within the view of the person asking. Refused when they may
/// not look, when the metric is narrower than their view, when money or the law has not been
/// certified, or when its dataset is not published yet.
pub async fn run(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    key: MetricKey,
    period: Period,
) -> laravel::Result<Result<Figure, AnalyticsRefusal>> {
    match Reader::of(ports, tenant, user).await? {
        Ok(mut reader) => reader.figure(ports, key, period).await,
        Err(refusal) => Ok(Err(refusal)),
    }
}

/// The same figure, one for each branch among the people the person may see. A branch of fewer people
/// than the tenant's threshold is named and counted as "fewer than", and has no figure: a rate of two
/// people is the rate of each of them.
pub async fn run_by_branch(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    key: MetricKey,
    period: Period,
) -> laravel::Result<Result<BranchFigure, AnalyticsRefusal>> {
    match Reader::of(ports, tenant, user).await? {
        Ok(mut reader) => reader.by_branch(ports, key, period).await,
        Err(refusal) => Ok(Err(refusal)),
    }
}

/// The metric of each branch's rows, by the branch a row says it is of. Only a dataset that says so can be cut.
pub fn by_branch(
    one: &MetricDefinition,
    rows: &[Row],
    period: Period,
    threshold: u8,
) -> Result<Vec<BranchReading>, AnalyticsRefusal> {
    if !dataset(one.dataset).is_some_and(|spec| spec.field("branch_id").is_some() && spec.field("branch").is_some()) {
        return Err(AnalyticsRefusal::NotComputable);
    }
    let mut branches: BTreeMap<(Option<i64>, String), Vec<Row>> = BTreeMap::new();
    for row in rows {
        let id = row.int("branch_id");
        let name = match (row.text("branch"), id) {
            (Some(name), _) => name.to_owned(),
            (None, Some(id)) => format!("Cabang {id}"),
            (None, None) => NO_BRANCH.to_owned(),
        };
        branches.entry((id, name)).or_default().push(row.clone());
    }

    branches
        .into_iter()
        .map(|((branch_id, branch), rows)| {
            let (people, reading) = group_reading(one, &rows, period, threshold)?;

            Ok(BranchReading {
                branch_id,
                branch,
                people,
                reading,
            })
        })
        .collect()
}

/// The metric of each department's rows, by the department a row says it is of. Only a dataset whose
/// rows are of people and say so can be cut, and a department of too few people has no figure.
pub fn by_department(
    one: &MetricDefinition,
    rows: &[Row],
    period: Period,
    threshold: u8,
) -> Result<Vec<DepartmentReading>, AnalyticsRefusal> {
    if !dataset(one.dataset)
        .is_some_and(|spec| spec.field("department").is_some() && spec.field("employee_id").is_some())
    {
        return Err(AnalyticsRefusal::NotComputable);
    }
    let mut departments: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    for row in rows {
        let name = row
            .text("department")
            .map_or_else(|| NO_DEPARTMENT.to_owned(), str::to_owned);
        departments.entry(name).or_default().push(row.clone());
    }

    departments
        .into_iter()
        .map(|(department, rows)| {
            let (people, reading) = group_reading(one, &rows, period, threshold)?;

            Ok(DepartmentReading {
                department,
                people,
                reading,
            })
        })
        .collect()
}

/// The people of a group, and the figure of its rows unless they are too few to say it of.
fn group_reading(
    one: &MetricDefinition,
    rows: &[Row],
    period: Period,
    threshold: u8,
) -> Result<(Shown, Option<Reading>), AnalyticsRefusal> {
    let people = rows
        .iter()
        .filter_map(|row| row.int("employee_id"))
        .collect::<HashSet<_>>()
        .len() as u64;
    let reading = if is_small(people, threshold) {
        None
    } else {
        Some(compute(one, rows, period, threshold)?)
    };

    Ok((shown(people, threshold), reading))
}

/// The reading of a metric over the rows of its dataset. `threshold` is the fewest people a group may
/// have and still be shown where it could single someone out.
pub fn compute(
    one: &MetricDefinition,
    rows: &[Row],
    period: Period,
    threshold: u8,
) -> Result<Reading, AnalyticsRefusal> {
    match one.dataset {
        "employees.roster" => roster(one.key, rows, period, threshold),
        "attendance.monthly" => attendance(one.key, rows),
        "leave.requests" | "leave.balances" => leave(one.key, rows, period),
        "overtime.monthly" => overtime(one.key, rows),
        "payroll.period_figures" => payroll_periods(one.key, rows, period),
        "payroll.person_figures" => payroll_people(one.key, rows, period),
        "ats.pipeline" => recruitment(one.key, rows, period, threshold),
        "performance.goal_progress" => performance(one.key, rows, threshold, ("achieved", "goals"), true),
        "performance.review_progress" => performance(one.key, rows, threshold, ("sent", "assigned"), false),
        "lms.enrollments" => learning(one.key, rows, period),
        _ => Err(AnalyticsRefusal::NotComputable),
    }
}

fn roster(key: MetricKey, rows: &[Row], period: Period, threshold: u8) -> Result<Reading, AnalyticsRefusal> {
    let people: Vec<Worker<'_>> = rows.iter().map(Worker).collect();

    match key {
        MetricKey::Headcount => Ok(Reading::Count(count(&people, |one| one.employed_on(period.to)))),
        MetricKey::Joiners => Ok(Reading::Count(count(&people, |one| within(one.joined(), period)))),
        MetricKey::Leavers => Ok(Reading::Count(count(&people, |one| one.left_within(period)))),
        MetricKey::TurnoverRate => Ok(Reading::Rate(turnover(&people, period, |_| true))),
        // The split says why someone left, so it is not given for so few that it says it of a person.
        MetricKey::TurnoverVoluntaryRate => Ok(split(&people, period, threshold, "resigned")),
        MetricKey::TurnoverInvoluntaryRate => Ok(split(&people, period, threshold, "terminated")),
        MetricKey::WorkforceDemographics => Ok(demographics(&people, period, threshold)),
        _ => Err(AnalyticsRefusal::NotComputable),
    }
}

/// What a field of every row adds up to.
fn total(rows: &[Row], field: &str) -> i64 {
    rows.iter().filter_map(|row| row.int(field)).sum()
}

/// `part` of `whole` as a percentage to one decimal; nothing when there is no whole.
fn percent(part: i64, whole: i64) -> f64 {
    if whole > 0 {
        (part as f64 * 1000.0 / whole as f64).round() / 10.0
    } else {
        0.0
    }
}

/// Late of those who came, and absent of the shifts that were due: the attendance report's own sums.
fn attendance(key: MetricKey, rows: &[Row]) -> Result<Reading, AnalyticsRefusal> {
    match key {
        MetricKey::LateRate => Ok(Reading::Rate(percent(
            total(rows, "late_days"),
            total(rows, "present_days"),
        ))),
        MetricKey::AbsenceRate => Ok(Reading::Rate(percent(
            total(rows, "absent_days"),
            total(rows, "scheduled_days"),
        ))),
        _ => Err(AnalyticsRefusal::NotComputable),
    }
}

/// Leave taken is the leave approved that starts in the period, as the leave report counts it by the
/// day it starts. The balance is what the dataset was read as of: the last day of the period.
fn leave(key: MetricKey, rows: &[Row], period: Period) -> Result<Reading, AnalyticsRefusal> {
    match key {
        MetricKey::LeaveDaysTaken => {
            let halves: i64 = rows
                .iter()
                .filter(|row| row.text("status") == Some("approved") && within(row.date("starts_on"), period))
                .filter_map(|row| row.int("days_halves"))
                .sum();

            Ok(Reading::Days(halves as f64 / 2.0))
        }
        MetricKey::LeaveBalanceDays => Ok(Reading::Days(total(rows, "balance_halves") as f64 / 2.0)),
        _ => Err(AnalyticsRefusal::NotComputable),
    }
}

/// Hours at work that approved overtime asked for. What it costs is not here: overtime knows no pay.
fn overtime(key: MetricKey, rows: &[Row]) -> Result<Reading, AnalyticsRefusal> {
    match key {
        MetricKey::OvertimeHours => Ok(Reading::Hours(
            (total(rows, "minutes") as f64 / 60.0 * 100.0).round() / 100.0,
        )),
        _ => Err(AnalyticsRefusal::NotComputable),
    }
}

/// The periods locked, and how much each came to. A period belongs to the month its window ends in.
fn payroll_periods(key: MetricKey, rows: &[Row], period: Period) -> Result<Reading, AnalyticsRefusal> {
    match key {
        MetricKey::PayrollGrossTotal => Ok(Reading::Money(
            rows.iter()
                .filter(|row| within(row.date("ends_on"), period))
                .filter_map(|row| row.money("gross"))
                .sum(),
        )),
        MetricKey::PayrollVariance => Ok(Reading::Variance(variance(rows, period))),
        _ => Err(AnalyticsRefusal::NotComputable),
    }
}

/// The overtime the locked periods of the month paid, as their snapshots have it.
fn payroll_people(key: MetricKey, rows: &[Row], period: Period) -> Result<Reading, AnalyticsRefusal> {
    match key {
        MetricKey::OvertimeCost => Ok(Reading::Money(
            rows.iter()
                .filter(|row| within(row.date("ends_on"), period))
                .filter_map(|row| row.money("overtime"))
                .sum(),
        )),
        _ => Err(AnalyticsRefusal::NotComputable),
    }
}

/// The latest period that ends in the period, and the one locked just before it.
fn latest_two(rows: &[Row], period: Period) -> (Option<&Row>, Option<&Row>) {
    let mut ordered: Vec<&Row> = rows.iter().collect();
    ordered.sort_by_key(|row| (row.date("ends_on"), row.text("period").map(str::to_owned)));
    let Some(at) = ordered.iter().rposition(|row| within(row.date("ends_on"), period)) else {
        return (None, None);
    };

    (Some(ordered[at]), at.checked_sub(1).map(|before| ordered[before]))
}

fn variance(rows: &[Row], period: Period) -> Option<Variance> {
    let (now, before) = latest_two(rows, period);
    let now = now?;
    let gross = now.money("gross")?;
    let previous_gross = before.and_then(|row| row.money("gross"));
    let change = previous_gross.map(|previous| gross - previous);

    Some(Variance {
        period: now.text("period")?.to_owned(),
        previous_period: before.and_then(|row| row.text("period")).map(str::to_owned),
        gross,
        previous_gross,
        change,
        percent: change
            .zip(previous_gross)
            .filter(|(_, previous)| *previous != 0)
            .map(|(change, previous)| (change as f64 * 1000.0 / previous as f64).round() / 10.0),
    })
}

/// The locked periods a money figure rests on, each with its version and snapshot, so that two figures
/// that differ can be traced to the period that was opened again.
fn snapshot_of(one: &MetricDefinition, rows: &[Row], period: Period) -> Option<String> {
    let used: Vec<&Row> = match one.key {
        MetricKey::PayrollVariance => {
            let (now, before) = latest_two(rows, period);
            [now, before].into_iter().flatten().collect()
        }
        MetricKey::PayrollGrossTotal | MetricKey::OvertimeCost => {
            rows.iter().filter(|row| within(row.date("ends_on"), period)).collect()
        }
        _ => return None,
    };
    let kept: BTreeSet<(String, i64, i64)> = used
        .into_iter()
        .filter_map(|row| {
            Some((
                row.text("period")?.to_owned(),
                row.int("version")?,
                row.int("snapshot_id")?,
            ))
        })
        .collect();

    (!kept.is_empty()).then(|| {
        kept.into_iter()
            .map(|(period, version, snapshot)| format!("{period} v{version} #{snapshot}"))
            .collect::<Vec<_>>()
            .join(", ")
    })
}

/// A whole number of days between two days, never below nothing.
fn days_between(from: Date, to: Date) -> u32 {
    u32::try_from((to - from).get_days()).unwrap_or(0)
}

/// Each application once, whichever of its stages the row is of.
fn applications(rows: &[Row]) -> Vec<&Row> {
    let mut seen = HashSet::new();

    rows.iter()
        .filter(|row| row.int("application_id").is_some_and(|id| seen.insert(id)))
        .collect()
}

fn recruitment(key: MetricKey, rows: &[Row], period: Period, threshold: u8) -> Result<Reading, AnalyticsRefusal> {
    let each = applications(rows);

    match key {
        MetricKey::TimeToHire => {
            let days: Vec<u64> = each
                .iter()
                .filter(|row| within(row.date("hired_on"), period))
                .filter_map(|row| Some(u64::from(days_between(row.date("opened_on")?, row.date("hired_on")?))))
                .collect();
            let count = days.len() as u64;

            Ok(Reading::Elapsed(
                (days.iter().sum::<u64>() + count / 2)
                    .checked_div(count)
                    .and_then(|average| u32::try_from(average).ok()),
            ))
        }
        // Those who answered, and those whose offer ran out: the report counts them against it.
        MetricKey::OfferAcceptanceRate => {
            let sent = |status: &str| {
                each.iter()
                    .filter(|row| within(row.date("offer_sent_on"), period) && row.text("offer_status") == Some(status))
                    .count() as i64
            };
            let accepted = sent("accepted");

            Ok(Reading::Rate(percent(
                accepted,
                accepted + sent("declined") + sent("expired") + sent("no_response"),
            )))
        }
        MetricKey::FunnelConversion => Ok(Reading::Funnel(funnel(rows, period, threshold))),
        _ => Err(AnalyticsRefusal::NotComputable),
    }
}

/// The stages that applications made in the period stood on, by the name in lower case, in the order
/// they come in the pipeline. A stage that too few applications reached is not counted or rated.
fn funnel(rows: &[Row], period: Period, threshold: u8) -> Vec<FunnelStage> {
    let entered: HashSet<i64> = rows
        .iter()
        .filter(|row| within(row.date("applied_on"), period))
        .filter_map(|row| row.int("application_id"))
        .collect();
    let mut stages: HashMap<String, (i64, String, HashSet<i64>)> = HashMap::new();
    for row in rows.iter().filter(|row| within(row.date("applied_on"), period)) {
        let (Some(name), Some(application)) = (row.text("stage"), row.int("application_id")) else {
            continue;
        };
        let position = row.int("stage_position").unwrap_or(i64::MAX);
        let (at, _, reached) = stages
            .entry(name.to_lowercase())
            .or_insert_with(|| (position, name.to_owned(), HashSet::new()));
        *at = (*at).min(position);
        reached.insert(application);
    }
    let mut ordered: Vec<(i64, String, HashSet<i64>)> = stages.into_values().collect();
    ordered.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));

    ordered
        .into_iter()
        .map(|(_, name, reached)| {
            let count = reached.len() as u64;

            FunnelStage {
                name,
                reached: shown(count, threshold),
                rate: (!is_small(count, threshold)).then(|| percent(count as i64, entered.len() as i64)),
            }
        })
        .collect()
}

/// How far goals and reviews got. It is said of few people only when it is not of one, for a rate of
/// two people is the rate of each of them.
fn performance(
    key: MetricKey,
    rows: &[Row],
    threshold: u8,
    (done, asked): (&str, &str),
    approved_only: bool,
) -> Result<Reading, AnalyticsRefusal> {
    if !matches!(key, MetricKey::GoalCompletion | MetricKey::ReviewCompletion) {
        return Err(AnalyticsRefusal::NotComputable);
    }
    let counted: Vec<&Row> = rows
        .iter()
        .filter(|row| !approved_only || row.text("plan_status") == Some("approved"))
        .filter(|row| row.int(asked).is_some_and(|number| number > 0))
        .collect();
    let people = counted
        .iter()
        .filter_map(|row| row.int("employee_id"))
        .collect::<HashSet<_>>()
        .len() as u64;
    if is_small(people, threshold) {
        return Ok(Reading::Hidden { below: threshold });
    }

    Ok(Reading::Rate(percent(
        counted.iter().filter_map(|row| row.int(done)).sum(),
        counted.iter().filter_map(|row| row.int(asked)).sum(),
    )))
}

/// Courses finished of those that fell due or were finished in the period, among those who work here;
/// and the time studied in it, in hours.
fn learning(key: MetricKey, rows: &[Row], period: Period) -> Result<Reading, AnalyticsRefusal> {
    match key {
        MetricKey::CourseCompletionRate => {
            let counted: Vec<&Row> = rows
                .iter()
                .filter(|row| row.get("left") != Some(&Value::Bool(true)))
                .filter(|row| within(row.date("due_on"), period) || within(row.date("completed_on"), period))
                .collect();
            let finished = counted
                .iter()
                .filter(|row| row.date("completed_on").is_some_and(|day| day <= period.to))
                .count();

            Ok(Reading::Rate(percent(finished as i64, counted.len() as i64)))
        }
        MetricKey::LearningHours => Ok(Reading::Hours(
            (total(rows, "seconds") as f64 / 3600.0 * 100.0).round() / 100.0,
        )),
        _ => Err(AnalyticsRefusal::NotComputable),
    }
}

/// A person of the roster, as the formulas ask about them.
#[derive(Clone, Copy)]
struct Worker<'a>(&'a Row);

impl Worker<'_> {
    fn status(&self) -> &str {
        self.0.text("status").unwrap_or_default()
    }

    fn joined(&self) -> Option<Date> {
        self.0.date("joined_on")
    }

    fn left(&self) -> Option<Date> {
        self.0.date("left_on")
    }

    fn has_left(&self) -> bool {
        matches!(self.status(), "resigned" | "terminated" | "removed")
    }

    /// At work on the day: started, and either still here or leaving on a later day. Someone gone with
    /// no day on record is at work on none, as the turnover report has it.
    fn employed_on(&self, day: Date) -> bool {
        self.joined().is_none_or(|joined| joined <= day)
            && (!self.has_left() || self.left().is_some_and(|left| left > day))
    }

    fn left_within(&self, period: Period) -> bool {
        self.has_left() && within(self.left(), period)
    }
}

fn within(day: Option<Date>, period: Period) -> bool {
    day.is_some_and(|day| period.from <= day && day <= period.to)
}

fn count(people: &[Worker<'_>], wanted: impl Fn(&Worker<'_>) -> bool) -> u64 {
    people.iter().filter(|one| wanted(one)).count() as u64
}

/// Those who left in the period and are `wanted`, as a percentage of the average of those at work the
/// day before it and its last day. The same sum as the turnover report.
fn turnover(people: &[Worker<'_>], period: Period, wanted: impl Fn(&Worker<'_>) -> bool) -> f64 {
    let Some(before) = period.from.checked_sub(1.day()).ok() else {
        return 0.0;
    };
    let small = |people: u64| u32::try_from(people).unwrap_or(u32::MAX);
    let left = small(count(people, |one| one.left_within(period) && wanted(one)));
    let average = f64::from(
        small(count(people, |one| one.employed_on(before))) + small(count(people, |one| one.employed_on(period.to))),
    ) / 2.0;

    if average > 0.0 {
        (f64::from(left) * 1000.0 / average).round() / 10.0
    } else {
        0.0
    }
}

fn split(people: &[Worker<'_>], period: Period, threshold: u8, status: &str) -> Reading {
    let leavers = count(people, |one| one.left_within(period));
    if is_small(leavers, threshold) {
        return Reading::Hidden { below: threshold };
    }

    Reading::Rate(turnover(people, period, |one| one.status() == status))
}

fn demographics(people: &[Worker<'_>], period: Period, threshold: u8) -> Reading {
    let at_work: Vec<&Worker<'_>> = people.iter().filter(|one| one.employed_on(period.to)).collect();
    let mut slices = Vec::new();
    let mut group = |dimension: &'static str, keys: &[&str], key_of: &dyn Fn(&Worker<'_>) -> &'static str| {
        for key in keys {
            let people = at_work.iter().filter(|one| key_of(one) == *key).count() as u64;
            slices.push(Slice {
                dimension,
                key: (*key).to_owned(),
                people: shown(people, threshold),
            });
        }
    };

    group("gender", &["female", "male", "unknown"], &|one| match one
        .0
        .text("gender")
        .map(str::trim)
        .map(str::to_lowercase)
        .as_deref()
    {
        Some("female") => "female",
        Some("male") => "male",
        _ => "unknown",
    });
    group(
        "age_group",
        &["under_25", "25_34", "35_44", "45_54", "55_plus", "unknown"],
        &|one| match one.0.int("age") {
            None => "unknown",
            Some(..25) => "under_25",
            Some(25..35) => "25_34",
            Some(35..45) => "35_44",
            Some(45..55) => "45_54",
            Some(_) => "55_plus",
        },
    );
    group(
        "tenure",
        &["under_1", "1_3", "3_5", "5_10", "10_plus", "unknown"],
        &|one| match one.0.int("tenure_months") {
            None => "unknown",
            Some(..12) => "under_1",
            Some(12..36) => "1_3",
            Some(36..60) => "3_5",
            Some(60..120) => "5_10",
            Some(_) => "10_plus",
        },
    );

    Reading::Breakdown(slices)
}
