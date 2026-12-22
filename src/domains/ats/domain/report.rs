//! What the recruitment reports count. Only numbers, requisitions and stages go in: nothing here
//! knows who a candidate is.

use std::collections::{BTreeMap, HashMap, HashSet};

use laravel::time::civil::Date;
use serde::Serialize;

use super::{ApplicationStatus, CandidateSource, OfferStatus, Readiness, StageKind, TaskGroup, TaskKind, TaskStatus};

/// One application, with the days it started and last moved on the company's calendar.
#[derive(Clone, Copy, Debug)]
pub struct Entered {
    pub id: u64,
    pub requisition_id: u64,
    pub candidate_id: u64,
    pub status: ApplicationStatus,
    pub stage_id: u64,
    pub applied_on: Date,
    pub changed_on: Date,
}

/// A stage as a report names it.
#[derive(Clone, Debug)]
pub struct Step {
    pub id: u64,
    pub name: String,
    pub position: u32,
    pub kind: StageKind,
}

/// The stage an application was put on at one time, in order.
#[derive(Clone, Debug)]
pub struct Visit {
    pub application_id: u64,
    pub stage_id: u64,
    /// The stage's name then, for one that is gone.
    pub stage_name: String,
}

#[derive(Clone, Copy, Debug)]
pub struct Hire {
    pub application_id: u64,
    pub requisition_id: u64,
    pub hired_on: Date,
}

#[derive(Clone, Copy, Debug)]
pub struct Offered {
    pub status: OfferStatus,
    pub sent_on: Date,
}

/// One line of the time it took to fill a requisition.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TimeLine {
    pub requisition_id: u64,
    pub number: String,
    pub title: String,
    pub hires: usize,
    /// From the day the requisition opened.
    pub days_from_opening: Option<u32>,
    /// From the day they applied.
    pub days_from_application: Option<u32>,
}

/// How long hiring took: each requisition, and all of them.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TimeToHire {
    pub lines: Vec<TimeLine>,
    pub hires: usize,
    pub days_from_opening: Option<u32>,
    pub days_from_application: Option<u32>,
}

/// One stage: how many applications were ever on it, and how many ended there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FunnelStage {
    pub name: String,
    pub reached: usize,
    pub rejected: usize,
    pub withdrawn: usize,
    /// Of those who reached it, the share that ended there, in percent.
    pub drop_off: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct SourceLine {
    pub source: CandidateSource,
    pub applications: usize,
    pub hired: usize,
    pub conversion: u32,
    pub cost: i64,
    pub cost_per_hire: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StageAge {
    pub name: String,
    pub running: usize,
    pub average_days: u32,
    pub oldest_days: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OpeningAge {
    pub requisition_id: u64,
    pub number: String,
    pub title: String,
    pub days_open: u32,
    pub running: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct OfferCounts {
    pub sent: usize,
    pub accepted: usize,
    pub declined: usize,
    pub expired: usize,
    pub no_response: usize,
    pub withdrawn: usize,
    pub waiting: usize,
    /// Of those that were answered or ran out, the share accepted, in percent.
    pub acceptance: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct TaskFact {
    pub conversion_id: u64,
    pub group: TaskGroup,
    pub kind: TaskKind,
    pub status: TaskStatus,
    pub due_on: Date,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct LateLine {
    pub group: TaskGroup,
    pub open: usize,
    pub late: usize,
}

/// One thing of the first day, over every new employee counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ReadyLine {
    pub kind: TaskKind,
    pub done: usize,
    pub open: usize,
    pub late: usize,
    pub missing: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FirstDay {
    pub hires: usize,
    /// Those with nothing that was due by their first day left undone.
    pub ready: usize,
    pub items: Vec<ReadyLine>,
}

/// Part of a whole in percent, rounded to the nearest.
fn percent(part: usize, whole: usize) -> u32 {
    if whole == 0 {
        return 0;
    }

    u32::try_from((part * 100 + whole / 2) / whole).unwrap_or(0)
}

fn days(from: Date, to: Date) -> u32 {
    let span = from.until(to).map_or(0, |span| span.get_days());

    u32::try_from(span).unwrap_or(0)
}

fn average(values: &[u32]) -> Option<u32> {
    let total: u64 = values.iter().map(|one| u64::from(*one)).sum();
    let count = u64::try_from(values.len()).unwrap_or(0);

    (total + count / 2)
        .checked_div(count)
        .and_then(|one| u32::try_from(one).ok())
}

/// `opened` holds each requisition's number, title and the day it opened.
pub fn time_to_hire(
    hires: &[Hire],
    applications: &[Entered],
    opened: &HashMap<u64, (String, String, Option<Date>)>,
) -> TimeToHire {
    let applied: HashMap<u64, Date> = applications.iter().map(|one| (one.id, one.applied_on)).collect();
    let mut by_requisition: BTreeMap<u64, (usize, Vec<u32>, Vec<u32>)> = BTreeMap::new();
    for hire in hires {
        let (count, opening, application) = by_requisition.entry(hire.requisition_id).or_default();
        *count += 1;
        if let Some((_, _, Some(on))) = opened.get(&hire.requisition_id) {
            opening.push(days(*on, hire.hired_on));
        }
        if let Some(on) = applied.get(&hire.application_id) {
            application.push(days(*on, hire.hired_on));
        }
    }
    let all_opening: Vec<u32> = by_requisition.values().flat_map(|one| one.1.clone()).collect();
    let all_application: Vec<u32> = by_requisition.values().flat_map(|one| one.2.clone()).collect();
    let lines = by_requisition
        .into_iter()
        .filter_map(|(requisition_id, (hires, opening, application))| {
            let (number, title, _) = opened.get(&requisition_id)?;

            Some(TimeLine {
                requisition_id,
                number: number.clone(),
                title: title.clone(),
                hires,
                days_from_opening: average(&opening),
                days_from_application: average(&application),
            })
        })
        .collect();

    TimeToHire {
        lines,
        hires: hires.len(),
        days_from_opening: average(&all_opening),
        days_from_application: average(&all_application),
    }
}

/// The stages an application stood on, in order, as (name in lower case, name, position). A rejected
/// stage is where an application ends, not a step of the way, so it is not in it.
pub fn way(visits: &[&Visit], steps: &HashMap<u64, &Step>) -> Vec<(String, String, u32)> {
    let mut path = Vec::new();
    for visit in visits {
        let step = steps.get(&visit.stage_id);
        if step.is_some_and(|step| step.kind == StageKind::Rejected) {
            continue;
        }
        let name = step.map_or(visit.stage_name.as_str(), |step| step.name.as_str());
        let position = step.map_or(u32::MAX, |step| step.position);
        path.push((name.to_lowercase(), name.to_owned(), position));
    }

    path
}

/// Stages of the same name, in any requisition, are one line. A rejected stage is where an
/// application ends, not a step of the way: one that was turned down ended on the stage before.
pub fn funnel(applications: &[Entered], stages: &[Step], visits: &[Visit]) -> Vec<FunnelStage> {
    let steps: HashMap<u64, &Step> = stages.iter().map(|stage| (stage.id, stage)).collect();
    let mut history: HashMap<u64, Vec<&Visit>> = HashMap::new();
    for visit in visits {
        history.entry(visit.application_id).or_default().push(visit);
    }
    // By the name in lower case: how it is written, where it stands, and the counts.
    let mut lines: HashMap<String, (u32, FunnelStage)> = HashMap::new();
    for application in applications {
        let path = way(
            history.get(&application.id).map(Vec::as_slice).unwrap_or_default(),
            &steps,
        );
        let last = path.last().map(|one| one.0.clone());
        let mut seen = HashSet::new();
        for (key, name, position) in path {
            if !seen.insert(key.clone()) {
                continue;
            }
            let (at, line) = lines.entry(key).or_insert_with(|| {
                let line = FunnelStage {
                    name,
                    reached: 0,
                    rejected: 0,
                    withdrawn: 0,
                    drop_off: 0,
                };
                (position, line)
            });
            *at = (*at).min(position);
            line.reached += 1;
        }
        if let Some((_, line)) = last.and_then(|key| lines.get_mut(&key)) {
            match application.status {
                ApplicationStatus::Rejected => line.rejected += 1,
                ApplicationStatus::Withdrawn => line.withdrawn += 1,
                ApplicationStatus::Active | ApplicationStatus::Hired => {}
            }
        }
    }
    let mut ordered: Vec<(u32, FunnelStage)> = lines.into_values().collect();
    ordered.sort_by(|a, b| (a.0, &a.1.name).cmp(&(b.0, &b.1.name)));

    ordered
        .into_iter()
        .map(|(_, mut line)| {
            line.drop_off = percent(line.rejected + line.withdrawn, line.reached);
            line
        })
        .collect()
}

/// Each source's applications, how many of them became employees, and what it cost. A source with
/// neither applications nor cost is left out.
pub fn sources(
    applications: &[Entered],
    sources: &HashMap<u64, CandidateSource>,
    hired: &HashSet<u64>,
    costs: &[(CandidateSource, i64)],
) -> Vec<SourceLine> {
    CandidateSource::ALL
        .into_iter()
        .filter_map(|source| {
            let theirs: Vec<&Entered> = applications
                .iter()
                .filter(|one| sources.get(&one.candidate_id) == Some(&source))
                .collect();
            let cost: i64 = costs.iter().filter(|one| one.0 == source).map(|one| one.1).sum();
            if theirs.is_empty() && cost == 0 {
                return None;
            }
            let taken = theirs.iter().filter(|one| hired.contains(&one.id)).count();
            let hires = i64::try_from(taken).unwrap_or(0);

            Some(SourceLine {
                source,
                applications: theirs.len(),
                hired: taken,
                conversion: percent(taken, theirs.len()),
                cost,
                cost_per_hire: (cost > 0).then(|| cost.checked_div(hires)).flatten(),
            })
        })
        .collect()
}

/// How long the applications still running have stood on their stage.
pub fn stage_ages(applications: &[Entered], stages: &[Step], today: Date) -> Vec<StageAge> {
    let steps: HashMap<u64, &Step> = stages.iter().map(|stage| (stage.id, stage)).collect();
    let mut lines: HashMap<String, (u32, String, Vec<u32>)> = HashMap::new();
    for application in applications
        .iter()
        .filter(|one| one.status == ApplicationStatus::Active)
    {
        let Some(step) = steps.get(&application.stage_id) else {
            continue;
        };
        let (position, _, ages) = lines
            .entry(step.name.to_lowercase())
            .or_insert_with(|| (step.position, step.name.clone(), Vec::new()));
        *position = (*position).min(step.position);
        ages.push(days(application.changed_on, today));
    }
    let mut ordered: Vec<(u32, String, Vec<u32>)> = lines.into_values().collect();
    ordered.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));

    ordered
        .into_iter()
        .map(|(_, name, ages)| StageAge {
            name,
            running: ages.len(),
            average_days: average(&ages).unwrap_or(0),
            oldest_days: ages.into_iter().max().unwrap_or(0),
        })
        .collect()
}

/// The open requisitions, the longest open first. `open` holds each one's id, number, title and the
/// day it opened.
pub fn opening_ages(open: &[(u64, String, String, Date)], applications: &[Entered], today: Date) -> Vec<OpeningAge> {
    let mut lines: Vec<OpeningAge> = open
        .iter()
        .map(|(id, number, title, on)| OpeningAge {
            requisition_id: *id,
            number: number.clone(),
            title: title.clone(),
            days_open: days(*on, today),
            running: applications
                .iter()
                .filter(|one| one.requisition_id == *id && one.status == ApplicationStatus::Active)
                .count(),
        })
        .collect();
    lines.sort_by(|a, b| (b.days_open, &a.number).cmp(&(a.days_open, &b.number)));

    lines
}

pub fn offer_counts(offers: &[Offered]) -> OfferCounts {
    let of = |status: OfferStatus| offers.iter().filter(|one| one.status == status).count();
    let (accepted, declined) = (of(OfferStatus::Accepted), of(OfferStatus::Declined));
    let (expired, no_response) = (of(OfferStatus::Expired), of(OfferStatus::NoResponse));

    OfferCounts {
        sent: offers.len(),
        accepted,
        declined,
        expired,
        no_response,
        withdrawn: of(OfferStatus::Withdrawn),
        waiting: of(OfferStatus::Sent),
        acceptance: percent(accepted, accepted + declined + expired + no_response),
    }
}

/// Open onboarding tasks by who does them, and how many of those are past due.
pub fn late_tasks(tasks: &[TaskFact], today: Date) -> Vec<LateLine> {
    TaskGroup::ALL
        .into_iter()
        .filter_map(|group| {
            let open: Vec<&TaskFact> = tasks
                .iter()
                .filter(|one| one.group == group && one.status != TaskStatus::Done)
                .collect();

            (!open.is_empty()).then(|| LateLine {
                group,
                open: open.len(),
                late: open.iter().filter(|one| one.due_on < today).count(),
            })
        })
        .collect()
}

/// The things a first day needs, in the order the onboarding page shows them.
pub const FIRST_DAY: [TaskKind; 5] = [
    TaskKind::Email,
    TaskKind::Laptop,
    TaskKind::AccessCard,
    TaskKind::Documents,
    TaskKind::Orientation,
];

/// How ready the new employees were or are. `starting` holds each conversion's id and first day;
/// `readiness` says how one thing stands for one of them.
pub fn first_day(
    starting: &[(u64, Date)],
    tasks: &[TaskFact],
    readiness: impl Fn(u64, TaskKind) -> Readiness,
) -> FirstDay {
    let ready = starting
        .iter()
        .filter(|(conversion, start)| {
            !tasks
                .iter()
                .any(|one| one.conversion_id == *conversion && one.due_on <= *start && one.status != TaskStatus::Done)
        })
        .count();
    let items = FIRST_DAY
        .into_iter()
        .map(|kind| {
            let mut line = ReadyLine {
                kind,
                done: 0,
                open: 0,
                late: 0,
                missing: 0,
            };
            for (conversion, _) in starting {
                match readiness(*conversion, kind) {
                    Readiness::Done => line.done += 1,
                    Readiness::Open => line.open += 1,
                    Readiness::Late => line.late += 1,
                    Readiness::Missing => line.missing += 1,
                }
            }
            line
        })
        .collect();

    FirstDay {
        hires: starting.len(),
        ready,
        items,
    }
}
