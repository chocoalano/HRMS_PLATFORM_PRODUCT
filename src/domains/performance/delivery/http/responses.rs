//! What the performance pages are given. Numbers with decimals travel as text, so the browser never
//! rounds them.

use std::collections::HashMap;

use laravel::time::civil::Date;
use serde::Serialize;

use crate::domains::organization::Person;
use crate::domains::performance::application::services::manage_goals;
use crate::domains::performance::application::services::manage_meetings::{Counterpart, Listed, Opened};
use crate::domains::performance::application::services::report_performance::{
    ActionRow, DistributionRow, GapRow, GoalRow, ResponseRow, ReviewRow,
};
use crate::domains::performance::application::services::run_reviews::Completion;
use crate::domains::performance::domain::{
    ActionItem, ActionStatus, Assignment, Cadence, Calibration, Checkin, CommitteeMember, CompetencyResult, Cycle,
    CycleSettings, CycleStatus, Decimal, Direction, Feedback, Goal, GoalKind, GoalLevel, Group, Level, Measure,
    Meeting, MeetingStatus, Participant, PeerProposal, PlanAction, PlanReview, PlanStatus, ProposalStatus, Relation,
    ResultRecord, ShownGroup, Side, SnapshotGoal, Visibility, policies,
};
use crate::shared::files::spreadsheet::safe_cell;
use crate::shared::tenancy;

/// Who wrote something when their account has no employee record.
const WITHOUT_RECORD: &str = "HR";

pub type People = HashMap<u64, Person>;

fn name_of(people: &People, employee_id: Option<u64>) -> Option<String> {
    employee_id.and_then(|id| people.get(&id)).map(|one| one.name.clone())
}

#[derive(Serialize)]
pub struct CycleView {
    pub id: u64,
    pub name: String,
    pub starts_on: String,
    pub ends_on: String,
    pub join_until: String,
    pub scope_kind: &'static str,
    pub scope_names: Vec<String>,
    pub cadence: Cadence,
    pub status: CycleStatus,
    pub settings: CycleSettings,
}

impl From<Cycle> for CycleView {
    fn from(cycle: Cycle) -> Self {
        let details = cycle.details;

        Self {
            id: cycle.id,
            name: details.name,
            starts_on: details.starts_on.to_string(),
            ends_on: details.ends_on.to_string(),
            join_until: details.join_until.to_string(),
            scope_kind: details.scope.kind(),
            scope_names: details.scope.names().to_vec(),
            cadence: details.cadence,
            status: cycle.status,
            settings: details.settings,
        }
    }
}

/// One person of a cycle and where their goals stand.
#[derive(Serialize)]
pub struct MemberRow {
    pub employee_id: u64,
    pub name: String,
    pub number: String,
    pub department: Option<String>,
    pub position: Option<String>,
    pub manager: Option<String>,
    pub has_left: bool,
    pub plan_status: PlanStatus,
    pub goals: usize,
    pub total_weight: u32,
    pub progress: String,
}

impl MemberRow {
    /// `goals` are this person's alone.
    pub fn of(cycle: &Cycle, participant: &Participant, goals: &[Goal], people: &People) -> Self {
        let person = people.get(&participant.employee_id);

        Self {
            employee_id: participant.employee_id,
            name: person.map(|one| one.name.clone()).unwrap_or_default(),
            number: person.map(|one| one.number.clone()).unwrap_or_default(),
            department: participant.department.clone(),
            position: participant.position.clone(),
            manager: name_of(people, participant.manager_employee_id),
            has_left: person.is_none_or(|one| one.has_left),
            plan_status: participant.plan.status,
            goals: goals.len(),
            total_weight: goals.iter().map(|goal| goal.weight).sum(),
            progress: manage_goals::progress(cycle, goals).to_string(),
        }
    }
}

#[derive(Serialize)]
pub struct MeasureView {
    pub id: u64,
    pub title: String,
    pub direction: Direction,
    pub target: String,
    pub unit: String,
    pub actual: Option<String>,
    pub actual_on: Option<String>,
    pub achievement: String,
}

impl MeasureView {
    fn of(measure: &Measure, cap: Decimal) -> Self {
        Self {
            id: measure.id,
            title: measure.title.clone(),
            direction: measure.direction,
            target: measure.target.to_string(),
            unit: measure.unit.clone(),
            actual: measure.actual.map(|actual| actual.to_string()),
            actual_on: measure.actual_on.map(|day| day.to_string()),
            achievement: policies::measure_achievement(measure.direction, measure.target, measure.actual, cap)
                .to_string(),
        }
    }
}

#[derive(Serialize)]
pub struct RecordedView {
    pub title: String,
    pub value: String,
    pub unit: String,
}

#[derive(Serialize)]
pub struct CheckinView {
    pub id: u64,
    pub checked_on: String,
    pub author: String,
    pub note: String,
    pub values: Vec<RecordedView>,
    pub evidence_name: Option<String>,
}

impl CheckinView {
    fn of(checkin: &Checkin, people: &People) -> Self {
        Self {
            id: checkin.id,
            checked_on: checkin.checked_on.to_string(),
            author: name_of(people, checkin.author_employee_id).unwrap_or_else(|| WITHOUT_RECORD.to_owned()),
            note: checkin.note.clone(),
            values: checkin
                .values
                .iter()
                .map(|one| RecordedView {
                    title: one.title.clone(),
                    value: match one.binary {
                        true if one.value == 0 => "Belum selesai".to_owned(),
                        true => "Selesai".to_owned(),
                        false => one.number().to_string(),
                    },
                    unit: one.unit.clone(),
                })
                .collect(),
            evidence_name: checkin.evidence.as_ref().map(|file| file.name.clone()),
        }
    }
}

#[derive(Serialize)]
pub struct GoalView {
    pub id: u64,
    pub level: GoalLevel,
    pub department: Option<String>,
    pub parent_id: Option<u64>,
    pub parent_title: Option<String>,
    pub kind: GoalKind,
    pub title: String,
    pub description: String,
    pub weight: u32,
    pub achievement: String,
    pub measures: Vec<MeasureView>,
    pub checkins: Vec<CheckinView>,
}

impl GoalView {
    /// `parents` are the goals a goal may hang under; `checkins` may hold those of other goals too.
    pub fn of(cycle: &Cycle, goal: &Goal, parents: &[Goal], checkins: &[Checkin], people: &People) -> Self {
        let cap = Decimal::whole(i64::from(cycle.details.settings.achievement_cap));

        Self {
            id: goal.id,
            level: goal.level,
            department: goal.department.clone(),
            parent_id: goal.parent_id,
            parent_title: goal
                .parent_id
                .and_then(|id| parents.iter().find(|one| one.id == id))
                .map(|one| one.title.clone()),
            kind: goal.kind,
            title: goal.title.clone(),
            description: goal.description.clone(),
            weight: goal.weight,
            achievement: policies::goal_achievement(&goal.measures, cap).to_string(),
            measures: goal.measures.iter().map(|one| MeasureView::of(one, cap)).collect(),
            checkins: checkins
                .iter()
                .filter(|one| one.goal_id == goal.id)
                .map(|one| CheckinView::of(one, people))
                .collect(),
        }
    }
}

#[derive(Serialize)]
pub struct ReviewView {
    pub action: PlanAction,
    pub version: u32,
    pub note: Option<String>,
    pub actor: String,
    pub on: String,
    pub goals: Vec<SnapshotGoal>,
}

impl ReviewView {
    pub fn of(review: PlanReview, people: &People) -> Self {
        Self {
            action: review.action,
            version: review.version,
            note: review.note,
            actor: name_of(people, review.actor_employee_id).unwrap_or_else(|| WITHOUT_RECORD.to_owned()),
            on: tenancy::date_of(review.at).to_string(),
            goals: review.snapshot,
        }
    }
}

/// One person's goals, and what whoever is looking may do with them.
#[derive(Serialize)]
pub struct PlanView {
    pub employee_id: u64,
    pub name: String,
    pub manager: Option<String>,
    pub status: PlanStatus,
    pub note: Option<String>,
    pub total_weight: u32,
    pub progress: String,
    pub goals: Vec<GoalView>,
    pub reviews: Vec<ReviewView>,
    pub can_edit: bool,
    pub can_decide: bool,
    pub can_check_in: bool,
}

#[derive(Serialize)]
pub struct CycleOption {
    pub id: u64,
    pub name: String,
    pub status: CycleStatus,
}

impl From<&Cycle> for CycleOption {
    fn from(cycle: &Cycle) -> Self {
        Self {
            id: cycle.id,
            name: cycle.details.name.clone(),
            status: cycle.status,
        }
    }
}

/// A goal another may hang under.
#[derive(Serialize)]
pub struct ParentOption {
    pub id: u64,
    pub level: GoalLevel,
    pub department: Option<String>,
    pub title: String,
}

impl From<&Goal> for ParentOption {
    fn from(goal: &Goal) -> Self {
        Self {
            id: goal.id,
            level: goal.level,
            department: goal.department.clone(),
            title: goal.title.clone(),
        }
    }
}

#[derive(Serialize)]
pub struct PersonOption {
    pub id: u64,
    pub name: String,
    pub number: String,
}

impl From<Person> for PersonOption {
    fn from(person: Person) -> Self {
        Self {
            id: person.id,
            name: person.name,
            number: person.number,
        }
    }
}

#[derive(Serialize)]
pub struct ProposalView {
    pub id: u64,
    pub name: String,
    pub status: ProposalStatus,
}

impl ProposalView {
    pub fn of(proposal: &PeerProposal, people: &People) -> Self {
        Self {
            id: proposal.id,
            name: name_of(people, Some(proposal.peer_employee_id)).unwrap_or_default(),
            status: proposal.status,
        }
    }
}

/// One person's proposals, for whoever may answer them.
#[derive(Serialize)]
pub struct TeamProposals {
    pub employee_id: u64,
    pub name: String,
    pub manager: Option<String>,
    pub proposals: Vec<ProposalView>,
}

impl TeamProposals {
    pub fn of(participant: &Participant, proposals: &[PeerProposal], people: &People) -> Self {
        Self {
            employee_id: participant.employee_id,
            name: name_of(people, Some(participant.employee_id)).unwrap_or_default(),
            manager: name_of(people, participant.manager_employee_id),
            proposals: proposals.iter().map(|one| ProposalView::of(one, people)).collect(),
        }
    }
}

/// One review a person is asked for, as it appears in their list.
#[derive(Serialize)]
pub struct ReviewTask {
    pub id: u64,
    pub employee_id: u64,
    pub name: String,
    pub relation: Relation,
    pub submitted: bool,
    /// A draft was kept.
    pub started: bool,
}

impl ReviewTask {
    pub fn of(assignment: &Assignment, people: &People) -> Self {
        Self {
            id: assignment.id,
            employee_id: assignment.subject_employee_id,
            name: name_of(people, Some(assignment.subject_employee_id)).unwrap_or_default(),
            relation: assignment.relation,
            submitted: assignment.submitted,
            started: !assignment.submitted && assignment.answers.is_some(),
        }
    }
}

/// What the reviewed person's manager is shown beside their form.
#[derive(Serialize)]
pub struct ReviewedGoals {
    pub status: PlanStatus,
    pub progress: String,
    pub goals: Vec<GoalView>,
}

/// How many of one person's reviews are in. Counts only.
#[derive(Serialize)]
pub struct CompletionView {
    pub employee_id: u64,
    pub name: String,
    pub own: Option<bool>,
    pub manager: Option<bool>,
    pub peers_sent: u32,
    pub peers: u32,
    pub subordinates_sent: u32,
    pub subordinates: u32,
}

impl CompletionView {
    pub fn of(employee_id: u64, counted: Completion, people: &People) -> Self {
        Self {
            employee_id,
            name: name_of(people, Some(employee_id)).unwrap_or_default(),
            own: counted.own,
            manager: counted.manager,
            peers_sent: counted.peers.0,
            peers: counted.peers.1,
            subordinates_sent: counted.subordinates.0,
            subordinates: counted.subordinates.1,
        }
    }
}

#[derive(Serialize)]
pub struct ShownGroupView {
    pub group: Group,
    pub responses: u32,
    pub score: Option<String>,
}

fn text(value: Option<Decimal>) -> Option<String> {
    value.map(|value| value.to_string())
}

fn shown(groups: &[ShownGroup]) -> Vec<ShownGroupView> {
    groups
        .iter()
        .map(|one| ShownGroupView {
            group: one.group,
            responses: one.responses,
            score: text(one.score),
        })
        .collect()
}

/// One person's kept result as whoever may calibrate or report it sees it.
#[derive(Serialize)]
pub struct ScoreRow {
    pub employee_id: u64,
    pub name: String,
    pub number: String,
    pub department: Option<String>,
    pub kpi: Option<String>,
    pub competency: Option<String>,
    pub raw_score: Option<String>,
    pub calibrated_score: Option<String>,
    pub final_score: Option<String>,
    /// What the manager gave.
    pub potential: Option<Level>,
    pub calibrated_potential: Option<Level>,
    pub final_potential: Option<Level>,
    pub box_number: Option<u8>,
    pub revision: u32,
    pub acknowledged_on: Option<String>,
    pub groups: Vec<ShownGroupView>,
}

impl ScoreRow {
    pub fn of(result: &ResultRecord, people: &People) -> Self {
        let person = people.get(&result.employee_id);

        Self {
            employee_id: result.employee_id,
            name: person.map(|one| one.name.clone()).unwrap_or_default(),
            number: person.map(|one| one.number.clone()).unwrap_or_default(),
            department: result.department.clone(),
            kpi: text(result.kpi),
            competency: text(result.competency),
            raw_score: text(result.raw),
            calibrated_score: text(result.calibrated_score),
            final_score: text(result.final_score()),
            potential: result.potential,
            calibrated_potential: result.calibrated_potential,
            final_potential: result.final_potential(),
            // Fixed once published; before that, what it would be now.
            box_number: if result.published_on.is_some() {
                result.box_number
            } else {
                policies::nine_box(result.final_score(), result.final_potential())
            },
            revision: result.revision,
            acknowledged_on: result.acknowledged_on.map(|day| day.to_string()),
            groups: shown(&result.sheet.groups),
        }
    }
}

/// Rows by name, for a manager's team without what each kind of rater gave: a team's map and
/// report need the outcome only.
pub fn team_rows(results: &[ResultRecord], people: &People, company: bool) -> Vec<ScoreRow> {
    let mut rows = score_rows(results, people);
    if !company {
        rows.iter_mut().for_each(|one| one.groups.clear());
    }

    rows
}

/// Rows by name.
pub fn score_rows(results: &[ResultRecord], people: &People) -> Vec<ScoreRow> {
    let mut rows: Vec<ScoreRow> = results.iter().map(|one| ScoreRow::of(one, people)).collect();
    rows.sort_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then(left.employee_id.cmp(&right.employee_id))
    });

    rows
}

#[derive(Serialize)]
pub struct GroupMeanView {
    pub group: Group,
    pub score: String,
}

#[derive(Serialize)]
pub struct CommentView {
    pub group: Group,
    pub text: String,
}

#[derive(Serialize)]
pub struct CompetencyResultView {
    pub competency_id: u64,
    pub name: String,
    pub score: Option<String>,
    pub groups: Vec<GroupMeanView>,
    pub comments: Vec<CommentView>,
}

fn comments(written: Vec<(Group, String)>) -> Vec<CommentView> {
    written
        .into_iter()
        .map(|(group, text)| CommentView { group, text })
        .collect()
}

fn competency_views(competencies: Vec<CompetencyResult>) -> Vec<CompetencyResultView> {
    competencies
        .into_iter()
        .map(|one| CompetencyResultView {
            competency_id: one.competency_id,
            name: one.name,
            score: text(one.score),
            groups: one
                .groups
                .into_iter()
                .map(|(group, score)| GroupMeanView {
                    group,
                    score: score.to_string(),
                })
                .collect(),
            comments: comments(one.comments),
        })
        .collect()
}

/// One change of the committee, with its reason.
#[derive(Serialize)]
pub struct HistoryView {
    pub by: String,
    pub made_on: String,
    pub score_before: Option<String>,
    pub score_after: Option<String>,
    pub potential_before: Option<Level>,
    pub potential_after: Option<Level>,
    pub reason: String,
}

pub fn history(changes: Vec<Calibration>, people: &People) -> Vec<HistoryView> {
    changes
        .into_iter()
        .map(|one| HistoryView {
            by: name_of(people, Some(one.by_employee_id)).unwrap_or_default(),
            made_on: one.made_on.to_string(),
            score_before: text(one.score_before),
            score_after: text(one.score_after),
            potential_before: one.potential_before,
            potential_after: one.potential_after,
            reason: one.reason,
        })
        .collect()
}

/// Everything kept of one person, for whoever keeps performance.
#[derive(Serialize)]
pub struct SheetView {
    pub employee: ScoreRow,
    pub competencies: Vec<CompetencyResultView>,
    pub summaries: Vec<CommentView>,
    pub history: Vec<HistoryView>,
    pub response: Option<String>,
}

impl SheetView {
    pub fn of(result: ResultRecord, changes: Vec<Calibration>, people: &People) -> Self {
        Self {
            employee: ScoreRow::of(&result, people),
            history: history(changes, people),
            response: result.response,
            competencies: competency_views(result.sheet.competencies),
            summaries: comments(result.sheet.summaries),
        }
    }
}

/// What a person is given of their own published result: no potential, no box, no reasons.
#[derive(Serialize)]
pub struct MyResultView {
    pub final_score: Option<String>,
    pub kpi: Option<String>,
    pub competency: Option<String>,
    /// The committee moved the score from what was computed.
    pub calibrated: bool,
    pub published_on: Option<String>,
    pub acknowledged_on: Option<String>,
    pub response: Option<String>,
    pub groups: Vec<ShownGroupView>,
    pub competencies: Vec<CompetencyResultView>,
    pub summaries: Vec<CommentView>,
}

impl From<ResultRecord> for MyResultView {
    fn from(result: ResultRecord) -> Self {
        Self {
            final_score: text(result.final_score()),
            kpi: text(result.kpi),
            competency: text(result.competency),
            calibrated: result.calibrated_score.is_some_and(|score| Some(score) != result.raw),
            published_on: result.published_on.map(|day| day.to_string()),
            acknowledged_on: result.acknowledged_on.map(|day| day.to_string()),
            groups: shown(&result.sheet.groups),
            response: result.response,
            competencies: competency_views(result.sheet.competencies),
            summaries: comments(result.sheet.summaries),
        }
    }
}

/// A report's potential as their manager sees it while reviews are open.
#[derive(Serialize)]
pub struct PotentialRow {
    pub employee_id: u64,
    pub name: String,
    /// Only what this account gave.
    pub potential: Option<Level>,
    /// An earlier manager gave one, which is not shown.
    pub given_by_another: bool,
}

#[derive(Serialize)]
pub struct MemberOfCommittee {
    pub employee_id: u64,
    pub name: String,
    pub departments: Option<Vec<String>>,
}

pub fn committee_rows(members: Vec<CommitteeMember>, people: &People) -> Vec<MemberOfCommittee> {
    members
        .into_iter()
        .map(|one| MemberOfCommittee {
            employee_id: one.employee_id,
            name: name_of(people, Some(one.employee_id)).unwrap_or_default(),
            departments: one.departments,
        })
        .collect()
}

#[derive(Serialize)]
pub struct DistributionView {
    pub department: Option<String>,
    pub scored: u32,
    pub unscored: u32,
    pub average_raw: Option<String>,
    pub average_final: Option<String>,
    pub low: u32,
    pub medium: u32,
    pub high: u32,
}

impl From<DistributionRow> for DistributionView {
    fn from(row: DistributionRow) -> Self {
        Self {
            department: row.department,
            scored: row.scored,
            unscored: row.unscored,
            average_raw: text(row.average_raw),
            average_final: text(row.average_final),
            low: row.low,
            medium: row.medium,
            high: row.high,
        }
    }
}

/// A difference in ten-thousandths, with its sign.
fn signed(difference: i64) -> String {
    let size = Decimal::from_raw(difference.saturating_abs());
    match difference.signum() {
        1 => format!("+{size}"),
        -1 => format!("-{size}"),
        _ => size.to_string(),
    }
}

#[derive(Serialize)]
pub struct GapView {
    pub manager_employee_id: u64,
    pub name: String,
    pub rated: u32,
    pub average: String,
    pub from_company: String,
    pub self_gap: Option<String>,
}

#[derive(Serialize)]
pub struct GoalReportView {
    pub department: Option<String>,
    pub participants: u32,
    pub with_goals: u32,
    pub approved: u32,
    pub progress: Option<String>,
}

#[derive(Serialize)]
pub struct ReviewReportView {
    pub department: Option<String>,
    pub participants: u32,
    pub self_asked: u32,
    pub self_sent: u32,
    pub manager_asked: u32,
    pub manager_sent: u32,
    pub acknowledged: u32,
}

#[derive(Serialize)]
pub struct ResponseView {
    pub relation: Relation,
    pub asked: u32,
    pub sent: u32,
    pub rate: Option<String>,
}

#[derive(Serialize)]
pub struct ActionReportView {
    pub owner_employee_id: u64,
    pub name: String,
    pub open: u32,
    pub overdue: u32,
    pub oldest_open_days: Option<u32>,
    pub done: u32,
    pub done_late: u32,
}

/// The reports of one cycle. A part the person may not see, or that has no figures yet, is absent.
#[derive(Serialize, Default)]
pub struct Reports {
    pub goals: Vec<GoalReportView>,
    pub reviews: Vec<ReviewReportView>,
    pub responses: Option<Vec<ResponseView>>,
    pub distribution: Option<Vec<DistributionView>>,
    pub gaps: Option<Vec<GapView>>,
    pub results: Option<Vec<ScoreRow>>,
}

impl Reports {
    pub fn goals(rows: Vec<GoalRow>) -> Vec<GoalReportView> {
        rows.into_iter()
            .map(|row| GoalReportView {
                department: row.department,
                participants: row.participants,
                with_goals: row.with_goals,
                approved: row.approved,
                progress: text(row.progress),
            })
            .collect()
    }

    pub fn reviews(rows: Vec<ReviewRow>) -> Vec<ReviewReportView> {
        rows.into_iter()
            .map(|row| ReviewReportView {
                department: row.department,
                participants: row.participants,
                self_asked: row.self_asked,
                self_sent: row.self_sent,
                manager_asked: row.manager_asked,
                manager_sent: row.manager_sent,
                acknowledged: row.acknowledged,
            })
            .collect()
    }

    pub fn responses(rows: Vec<ResponseRow>) -> Vec<ResponseView> {
        rows.into_iter()
            .map(|row| ResponseView {
                relation: row.relation,
                asked: row.asked,
                sent: row.sent,
                rate: text(row.rate),
            })
            .collect()
    }

    pub fn gaps(rows: Vec<GapRow>, people: &People) -> Vec<GapView> {
        let mut views: Vec<GapView> = rows
            .into_iter()
            .map(|row| GapView {
                manager_employee_id: row.manager_employee_id,
                name: name_of(people, Some(row.manager_employee_id)).unwrap_or_default(),
                rated: row.rated,
                average: row.average.to_string(),
                from_company: signed(row.from_company),
                self_gap: row.self_gap.map(signed),
            })
            .collect();
        views.sort_by(|left, right| left.name.cmp(&right.name));

        views
    }
}

pub fn action_rows(rows: Vec<ActionRow>, people: &People) -> Vec<ActionReportView> {
    let mut views: Vec<ActionReportView> = rows
        .into_iter()
        .map(|row| ActionReportView {
            owner_employee_id: row.owner_employee_id,
            name: name_of(people, Some(row.owner_employee_id)).unwrap_or_default(),
            open: row.open,
            overdue: row.overdue,
            oldest_open_days: row.oldest_open_days,
            done: row.done,
            done_late: row.done_late,
        })
        .collect();
    views.sort_by(|left, right| left.name.cmp(&right.name));

    views
}

const BOXES: [&str; 9] = [
    "Perlu pembinaan",
    "Pekerja andal",
    "Ahli di bidangnya",
    "Belum konsisten",
    "Pemain inti",
    "Berkinerja tinggi",
    "Teka-teki",
    "Calon bintang",
    "Bintang",
];

fn level_word(level: Option<Level>) -> String {
    match level {
        Some(Level::Low) => "Rendah",
        Some(Level::Medium) => "Sedang",
        Some(Level::High) => "Tinggi",
        None => "",
    }
    .to_owned()
}

fn relation_word(relation: Relation) -> &'static str {
    match relation {
        Relation::Own => "Diri sendiri",
        Relation::Manager => "Atasan",
        Relation::Peer => "Rekan",
        Relation::Subordinate => "Bawahan",
    }
}

/// A report as the rows of a CSV file, headings first. Every text a person typed goes through
/// `safe_cell`.
pub fn report_rows(section: &str, reports: &Reports, actions: &[ActionReportView]) -> Option<Vec<Vec<String>>> {
    let department = |name: &Option<String>| safe_cell(name.as_deref().unwrap_or("Tanpa departemen"));
    let or_blank = |value: &Option<String>| value.clone().unwrap_or_default();
    let count = |value: u32| value.to_string();
    let heading = |names: &[&str]| names.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>();
    let mut rows = Vec::new();
    match section {
        "goals" => {
            rows.push(heading(&[
                "Departemen",
                "Peserta",
                "Punya target",
                "Target disetujui",
                "Rata-rata capaian (%)",
            ]));
            rows.extend(reports.goals.iter().map(|one| {
                vec![
                    department(&one.department),
                    count(one.participants),
                    count(one.with_goals),
                    count(one.approved),
                    or_blank(&one.progress),
                ]
            }));
        }
        "reviews" => {
            rows.push(heading(&[
                "Departemen",
                "Peserta",
                "Penilaian diri terkirim",
                "Penilaian diri diminta",
                "Penilaian atasan terkirim",
                "Penilaian atasan diminta",
                "Hasil diakui",
            ]));
            rows.extend(reports.reviews.iter().map(|one| {
                vec![
                    department(&one.department),
                    count(one.participants),
                    count(one.self_sent),
                    count(one.self_asked),
                    count(one.manager_sent),
                    count(one.manager_asked),
                    count(one.acknowledged),
                ]
            }));
        }
        "responses" => {
            rows.push(heading(&["Penilai", "Diminta", "Mengirim", "Tingkat respons (%)"]));
            rows.extend(reports.responses.as_ref()?.iter().map(|one| {
                vec![
                    relation_word(one.relation).to_owned(),
                    count(one.asked),
                    count(one.sent),
                    or_blank(&one.rate),
                ]
            }));
        }
        "distribution" => {
            rows.push(heading(&[
                "Departemen",
                "Berskor",
                "Tanpa skor",
                "Rata-rata mentah",
                "Rata-rata akhir",
                "Rendah",
                "Sedang",
                "Tinggi",
            ]));
            rows.extend(reports.distribution.as_ref()?.iter().map(|one| {
                vec![
                    department(&one.department),
                    count(one.scored),
                    count(one.unscored),
                    or_blank(&one.average_raw),
                    or_blank(&one.average_final),
                    count(one.low),
                    count(one.medium),
                    count(one.high),
                ]
            }));
        }
        "gaps" => {
            rows.push(heading(&[
                "Atasan",
                "Bawahan dinilai",
                "Rata-rata nilai atasan",
                "Selisih dari rata-rata perusahaan",
                "Selisih nilai diri dan atasan",
            ]));
            // The signs are written here, not typed by anyone, so they stay numbers.
            rows.extend(reports.gaps.as_ref()?.iter().map(|one| {
                vec![
                    safe_cell(&one.name),
                    count(one.rated),
                    one.average.clone(),
                    one.from_company.clone(),
                    or_blank(&one.self_gap),
                ]
            }));
        }
        "results" => {
            rows.push(heading(&[
                "Nama",
                "Nomor",
                "Departemen",
                "Skor target",
                "Skor kompetensi",
                "Skor mentah",
                "Skor akhir",
                "Potensi",
                "Kotak 9-box",
                "Diakui pada",
            ]));
            rows.extend(reports.results.as_ref()?.iter().map(|one| {
                vec![
                    safe_cell(&one.name),
                    safe_cell(&one.number),
                    department(&one.department),
                    or_blank(&one.kpi),
                    or_blank(&one.competency),
                    or_blank(&one.raw_score),
                    or_blank(&one.final_score),
                    level_word(one.final_potential),
                    one.box_number
                        .and_then(|number| BOXES.get(usize::from(number).checked_sub(1)?))
                        .map(|name| (*name).to_owned())
                        .unwrap_or_default(),
                    or_blank(&one.acknowledged_on),
                ]
            }));
        }
        "actions" => {
            rows.push(heading(&[
                "Pemilik",
                "Berjalan",
                "Terlambat",
                "Umur tertua (hari)",
                "Selesai",
                "Selesai terlambat",
            ]));
            rows.extend(actions.iter().map(|one| {
                vec![
                    safe_cell(&one.name),
                    count(one.open),
                    count(one.overdue),
                    one.oldest_open_days.map(|days| days.to_string()).unwrap_or_default(),
                    count(one.done),
                    count(one.done_late),
                ]
            }));
        }
        _ => return None,
    }

    Some(rows)
}

/// Someone a meeting can be made with.
#[derive(Serialize)]
pub struct CounterpartOption {
    pub id: u64,
    pub name: String,
    pub number: String,
    /// Which of the two the person asking would be.
    pub side: Side,
}

impl From<Counterpart> for CounterpartOption {
    fn from(one: Counterpart) -> Self {
        Self {
            id: one.person.id,
            name: one.person.name,
            number: one.person.number,
            side: one.side,
        }
    }
}

#[derive(Serialize)]
pub struct ActionView {
    pub id: u64,
    pub meeting_id: u64,
    pub owner_id: u64,
    pub owner: String,
    pub mine: bool,
    pub title: String,
    pub due_on: String,
    pub status: ActionStatus,
    pub done_on: Option<String>,
    pub overdue: bool,
}

impl ActionView {
    pub fn of(item: &ActionItem, me: u64, today: Date, people: &People) -> Self {
        Self {
            id: item.id,
            meeting_id: item.meeting_id,
            owner_id: item.owner_employee_id,
            owner: name_of(people, Some(item.owner_employee_id)).unwrap_or_default(),
            mine: item.owner_employee_id == me,
            title: item.title.clone(),
            due_on: item.due_on.to_string(),
            status: item.status,
            done_on: item.done_on.map(|day| day.to_string()),
            overdue: item.status == ActionStatus::Open && item.due_on < today,
        }
    }
}

/// One meeting in the list.
#[derive(Serialize)]
pub struct MeetingRow {
    pub id: u64,
    pub with: String,
    /// Which of the two the person looking is.
    pub side: Side,
    pub scheduled_on: String,
    pub scheduled_time: Option<String>,
    pub status: MeetingStatus,
    pub open_actions: usize,
}

impl MeetingRow {
    pub fn of(listed: &Listed, people: &People) -> Self {
        let meeting = &listed.meeting;

        Self {
            id: meeting.id,
            with: name_of(people, Some(meeting.counterpart(listed.side))).unwrap_or_default(),
            side: listed.side,
            scheduled_on: meeting.content.scheduled_on.to_string(),
            scheduled_time: meeting.content.scheduled_time.clone(),
            status: meeting.status,
            open_actions: listed
                .items
                .iter()
                .filter(|item| item.status == ActionStatus::Open)
                .count(),
        }
    }
}

/// What both of a meeting see of it. The private note is not part of it.
#[derive(Serialize)]
pub struct MeetingView {
    pub id: u64,
    pub side: Side,
    pub manager: PersonName,
    pub report: PersonName,
    pub scheduled_on: String,
    pub scheduled_time: Option<String>,
    pub status: MeetingStatus,
    pub agenda: String,
    pub shared_notes: String,
    pub revision: u32,
    /// Whether agenda, notes and action items may still be written.
    pub writable: bool,
    pub paired: bool,
}

#[derive(Serialize)]
pub struct PersonName {
    pub id: u64,
    pub name: String,
}

impl MeetingView {
    pub fn of(opened: &Opened, people: &People) -> Self {
        let meeting: &Meeting = &opened.meeting;
        let person = |id: u64| PersonName {
            id,
            name: name_of(people, Some(id)).unwrap_or_default(),
        };

        Self {
            id: meeting.id,
            side: opened.side,
            manager: person(meeting.manager_employee_id),
            report: person(meeting.report_employee_id),
            scheduled_on: meeting.content.scheduled_on.to_string(),
            scheduled_time: meeting.content.scheduled_time.clone(),
            status: meeting.status,
            agenda: meeting.content.agenda.clone(),
            shared_notes: meeting.content.shared_notes.clone(),
            revision: meeting.revision,
            writable: opened.paired && meeting.status != MeetingStatus::Cancelled,
            paired: opened.paired,
        }
    }
}

#[derive(Serialize)]
pub struct FeedbackView {
    pub id: u64,
    pub author: String,
    pub recipient: String,
    pub visibility: Visibility,
    pub body: String,
    pub given_on: String,
    pub removable: bool,
}

impl FeedbackView {
    pub fn of(feedback: Feedback, sub: &str, manages: bool, people: &People) -> Self {
        let removable = feedback.author_sub == sub || (manages && feedback.visibility == Visibility::Company);

        Self {
            id: feedback.id,
            author: name_of(people, Some(feedback.author_employee_id)).unwrap_or_default(),
            recipient: name_of(people, Some(feedback.recipient_employee_id)).unwrap_or_default(),
            visibility: feedback.visibility,
            body: feedback.body,
            given_on: feedback.given_on.to_string(),
            removable,
        }
    }
}
