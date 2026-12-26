//! What the dashboard shows of each person: which persona their view calls for, which metrics are the
//! cards of each, and the months the cards are drawn over.

use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use super::audience::Audience;
use super::dataset::Period;
use super::metrics::MetricKey;

/// Who the dashboard is for. It is worked out from how far the reader's view reaches; what a person
/// types never says it, and no persona widens a view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Persona {
    Executive,
    Hr,
    Manager,
}

impl Persona {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Executive => "executive",
            Self::Hr => "hr",
            Self::Manager => "manager",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Self::Executive, Self::Hr, Self::Manager]
            .into_iter()
            .find(|persona| persona.as_str() == text)
    }
}

/// The personas a view is offered, the first of them its own. Someone who sees the company is an
/// executive, and an HR officer too when they work with the records of people; someone who sees a
/// department or a team is a manager; someone who sees only themselves has no figures to look at.
pub fn offered(audience: Audience, works_with_people: bool) -> Vec<Persona> {
    match audience {
        Audience::Company | Audience::Branches if works_with_people => vec![Persona::Hr, Persona::Executive],
        Audience::Company | Audience::Branches => vec![Persona::Executive],
        Audience::Department | Audience::Team => vec![Persona::Manager],
        Audience::Own => Vec::new(),
    }
}

/// The persona asked for when the view is offered it, the view's own otherwise.
pub fn chosen(offered: &[Persona], asked: Option<Persona>) -> Option<Persona> {
    asked
        .filter(|persona| offered.contains(persona))
        .or_else(|| offered.first().copied())
}

const EXECUTIVE: [MetricKey; 8] = [
    MetricKey::Headcount,
    MetricKey::TurnoverRate,
    MetricKey::LateRate,
    MetricKey::AbsenceRate,
    MetricKey::OvertimeHours,
    MetricKey::PayrollVariance,
    MetricKey::TimeToHire,
    MetricKey::OfferAcceptanceRate,
];

const HR: [MetricKey; 20] = [
    MetricKey::Headcount,
    MetricKey::Joiners,
    MetricKey::Leavers,
    MetricKey::TurnoverRate,
    MetricKey::WorkforceDemographics,
    MetricKey::LateRate,
    MetricKey::AbsenceRate,
    MetricKey::OvertimeHours,
    MetricKey::LeaveDaysTaken,
    MetricKey::LeaveBalanceDays,
    MetricKey::PayrollVariance,
    MetricKey::GoalCompletion,
    MetricKey::ReviewCompletion,
    MetricKey::CourseCompletionRate,
    MetricKey::LearningHours,
    MetricKey::TimeToHire,
    MetricKey::OfferAcceptanceRate,
    MetricKey::FunnelConversion,
    MetricKey::OvertimeCost,
    MetricKey::PayrollGrossTotal,
];

const MANAGER: [MetricKey; 10] = [
    MetricKey::Headcount,
    MetricKey::TurnoverRate,
    MetricKey::LateRate,
    MetricKey::AbsenceRate,
    MetricKey::OvertimeHours,
    MetricKey::LeaveDaysTaken,
    MetricKey::GoalCompletion,
    MetricKey::ReviewCompletion,
    MetricKey::CourseCompletionRate,
    MetricKey::LearningHours,
];

/// The metrics a persona is shown, in the order of the cards. A metric the view cannot reach, or that
/// the tenant has not certified where it must, is left out when the cards are made.
pub const fn metrics_of(persona: Persona) -> &'static [MetricKey] {
    match persona {
        Persona::Executive => &EXECUTIVE,
        Persona::Hr => &HR,
        Persona::Manager => &MANAGER,
    }
}

/// How many months a trend covers, the current one included.
pub const TREND_MONTHS: usize = 12;

/// One month of a trend: its label (`2026-12`) and the days it is read over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Month {
    pub year: i16,
    pub month: i8,
    pub period: Period,
}

impl Month {
    pub fn label(self) -> String {
        format!("{:04}-{:02}", self.year, self.month)
    }
}

/// This month so far, and the same days of the month before it. Compared like for like: a month that
/// is half over is not set against one that is whole.
pub fn current_and_previous(today: Date) -> (Period, Period) {
    let current = Period {
        from: today.first_of_month(),
        to: today,
    };
    let before = today.checked_sub(1.month()).unwrap_or(today);

    (
        current,
        Period {
            from: before.first_of_month(),
            to: before,
        },
    )
}

/// The month so far that a card reads, if any day of it is read: to today, but a figure set against the
/// whole month before is a proportion of days that are over, and what today holds is not settled until it
/// ends (a shift that has not finished is not yet missed), so that one reads to yesterday and does not
/// change with the hour it is read. On the first of the month no day of it is over.
pub fn month_so_far(key: MetricKey, today: Date) -> Option<Period> {
    let first = today.first_of_month();
    let to = if comparison_of(key) == Comparison::LastFullMonth {
        today.checked_sub(1.day()).ok()?
    } else {
        today
    };

    (to >= first).then_some(Period { from: first, to })
}

/// The days a card reads: the month so far, and when none of it is over, the month before in full.
pub fn period_read(key: MetricKey, today: Date) -> Period {
    month_so_far(key, today).unwrap_or_else(|| earlier_period(today, Comparison::LastFullMonth))
}

/// The days set against those a card reads: the same days of the month before the days it reads, or all
/// of the month before the month it reads.
pub fn earlier_than(period: Period, comparison: Comparison) -> Period {
    match comparison {
        Comparison::SameDays => earlier_period(period.to, Comparison::SameDays),
        Comparison::LastFullMonth => earlier_period(period.from, Comparison::LastFullMonth),
    }
}

/// The twelve months that end with this one, oldest first: whole months, and this one so far.
pub fn months(today: Date) -> Vec<Month> {
    (0..TREND_MONTHS as i32)
        .rev()
        .filter_map(|ago| {
            let first = today.first_of_month().checked_sub(ago.months()).ok()?;
            let to = if ago == 0 { today } else { first.last_of_month() };

            Some(Month {
                year: first.year(),
                month: first.month(),
                period: Period { from: first, to },
            })
        })
        .collect()
}

/// What a card sets its number against.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Comparison {
    /// The same days of the month before.
    SameDays,
    /// The whole of the month before.
    LastFullMonth,
}

/// What each metric is set against. A figure that grows with the number of days read (a count, a sum of
/// hours or money, a rate that is per period) is set against the same days, or the month so far would
/// look like a fall from a month that is whole. A proportion does not grow with the days, so it is set
/// against the whole month, which does not change with the hour it is read: the attendance rates are the
/// two that are, because what today holds is not settled until the day is over. There is no default: a
/// new metric has to be put in one or the other.
pub const fn comparison_of(key: MetricKey) -> Comparison {
    match key {
        MetricKey::LateRate | MetricKey::AbsenceRate => Comparison::LastFullMonth,
        MetricKey::Headcount
        | MetricKey::Joiners
        | MetricKey::Leavers
        | MetricKey::TurnoverRate
        | MetricKey::TurnoverVoluntaryRate
        | MetricKey::TurnoverInvoluntaryRate
        | MetricKey::WorkforceDemographics
        | MetricKey::OvertimeHours
        | MetricKey::OvertimeCost
        | MetricKey::LeaveDaysTaken
        | MetricKey::LeaveBalanceDays
        | MetricKey::PayrollGrossTotal
        | MetricKey::PayrollVariance
        | MetricKey::TimeToHire
        | MetricKey::OfferAcceptanceRate
        | MetricKey::FunnelConversion
        | MetricKey::GoalCompletion
        | MetricKey::ReviewCompletion
        | MetricKey::CourseCompletionRate
        | MetricKey::LearningHours => Comparison::SameDays,
    }
}

/// The days a card is set against, for the day it is read.
pub fn earlier_period(today: Date, comparison: Comparison) -> Period {
    match comparison {
        Comparison::SameDays => current_and_previous(today).1,
        Comparison::LastFullMonth => {
            let first = today
                .first_of_month()
                .checked_sub(1.month())
                .unwrap_or_else(|_| today.first_of_month());

            Period {
                from: first,
                to: first.last_of_month(),
            }
        }
    }
}
