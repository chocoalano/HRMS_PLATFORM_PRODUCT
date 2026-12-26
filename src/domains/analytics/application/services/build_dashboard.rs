//! The dashboard: a card for each metric of the reader's persona, made of the same rows and the same
//! formulas as a report, and the breakdown of one metric by branch and by department.
//!
//! A card is kept for five minutes under the tenant, the metric and what the reader's view reaches, so
//! that what one person was given is never given to a view that reaches other people or another tenant.

use laravel::cache;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::domains::analytics::application::ports::Ports;
use crate::domains::analytics::application::services::compute_metrics::{Reader, Reading};
use crate::domains::analytics::domain::dashboard::{
    Comparison, Persona, chosen, comparison_of, current_and_previous, earlier_than, metrics_of, month_so_far, months,
    offered, period_read,
};
use crate::domains::analytics::domain::dataset::Period;
use crate::domains::analytics::domain::metrics::{MetricDefinition, MetricKey, definition};
use crate::domains::analytics::domain::privacy::Shown;
use crate::domains::analytics::domain::{AnalyticsRefusal, Audience, Standing};
use crate::shared::auth::User;
use crate::shared::tenancy::{self, Tenant};

/// How long a card is kept.
const KEPT_MINUTES: i64 = 5;

/// What a number is a number of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    People,
    Percent,
    Hours,
    Days,
    Rupiah,
}

/// One bar of a breakdown: a group, how many it holds (or that they are too few to say), and for a
/// funnel the share of those who came in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bar {
    pub group: String,
    pub key: String,
    pub value: Option<f64>,
    /// Set instead of `value` when fewer than this many people are in the group.
    pub below: Option<u8>,
    pub rate: Option<f64>,
}

/// What a reading says, in a shape a page can draw.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Measure {
    Number {
        value: f64,
        unit: Unit,
    },
    /// Nothing to say yet: no period was locked, nobody to average.
    Empty,
    /// Too few people stand behind it.
    Hidden {
        below: u8,
    },
    Bars {
        bars: Vec<Bar>,
    },
    Variance {
        period: String,
        previous_period: Option<String>,
        gross: f64,
        previous_gross: Option<f64>,
        change: Option<f64>,
        percent: Option<f64>,
    },
}

impl Measure {
    pub fn of(reading: &Reading) -> Self {
        let number = |value: f64, unit| Self::Number { value, unit };

        match reading {
            Reading::Count(people) => number(*people as f64, Unit::People),
            Reading::Rate(rate) => number(*rate, Unit::Percent),
            Reading::Hours(hours) => number(*hours, Unit::Hours),
            Reading::Days(days) => number(*days, Unit::Days),
            Reading::Money(rupiah) => number(*rupiah as f64, Unit::Rupiah),
            Reading::Elapsed(Some(days)) => number(f64::from(*days), Unit::Days),
            Reading::Elapsed(None) | Reading::Variance(None) => Self::Empty,
            Reading::Hidden { below } => Self::Hidden { below: *below },
            Reading::Variance(Some(variance)) => Self::Variance {
                period: variance.period.clone(),
                previous_period: variance.previous_period.clone(),
                gross: variance.gross as f64,
                previous_gross: variance.previous_gross.map(|gross| gross as f64),
                change: variance.change.map(|change| change as f64),
                percent: variance.percent,
            },
            Reading::Breakdown(slices) => Self::Bars {
                bars: slices
                    .iter()
                    .map(|slice| Bar {
                        group: slice.dimension.to_owned(),
                        key: slice.key.clone(),
                        value: slice.people.exact().map(|people| people as f64),
                        below: below(slice.people),
                        rate: None,
                    })
                    .collect(),
            },
            Reading::Funnel(stages) => Self::Bars {
                bars: stages
                    .iter()
                    .map(|stage| Bar {
                        group: "funnel".to_owned(),
                        key: stage.name.clone(),
                        value: stage.reached.exact().map(|people| people as f64),
                        below: below(stage.reached),
                        rate: stage.rate,
                    })
                    .collect(),
            },
        }
    }

    /// The one number a trend and a comparison are made of.
    pub fn headline(&self) -> Option<f64> {
        match self {
            Self::Number { value, .. } => Some(*value),
            Self::Variance { change, .. } => *change,
            Self::Empty | Self::Hidden { .. } | Self::Bars { .. } => None,
        }
    }
}

const fn below(people: Shown) -> Option<u8> {
    match people {
        Shown::Below(threshold) => Some(threshold),
        Shown::Exact(_) => None,
    }
}

/// The days a figure was read over.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub from: String,
    pub to: String,
}

impl Span {
    fn of(period: Period) -> Self {
        Self {
            from: period.from.to_string(),
            to: period.to.to_string(),
        }
    }
}

/// One month of the trend; no value when that month could not be said.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub month: String,
    pub value: Option<f64>,
}

/// What the figure is made of, so that two figures that differ can be traced to why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub dataset: String,
    pub rows: usize,
    pub snapshot: Option<String>,
}

/// How far the number moved from what it is set against: the same days of the month before, or all of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub amount: f64,
    /// Of the earlier number; none when that was nothing.
    pub percent: Option<f64>,
}

/// The days before, what they came to, and what they were chosen against.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Earlier {
    pub period: Span,
    pub value: Measure,
    pub basis: Comparison,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Readout {
    pub period: Span,
    pub value: Measure,
    pub earlier: Option<Earlier>,
    pub change: Option<Change>,
    pub trend: Vec<Point>,
    pub as_of: String,
    pub source: Source,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Ready,
    /// This metric broke; the others do not.
    Failed,
}

/// A metric as the dashboard draws it. No technical id, no person.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub metric: String,
    pub name: String,
    pub version: u32,
    pub class: String,
    /// Certified at the version in force; otherwise it is shown with the label "Belum tersertifikasi".
    pub certified: bool,
    pub state: State,
    pub figure: Option<Readout>,
}

impl Card {
    fn failed(one: &MetricDefinition, standing: Standing) -> Self {
        Self::of(one, standing, None)
    }

    fn of(one: &MetricDefinition, standing: Standing, figure: Option<Readout>) -> Self {
        Self {
            metric: one.key.as_str().to_owned(),
            name: one.name.to_owned(),
            version: one.version,
            class: one.class.as_str().to_owned(),
            certified: standing == Standing::Official,
            state: if figure.is_some() { State::Ready } else { State::Failed },
            figure,
        }
    }
}

/// Who the dashboard is for, and over which days.
#[derive(Clone, Debug)]
pub struct Board {
    pub persona: Option<Persona>,
    pub offered: Vec<Persona>,
    pub audience: Audience,
    pub period: Period,
}

/// Which persona the person's view calls for, and the days the cards cover. `works_with_people` is
/// whether they hold the records of people (a platform permission the caller looked up).
pub async fn board(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    works_with_people: bool,
    asked: Option<Persona>,
) -> laravel::Result<Result<Board, AnalyticsRefusal>> {
    let reader = match Reader::of(ports, tenant, user).await? {
        Ok(reader) => reader,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let offered = offered(reader.audience(), works_with_people);
    let (period, _) = current_and_previous(tenancy::today());

    Ok(Ok(Board {
        persona: chosen(&offered, asked),
        offered,
        audience: reader.audience(),
        period,
    }))
}

/// The cards of a persona, in order. A metric the view does not reach, or that money or the law has
/// not certified, has no card; one that breaks is a card that says so.
pub async fn cards(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    persona: Persona,
) -> laravel::Result<Result<Vec<Card>, AnalyticsRefusal>> {
    let mut reader = match Reader::of(ports, tenant, user).await? {
        Ok(reader) => reader,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let today = tenancy::today();
    let mut cards = Vec::new();
    for key in metrics_of(persona) {
        if let Ok(card) = card(ports, tenant, &mut reader, *key, today).await? {
            cards.push(card);
        }
    }

    Ok(Ok(cards))
}

/// One metric of one view: from the cache when it was made in the last five minutes for the same
/// tenant, metric, certification, threshold, view and day; otherwise made now.
async fn card(
    ports: &impl Ports,
    tenant: &Tenant,
    reader: &mut Reader,
    key: MetricKey,
    today: Date,
) -> laravel::Result<Result<Card, AnalyticsRefusal>> {
    let (one, standing) = match reader.admit(ports, key).await? {
        Ok(admitted) => admitted,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let kept = cache_key(
        &tenant.sso_tenant_id,
        one,
        standing,
        reader.threshold(),
        &reader.view_key(),
        today,
    );
    if let Ok(Some(card)) = cache::get::<Card>(&kept).await {
        return Ok(Ok(card));
    }

    let figure = match figure(ports, reader, one, today).await {
        Ok(Ok(figure)) => figure,
        Ok(Err(refusal)) => {
            tracing::warn!(
                metric = one.key.as_str(),
                "a card could not be made: {}",
                refusal.message()
            );

            return Ok(Ok(Card::failed(one, standing)));
        }
        Err(error) => {
            tracing::error!(metric = one.key.as_str(), "a card broke: {error}");

            return Ok(Ok(Card::failed(one, standing)));
        }
    };
    let card = Card::of(one, standing, Some(figure));
    if let Err(error) = cache::put(&kept, &card, KEPT_MINUTES.minutes()).await {
        tracing::warn!("a card was not kept: {error}");
    }

    Ok(Ok(card))
}

/// What a card is kept under. The tenant, the metric and its version, how it stands, how few people a
/// group may have, who the view reaches, and the day: change any of them and what was kept is not read.
pub fn cache_key(
    tenant: &str,
    one: &MetricDefinition,
    standing: Standing,
    threshold: u8,
    view: &str,
    today: Date,
) -> String {
    let standing = match standing {
        Standing::Official => "official",
        Standing::Unofficial => "unofficial",
        Standing::Hidden => "hidden",
    };

    format!(
        "analytics:dashboard:{}:{}:v{}:{standing}:t{threshold}:{view}:{today}",
        tenant,
        one.key.as_str(),
        one.version,
    )
}

/// The figure of the month so far, what it is set against (the same days of the month before, or all of
/// it, by the metric), and the twelve months of trend.
/// The month before and a month of the trend that cannot be read are left out, not the figure.
async fn figure(
    ports: &impl Ports,
    reader: &mut Reader,
    one: &MetricDefinition,
    today: Date,
) -> laravel::Result<Result<Readout, AnalyticsRefusal>> {
    let period = period_read(one.key, today);
    let so_far = month_so_far(one.key, today);
    let basis = comparison_of(one.key);
    let earlier = earlier_than(period, basis);
    let now = match reader.figure(ports, one.key, period).await? {
        Ok(now) => now,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let value = Measure::of(&now.reading);
    let before = reader
        .figure(ports, one.key, earlier)
        .await
        .ok()
        .and_then(Result::ok)
        .map(|figure| Earlier {
            period: Span::of(earlier),
            value: Measure::of(&figure.reading),
            basis,
        });
    let mut trend = Vec::new();
    for month in months(today) {
        // This month is the figure of the card, when any day of it is read; before then it has none, and the
        // month before is its own point.
        let point = if month.period.from == today.first_of_month() {
            so_far.and_then(|_| value.headline())
        } else if month.period == period {
            value.headline()
        } else {
            reader
                .figure(ports, one.key, month.period)
                .await
                .ok()
                .and_then(Result::ok)
                .and_then(|figure| Measure::of(&figure.reading).headline())
        };
        trend.push(Point {
            month: month.label(),
            value: point,
        });
    }

    Ok(Ok(Readout {
        change: change(&value, before.as_ref()),
        period: Span::of(period),
        value,
        earlier: before,
        trend,
        as_of: now.lineage.as_of.to_string(),
        source: Source {
            dataset: now.lineage.dataset.to_owned(),
            rows: now.lineage.rows,
            snapshot: now.lineage.snapshot,
        },
    }))
}

fn change(now: &Measure, earlier: Option<&Earlier>) -> Option<Change> {
    let (now, before) = (now.headline()?, earlier?.value.headline()?);
    let amount = ((now - before) * 100.0).round() / 100.0;

    Some(Change {
        amount,
        percent: (before != 0.0).then(|| (amount / before * 1000.0).round() / 10.0),
    })
}

/// A group of the people a metric counts: its name and how many they are, which is `<N` for too few,
/// and the figure unless they are too few to say it of.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Group {
    pub label: String,
    pub people: Shown,
    pub value: Option<Measure>,
}

/// One metric opened up: the card, what the catalog says of it, and its groups.
#[derive(Clone, Debug)]
pub struct Detail {
    pub card: Card,
    pub definition: &'static MetricDefinition,
    pub branches: Option<Vec<Group>>,
    pub departments: Option<Vec<Group>>,
}

/// The definition of a metric when this person may be shown it, and the reason they may not otherwise.
pub async fn opens(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    key: MetricKey,
) -> laravel::Result<Result<&'static MetricDefinition, AnalyticsRefusal>> {
    let reader = match Reader::of(ports, tenant, user).await? {
        Ok(reader) => reader,
        Err(refusal) => return Ok(Err(refusal)),
    };

    Ok(reader.admit(ports, key).await?.map(|(one, _)| one))
}

/// The card of one metric and its breakdown by branch and by department, for the month so far. Refused
/// as the card is: not for someone who may not look, not beyond their view, not before money or the
/// law is certified.
pub async fn detail(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    key: MetricKey,
) -> laravel::Result<Result<Detail, AnalyticsRefusal>> {
    let mut reader = match Reader::of(ports, tenant, user).await? {
        Ok(reader) => reader,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let today = tenancy::today();
    let card = match card(ports, tenant, &mut reader, key, today).await? {
        Ok(card) => card,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let period = period_read(key, today);
    let branches = match reader.by_branch(ports, key, period).await? {
        Ok(cut) => {
            let mut unnamed = 0;

            Some(
                cut.groups
                    .into_iter()
                    .map(|group| {
                        // A branch with no name of its own is numbered here, never by the number the database gave it.
                        let named = group.branch_id.is_none_or(|id| group.branch != format!("Cabang {id}"));
                        let label = if named {
                            group.branch
                        } else {
                            unnamed += 1;
                            format!("Cabang {unnamed}")
                        };

                        group_of(label, group.people, group.reading)
                    })
                    .collect(),
            )
        }
        Err(_) => None,
    };
    let departments = match reader.by_department(ports, key, period).await? {
        Ok(cut) => Some(
            cut.into_iter()
                .map(|group| group_of(group.department, group.people, group.reading))
                .collect(),
        ),
        Err(_) => None,
    };

    Ok(Ok(Detail {
        card,
        definition: definition(key),
        branches,
        departments,
    }))
}

fn group_of(label: String, people: Shown, reading: Option<Reading>) -> Group {
    Group {
        label,
        people,
        value: reading.as_ref().map(Measure::of),
    }
}
