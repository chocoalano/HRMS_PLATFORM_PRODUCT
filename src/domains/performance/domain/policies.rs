//! The rules of this domain: the formulas, the order of a cycle, who takes part, who may see and
//! answer, and when to remind.

use laravel::time::civil::Date;

use super::errors::{
    CalibrationRefusal, CompetencyRefusal, CycleRefusal, FeedbackRefusal, GoalRefusal, MeetingRefusal, ReviewRefusal,
};
use super::{
    Answers, Cadence, CommitteeMember, CompetencyDetails, CompetencyTarget, CycleCompetency, CycleDetails,
    CycleSettings, CycleStatus, Decimal, Direction, Feedback, FileType, GoalDetails, GoalKind, GoalLevel, Group,
    GroupScore, Level, Measure, MeetingContent, Participant, ParticipantScope, Rating, Relation, RelationWeights,
    ShownGroup, Viewer, Visibility,
};
use crate::domains::organization::{Person, same_name};

/// The points of the scale, from 1.
pub const SCALE_POINTS: usize = 5;
pub const MAX_KEY_RESULTS: usize = 10;
pub const MAX_NOTE: usize = 1_000;
pub const MAX_DESCRIPTION: usize = 1_000;
pub const MAX_COMMENT: usize = 1_000;
/// The peers one person may have asked for or approved in a cycle.
pub const MAX_PEERS: usize = 10;
const MAX_TITLE: usize = 150;
const MAX_UNIT: usize = 30;
const MIN_THRESHOLD: u32 = 3;
const MAX_THRESHOLD: u32 = 20;
const MAX_CAP: u32 = 200;

fn filled(text: &str, most: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= most
}

pub fn validate_settings(settings: &CycleSettings) -> Result<(), CycleRefusal> {
    let relations = settings.relation_weights;
    let shares = [
        relations.manager,
        relations.self_assessment,
        relations.peer,
        relations.subordinate,
    ];
    if settings.kpi_weight > 100 || settings.kpi_weight.checked_add(settings.competency_weight) != Some(100) {
        return Err(CycleRefusal::BadWeights);
    }
    if shares.iter().any(|share| *share > 100) || shares.iter().sum::<u32>() != 100 {
        return Err(CycleRefusal::BadRelationWeights);
    }
    if !(MIN_THRESHOLD..=MAX_THRESHOLD).contains(&settings.anonymity_threshold) {
        return Err(CycleRefusal::BadThreshold);
    }
    if !(100..=MAX_CAP).contains(&settings.achievement_cap) {
        return Err(CycleRefusal::BadCap);
    }
    if settings.scale_labels.len() != SCALE_POINTS || !settings.scale_labels.iter().all(|label| filled(label, 40)) {
        return Err(CycleRefusal::BadScale);
    }

    Ok(())
}

pub fn validate_cycle(details: &CycleDetails) -> Result<(), CycleRefusal> {
    if !filled(&details.name, 120) {
        return Err(CycleRefusal::BadName);
    }
    if details.ends_on <= details.starts_on {
        return Err(CycleRefusal::BadPeriod);
    }
    if details.join_until > details.ends_on {
        return Err(CycleRefusal::BadJoinDate);
    }
    if details.scope != ParticipantScope::All && details.scope.names().is_empty() {
        return Err(CycleRefusal::BadScope);
    }

    validate_settings(&details.settings)
}

/// Only the next step forward.
pub fn next_status(from: CycleStatus, to: CycleStatus) -> Result<(), CycleRefusal> {
    if from.next() == Some(to) {
        Ok(())
    } else {
        Err(CycleRefusal::BadStatus)
    }
}

/// Whether the person takes part: working here, started, joined by the day, and in the scope.
pub fn eligible(person: &Person, join_until: Date, scope: &ParticipantScope) -> bool {
    let in_scope = match scope {
        ParticipantScope::All => true,
        ParticipantScope::Departments(names) => named_in(person.department.as_deref(), names),
        ParticipantScope::Branches(names) => named_in(person.branch.as_deref(), names),
    };

    person.here() && person.joined_on.is_none_or(|joined| joined <= join_until) && in_scope
}

fn named_in(name: Option<&str>, names: &[String]) -> bool {
    name.is_some_and(|name| names.iter().any(|one| same_name(one, name)))
}

/// A measure that counts upwards or downwards needs something above zero to be measured against.
pub fn validate_target(direction: Direction, target: Decimal) -> Result<(), GoalRefusal> {
    if direction != Direction::Binary && target == Decimal::ZERO {
        return Err(GoalRefusal::BadTarget);
    }

    Ok(())
}

/// Whether a number may be recorded for a measure: a yes-or-no one takes 0 or 1.
pub fn accepts(direction: Direction, value: Decimal) -> bool {
    direction != Direction::Binary || value == Decimal::ZERO || value == Decimal::whole(1)
}

/// The achievement in percent, never above `cap`, itself in percent. Maximize is actual over
/// target; minimize is target over actual, and nothing at all is the cap; binary is 0 or 100.
pub fn kpi_achievement(direction: Direction, target: Decimal, actual: Decimal, cap: Decimal) -> Decimal {
    let percent = |over: Decimal, under: Decimal| {
        Decimal::ratio(
            i128::from(over.raw()) * i128::from(Decimal::HUNDRED.raw()),
            i128::from(under.raw()),
        )
        .min(cap)
    };

    match direction {
        Direction::Maximize => percent(actual, target),
        Direction::Minimize if actual == Decimal::ZERO => cap,
        Direction::Minimize => percent(target, actual),
        Direction::Binary if actual >= Decimal::whole(1) => Decimal::HUNDRED,
        Direction::Binary => Decimal::ZERO,
    }
}

/// What a measure counts for now: nothing until something is recorded.
pub fn measure_achievement(direction: Direction, target: Decimal, actual: Option<Decimal>, cap: Decimal) -> Decimal {
    actual.map_or(Decimal::ZERO, |actual| kpi_achievement(direction, target, actual, cap))
}

/// A goal's achievement: the average of its measures.
pub fn goal_achievement(measures: &[Measure], cap: Decimal) -> Decimal {
    let each: Vec<(u32, Decimal)> = measures
        .iter()
        .map(|one| (1, measure_achievement(one.direction, one.target, one.actual, cap)))
        .collect();

    weighted_score(&each)
}

/// The weighted average of `(weight, achievement)`.
pub fn weighted_score(items: &[(u32, Decimal)]) -> Decimal {
    let total: i128 = items.iter().map(|(weight, _)| i128::from(*weight)).sum();
    let sum: i128 = items
        .iter()
        .map(|(weight, achievement)| i128::from(*weight) * i128::from(achievement.raw()))
        .sum();

    Decimal::ratio(sum, total)
}

/// An achievement on the scale: nothing is 1, the cap is 5, in a straight line between.
pub fn scale_score(achievement: Decimal, cap: Decimal) -> Decimal {
    let reached = achievement.min(cap);
    let above = Decimal::ratio(
        i128::from(reached.raw()) * i128::from(Decimal::whole(4).raw()),
        i128::from(cap.raw()),
    );

    Decimal::from_raw(Decimal::whole(1).raw() + above.raw())
}

/// A person's set of goals is sent only when its weights are exactly 100.
pub fn total_weight(weights: &[u32]) -> Result<(), GoalRefusal> {
    if weights.is_empty() {
        return Err(GoalRefusal::Empty);
    }
    match weights.iter().sum() {
        100 => Ok(()),
        total => Err(GoalRefusal::WeightNot100(total)),
    }
}

pub fn validate_goal(details: &GoalDetails, level: GoalLevel) -> Result<(), GoalRefusal> {
    if !filled(&details.title, MAX_TITLE) {
        return Err(GoalRefusal::BadTitle);
    }
    if details.description.chars().count() > MAX_DESCRIPTION {
        return Err(GoalRefusal::BadDescription);
    }
    let weighted = level == GoalLevel::Individual;
    if weighted && !(1..=100).contains(&details.weight) || !weighted && details.weight != 0 {
        return Err(GoalRefusal::BadWeight);
    }
    let most = match details.kind {
        GoalKind::Kpi => 1,
        GoalKind::Okr => MAX_KEY_RESULTS,
    };
    if details.measures.is_empty() || details.measures.len() > most {
        return Err(GoalRefusal::BadMeasures);
    }
    for measure in &details.measures {
        if !filled(&measure.title, MAX_TITLE) {
            return Err(GoalRefusal::BadTitle);
        }
        if measure.unit.chars().count() > MAX_UNIT {
            return Err(GoalRefusal::BadUnit);
        }
        validate_target(measure.direction, measure.target)?;
    }

    Ok(())
}

/// Whether a goal of this level may hang under that one: a department goal under a company one, an
/// individual's under a company one or one of their own department.
pub fn may_parent(
    child: GoalLevel,
    child_department: Option<&str>,
    parent: GoalLevel,
    parent_department: Option<&str>,
) -> bool {
    match (child, parent) {
        (GoalLevel::Department | GoalLevel::Individual, GoalLevel::Company) => true,
        (GoalLevel::Individual, GoalLevel::Department) => parent_department
            .zip(child_department)
            .is_some_and(|(parent, child)| same_name(parent, child)),
        _ => false,
    }
}

fn is_theirs(viewer: &Viewer, participant: &Participant) -> bool {
    viewer.employee_id == Some(participant.employee_id)
}

fn is_their_manager(viewer: &Viewer, participant: &Participant) -> bool {
    viewer.employee_id.is_some() && viewer.employee_id == participant.manager_employee_id
}

/// A person's goals are seen by them, their manager and whoever keeps performance.
pub fn may_see(viewer: &Viewer, participant: &Participant) -> bool {
    viewer.manages || is_theirs(viewer, participant) || is_their_manager(viewer, participant)
}

/// They are written by the person, or for them by whoever keeps performance.
pub fn may_edit(viewer: &Viewer, participant: &Participant) -> bool {
    viewer.manages || is_theirs(viewer, participant)
}

/// They are answered by the manager or whoever keeps performance, never by the person. To anyone
/// else there is nothing there.
pub fn may_decide(viewer: &Viewer, participant: &Participant) -> Result<(), GoalRefusal> {
    if is_theirs(viewer, participant) {
        Err(GoalRefusal::OwnPlan)
    } else if viewer.manages || is_their_manager(viewer, participant) {
        Ok(())
    } else {
        Err(GoalRefusal::Unknown)
    }
}

/// How many whole periods of the cadence have passed since the day.
pub fn reminder_period(cadence: Cadence, since: Date, today: Date) -> u32 {
    let days = since.until(today).map_or(0, |span| span.get_days());

    u32::try_from(days / cadence.days()).unwrap_or(0)
}

pub fn validate_competency(details: &CompetencyDetails) -> Result<(), CompetencyRefusal> {
    if !filled(&details.name, 120) {
        return Err(CompetencyRefusal::BadName);
    }
    if details.description.chars().count() > MAX_DESCRIPTION {
        return Err(CompetencyRefusal::BadDescription);
    }
    if details.levels.len() != SCALE_POINTS || !details.levels.iter().all(|level| filled(level, 500)) {
        return Err(CompetencyRefusal::BadLevels);
    }

    Ok(())
}

/// The competencies someone is reviewed on: those of their position, else those of their
/// department, else those for everyone.
pub fn competencies_for<'a>(
    department: Option<&str>,
    position: Option<&str>,
    chosen: &'a [CycleCompetency],
) -> Vec<&'a CycleCompetency> {
    let of = |target: CompetencyTarget, name: Option<&str>| -> Vec<&'a CycleCompetency> {
        chosen
            .iter()
            .filter(|one| one.target == target)
            .filter(|one| target == CompetencyTarget::All || name.is_some_and(|name| same_name(&one.target_name, name)))
            .collect()
    };

    [
        (CompetencyTarget::Position, position),
        (CompetencyTarget::Department, department),
        (CompetencyTarget::All, None),
    ]
    .into_iter()
    .map(|(target, name)| of(target, name))
    .find(|found| !found.is_empty())
    .unwrap_or_default()
}

/// Whether someone may review this person as a peer: a colleague who can sign in, who is neither
/// them, their manager, nor someone who reports to them.
pub fn may_be_peer(peer: &Person, subject: u64, manager: Option<u64>, reports: &[u64]) -> bool {
    peer.here()
        && peer.user_id.is_some()
        && peer.id != subject
        && Some(peer.id) != manager
        && !reports.contains(&peer.id)
}

/// Who is asked to review one person when reviews open. Someone who left or has not started is
/// neither reviewed nor asked, a relation the cycle gives no weight is not asked at all, and each
/// reviewer has one relation.
pub fn raters(
    subject: &Person,
    manager: Option<&Person>,
    reports: &[&Person],
    peers: &[&Person],
    weights: &RelationWeights,
) -> Vec<(u64, Relation)> {
    if !subject.here() {
        return Vec::new();
    }
    let manager_id = manager.map(|one| one.id);
    let reporting: Vec<u64> = reports.iter().map(|one| one.id).collect();
    let mut asked = Vec::new();
    if weights.self_assessment > 0 {
        asked.push((subject.id, Relation::Own));
    }
    if weights.manager > 0
        && let Some(manager) = manager.filter(|one| one.here() && one.id != subject.id)
    {
        asked.push((manager.id, Relation::Manager));
    }
    if weights.subordinate > 0 {
        for report in reports {
            if report.here() && report.id != subject.id && Some(report.id) != manager_id {
                asked.push((report.id, Relation::Subordinate));
            }
        }
    }
    if weights.peer > 0 {
        for peer in peers {
            if may_be_peer(peer, subject.id, manager_id, &reporting) {
                asked.push((peer.id, Relation::Peer));
            }
        }
    }

    asked
}

/// The answers as they are kept: words trimmed, and ratings that say nothing left out.
pub fn tidy_answers(answers: Answers) -> Answers {
    let ratings = answers
        .ratings
        .into_iter()
        .map(|one| Rating {
            comment: one.comment.trim().to_owned(),
            ..one
        })
        .filter(|one| one.score.is_some() || !one.comment.is_empty())
        .collect();

    Answers {
        ratings,
        summary: answers.summary.trim().to_owned(),
    }
}

/// Whether answers fit the competencies the person is reviewed on. To be sent they are `complete`:
/// a score for each, or, with no competency to score, a summary.
pub fn validate_answers(answers: &Answers, competencies: &[u64], complete: bool) -> Result<(), ReviewRefusal> {
    let mut seen = Vec::with_capacity(answers.ratings.len());
    for rating in &answers.ratings {
        if !competencies.contains(&rating.competency_id) || seen.contains(&rating.competency_id) {
            return Err(ReviewRefusal::BadCompetency);
        }
        seen.push(rating.competency_id);
        if rating
            .score
            .is_some_and(|score| !(1..=SCALE_POINTS as u32).contains(&score))
        {
            return Err(ReviewRefusal::BadScore);
        }
        if rating.comment.chars().count() > MAX_COMMENT {
            return Err(ReviewRefusal::LongComment);
        }
    }
    if answers.summary.chars().count() > MAX_COMMENT {
        return Err(ReviewRefusal::LongComment);
    }
    if !complete {
        return Ok(());
    }
    let scored = competencies.iter().all(|id| {
        answers
            .ratings
            .iter()
            .any(|one| one.competency_id == *id && one.score.is_some())
    });
    if !scored || competencies.is_empty() && answers.summary.is_empty() {
        return Err(ReviewRefusal::Incomplete);
    }

    Ok(())
}

/// The relations a group's answers come from.
pub const fn relations_of(group: Group) -> &'static [Relation] {
    match group {
        Group::Own => &[Relation::Own],
        Group::Manager => &[Relation::Manager],
        Group::Peer => &[Relation::Peer],
        Group::Subordinate => &[Relation::Subordinate],
        Group::Colleagues => &[Relation::Peer, Relation::Subordinate],
    }
}

/// The mean of `points` over `ratings` scores.
pub fn mean(points: u64, ratings: u64) -> Option<Decimal> {
    (ratings > 0).then(|| {
        Decimal::ratio(
            i128::from(points) * i128::from(Decimal::whole(1).raw()),
            i128::from(ratings),
        )
    })
}

/// The groups whose figures may be shown, and so are counted. A person's own and their manager's
/// answers stand by name. Peers and subordinates stand each on their own when both reach `min`
/// answers; when one of them is too small, the two are pooled if together they reach it, and left
/// out otherwise. A pooled pair is never shown beside one of its halves, which would give the other
/// away by subtraction.
pub fn combine_groups(groups: &[GroupScore], min: u32) -> Vec<ShownGroup> {
    let of = |relation: Relation| groups.iter().find(|one| one.relation == relation).copied();
    let shown = |group: Group, parts: &[GroupScore]| ShownGroup {
        group,
        weight: parts.iter().map(|one| one.weight).sum(),
        responses: parts.iter().map(|one| one.responses).sum(),
        score: mean(
            parts.iter().map(|one| one.points).sum(),
            parts.iter().map(|one| one.ratings).sum(),
        ),
    };
    let alone = |relation: Relation, least: u32| {
        of(relation)
            .filter(|one| one.responses >= least)
            .map(|one| shown(relation.into(), &[one]))
    };

    let mut found: Vec<ShownGroup> = [alone(Relation::Own, 1), alone(Relation::Manager, 1)]
        .into_iter()
        .flatten()
        .collect();
    let pair: Vec<GroupScore> = [of(Relation::Peer), of(Relation::Subordinate)]
        .into_iter()
        .flatten()
        .filter(|one| one.responses > 0)
        .collect();
    if pair.iter().all(|one| one.responses >= min) {
        found.extend(pair.iter().map(|one| shown(one.relation.into(), &[*one])));
    } else if pair.len() == 2 && pair.iter().map(|one| one.responses).sum::<u32>() >= min {
        found.push(shown(Group::Colleagues, &pair));
    }

    found
}

/// A weight as its share of the weights counted, in percent.
pub fn share(weight: u32, total: u32) -> Decimal {
    Decimal::ratio(
        i128::from(weight) * i128::from(Decimal::HUNDRED.raw()),
        i128::from(total),
    )
}

/// The competency score from 1 to 5, by the weights of the groups shown: those left out take their
/// weight with them. A person's own word alone makes none.
pub fn competency_score(shown: &[(Group, u32, Decimal)]) -> Option<Decimal> {
    if !shown
        .iter()
        .any(|(group, weight, _)| *group != Group::Own && *weight > 0)
    {
        return None;
    }
    let items: Vec<(u32, Decimal)> = shown.iter().map(|(_, weight, score)| (*weight, *score)).collect();

    Some(weighted_score(&items))
}

/// The final score from 1 to 5: goals and competency by the cycle's weights. A part that carries
/// weight and is missing leaves no score at all, rather than one that leans on the other.
pub fn final_score(kpi: Option<Decimal>, competency: Option<Decimal>, settings: &CycleSettings) -> Option<Decimal> {
    let parts = [(settings.kpi_weight, kpi), (settings.competency_weight, competency)];
    let mut items = Vec::with_capacity(parts.len());
    for (weight, score) in parts {
        if weight > 0 {
            items.push((weight, score?));
        }
    }

    Some(weighted_score(&items))
}

/// The band a final score falls in, by the scale's own names: what rounds to 1 or 2 is low, to 3
/// medium, to 4 or 5 high.
pub fn performance_band(score: Decimal) -> Level {
    if score < Decimal::from_raw(25_000) {
        Level::Low
    } else if score < Decimal::from_raw(35_000) {
        Level::Medium
    } else {
        Level::High
    }
}

/// The box of the nine, from 1 to 9: three performance bands across, three potentials up. `None`
/// while either is missing.
pub fn nine_box(score: Option<Decimal>, potential: Option<Level>) -> Option<u8> {
    let column = match performance_band(score?) {
        Level::Low => 0,
        Level::Medium => 1,
        Level::High => 2,
    };
    let row = match potential? {
        Level::Low => 0,
        Level::Medium => 1,
        Level::High => 2,
    };

    Some(row * 3 + column + 1)
}

/// Whether the member calibrates someone of this department.
pub fn covers(member: &CommitteeMember, department: Option<&str>) -> bool {
    match &member.departments {
        None => true,
        Some(names) => department.is_some_and(|theirs| names.iter().any(|name| same_name(name, theirs))),
    }
}

/// Every change of the committee says why, and a score stays on the scale.
pub fn validate_calibration(score: Option<Decimal>, reason: &str) -> Result<(), CalibrationRefusal> {
    if reason.trim().is_empty() {
        return Err(CalibrationRefusal::NoReason);
    }
    if reason.chars().count() > MAX_NOTE {
        return Err(CalibrationRefusal::LongReason);
    }
    if score.is_some_and(|one| one < Decimal::whole(1) || one > Decimal::whole(SCALE_POINTS as i64)) {
        return Err(CalibrationRefusal::BadScore);
    }

    Ok(())
}

/// What a file is, by how it begins.
pub fn file_type(contents: &[u8]) -> Option<FileType> {
    if contents.starts_with(b"%PDF-") {
        Some(FileType::Pdf)
    } else if contents.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(FileType::Png)
    } else if contents.starts_with(b"\xff\xd8\xff") {
        Some(FileType::Jpeg)
    } else {
        None
    }
}

/// The name an evidence file is handed back under: what the browser called it, without anything
/// that could be taken for a path or an instruction, ending as its contents say.
pub fn download_name(uploaded: &str, kind: FileType) -> String {
    let base = uploaded.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = base.rsplit_once('.').map_or(base, |(stem, _)| stem);
    let safe: String = stem
        .chars()
        .filter(|one| one.is_alphanumeric() || matches!(one, ' ' | '-' | '_' | '.'))
        .take(100)
        .collect();
    let safe = safe.trim_matches(['.', ' ']);
    let safe = if safe.is_empty() { "bukti" } else { safe };

    format!("{safe}.{}", kind.extension())
}

pub const MAX_AGENDA: usize = 2_000;
pub const MAX_MEETING_NOTES: usize = 5_000;
pub const MAX_ACTION_TITLE: usize = 200;
pub const MAX_FEEDBACK: usize = 2_000;

/// An hour of the day as `HH:MM`.
pub fn valid_time(text: &str) -> bool {
    let Some((hour, minute)) = text.split_once(':') else {
        return false;
    };
    let digits = |part: &str| part.len() == 2 && part.bytes().all(|byte| byte.is_ascii_digit());

    digits(hour) && digits(minute) && hour < "24" && minute < "60"
}

pub fn validate_meeting(content: &MeetingContent) -> Result<(), MeetingRefusal> {
    if content.scheduled_time.as_deref().is_some_and(|time| !valid_time(time)) {
        return Err(MeetingRefusal::BadTime);
    }
    if content.agenda.chars().count() > MAX_AGENDA {
        return Err(MeetingRefusal::LongAgenda);
    }
    if content.shared_notes.chars().count() > MAX_MEETING_NOTES {
        return Err(MeetingRefusal::LongNotes);
    }

    Ok(())
}

pub fn valid_action_title(title: &str) -> bool {
    filled(title, MAX_ACTION_TITLE)
}

pub fn validate_feedback(author: u64, recipient: u64, body: &str) -> Result<(), FeedbackRefusal> {
    if author == recipient {
        return Err(FeedbackRefusal::Yourself);
    }
    if body.trim().is_empty() {
        return Err(FeedbackRefusal::Empty);
    }
    if body.chars().count() > MAX_FEEDBACK {
        return Err(FeedbackRefusal::Long);
    }

    Ok(())
}

/// Whether this person may read it. `recipients_manager` is the manager the reporting line names for
/// the recipient today. Nothing here lets HR in: kudos are for everyone, the rest only for those it
/// was written for and by.
pub fn may_read(feedback: &Feedback, sub: &str, employee_id: Option<u64>, recipients_manager: Option<u64>) -> bool {
    if feedback.visibility == Visibility::Company || feedback.author_sub == sub {
        return true;
    }
    let Some(me) = employee_id else {
        return false;
    };
    if me == feedback.recipient_employee_id {
        return feedback.recipient_sub == sub;
    }

    feedback.visibility == Visibility::Manager && recipients_manager == Some(me)
}

/// Which reminder of an open action item is due today: none until the day before it is due, `0` then
/// and on the day, and after it one for each week it stays open.
pub fn action_reminder(due_on: Date, today: Date) -> Option<u32> {
    let late = due_on.until(today).map_or(0, |span| span.get_days());
    if late < -1 {
        return None;
    }
    if late <= 0 {
        return Some(0);
    }

    Some(1 + u32::try_from((late - 1) / 7).unwrap_or(0))
}

/// A day as people say it, for the titles of notices.
pub fn spoken_day(day: Date) -> String {
    const MONTHS: [&str; 12] = [
        "Januari",
        "Februari",
        "Maret",
        "April",
        "Mei",
        "Juni",
        "Juli",
        "Agustus",
        "September",
        "Oktober",
        "November",
        "Desember",
    ];
    let month = usize::try_from(day.month() - 1).unwrap_or(0);

    format!("{} {} {}", day.day(), MONTHS[month], day.year())
}
