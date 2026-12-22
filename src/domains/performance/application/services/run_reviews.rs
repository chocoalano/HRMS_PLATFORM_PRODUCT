//! Reviews from their opening to their close: who is asked, the form each reviewer fills, and what
//! happens when it is sent. What a peer or subordinate sends leaves their assignment at once, for a
//! row that says nothing of them; the audit trail and the outbox hear only that someone sent one.

use std::collections::{BTreeMap, HashMap, HashSet};

use laravel::db;
use laravel::str;
use serde_json::json;

use super::manage_participants;
use super::manage_participants::people;
use super::manage_peers::reports_of;
use crate::domains::organization::{Person, manage_reporting};
use crate::domains::performance::application::ports::{Journal, Ports, Team};
use crate::domains::performance::domain::repositories::{CycleRepository, GoalRepository, ReviewRepository};
use crate::domains::performance::domain::{
    Answers, Assignment, AuditAction, AuditEntry, Cycle, CycleCompetency, CycleRefusal, CycleStatus, Goal,
    NewAssignment, Participant, ProposalStatus, REVIEW_SUBMITTED, Relation, Response, ReviewRefusal, policies,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, ReviewRefusal>>;

/// Where a reviewer finds what they are asked to fill in.
pub(super) const REVIEWS_LINK: &str = "/performance/my-reviews";

fn notice_key(cycle_id: u64, reviewer: u64) -> String {
    format!("performance:review:{cycle_id}:{reviewer}")
}

/// Says to this reviewer, under `key`, that there is something to fill in.
async fn ask(
    ports: &impl Ports,
    tenant: &Tenant,
    cycle: &Cycle,
    reviewer: u64,
    key: &str,
    people: &HashMap<u64, Person>,
) -> laravel::Result<()> {
    let Some(account) = people
        .get(&reviewer)
        .filter(|person| person.here())
        .and_then(|person| person.user_id)
    else {
        return Ok(());
    };
    let title = format!("Penilaian kinerja {} dibuka. Isi penilaian Anda.", cycle.details.name);
    let link = format!("{REVIEWS_LINK}?cycle={}", cycle.id);

    ports.team().notify(tenant, account, key, &title, Some(&link)).await
}

/// Marks what this reviewer was told of the cycle's reviews, and each reminder, as dealt with.
async fn settle(ports: &impl Ports, tenant: &Tenant, cycle: &Cycle, reviewer: u64) -> laravel::Result<()> {
    ports.team().settle_under(tenant, &notice_key(cycle.id, reviewer)).await
}

/// Writes who reviews whom, from the reporting lines of today and the peers approved. The list is
/// fixed here. Call it in the transaction that opens reviews, while it holds the cycle.
pub(super) async fn open(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    cycle: &Cycle,
) -> laravel::Result<Result<(), CycleRefusal>> {
    let scope = TenantScope::of(tenant);
    let participants = manage_participants::current(ports, tenant, cycle).await?;
    let people = people(ports, scope).await?;
    let here = |participant: &Participant| people.get(&participant.employee_id).filter(|person| person.here());
    if cycle.details.settings.competency_weight > 0 {
        let chosen = ports.cycles().competencies(scope, cycle.id).await?;
        let lacking = participants.iter().filter(|one| here(one).is_some()).any(|one| {
            policies::competencies_for(one.department.as_deref(), one.position.as_deref(), &chosen).is_empty()
        });
        if lacking {
            return Ok(Err(CycleRefusal::MissingCompetencies));
        }
    }
    let lines = manage_reporting::lines(ports.organization(), scope).await?;
    let proposals = ports.reviews().proposals(scope, cycle.id).await?;
    let mut reviewers = Vec::new();
    let mut written = 0usize;
    for participant in &participants {
        let Some(subject) = here(participant) else {
            continue;
        };
        let manager = participant.manager_employee_id.and_then(|id| people.get(&id));
        let reports = reports_of(&lines, &people, subject.id);
        let peers: Vec<&Person> = proposals
            .iter()
            .filter(|one| one.subject_employee_id == subject.id && one.status == ProposalStatus::Approved)
            .filter_map(|one| people.get(&one.peer_employee_id))
            .collect();
        let weights = &cycle.details.settings.relation_weights;
        let raters = policies::raters(subject, manager, &reports, &peers, weights);
        if !raters.is_empty() {
            ports.cycles().mark_asked_at_opening(scope, participant.id).await?;
        }
        for (reviewer, relation) in raters {
            let new = NewAssignment {
                subject_employee_id: subject.id,
                reviewer_employee_id: reviewer,
                relation,
            };
            ports.reviews().add_assignment(scope, cycle.id, new).await?;
            reviewers.push(reviewer);
            written += 1;
        }
    }
    reviewers.sort_unstable();
    reviewers.dedup();
    for reviewer in reviewers {
        let key = notice_key(cycle.id, reviewer);
        ask(ports, tenant, cycle, reviewer, &key, &people).await?;
    }
    let entry = AuditEntry {
        action: AuditAction::ReviewsOpened,
        subject: format!("performance_cycle:{}", cycle.id),
        meta: json!({ "cycle_id": cycle.id, "assignments": written }),
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;

    Ok(Ok(()))
}

/// Ends reviews: drafts never sent are emptied and nothing waits any more. Call it in the
/// transaction that moves the cycle on.
pub(super) async fn close(ports: &impl Ports, tenant: &Tenant, actor: &User, cycle: &Cycle) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let mut reviewers: Vec<u64> = ports
        .reviews()
        .assignments(scope, cycle.id)
        .await?
        .iter()
        .map(|one| one.reviewer_employee_id)
        .collect();
    reviewers.sort_unstable();
    reviewers.dedup();
    for reviewer in reviewers {
        settle(ports, tenant, cycle, reviewer).await?;
    }
    ports.reviews().discard_drafts(scope, cycle.id).await?;
    let entry = AuditEntry {
        action: AuditAction::ReviewsClosed,
        subject: format!("performance_cycle:{}", cycle.id),
        meta: json!({ "cycle_id": cycle.id }),
    };

    ports.journal().audit(tenant, Some(actor), entry).await
}

/// Who should review the person as their manager, if anyone should.
fn wanted_manager(cycle: &Cycle, participant: &Participant, people: &HashMap<u64, Person>) -> Option<u64> {
    participant.manager_employee_id.filter(|manager| {
        cycle.details.settings.relation_weights.manager > 0
            && *manager != participant.employee_id
            && people.get(manager).is_some_and(Person::here)
    })
}

/// Whether the manager review of someone reviewed at opening is not where it belongs today: with
/// someone who no longer manages them, or with nobody while their manager could write it.
pub(super) fn behind(
    cycle: &Cycle,
    participant: &Participant,
    people: &HashMap<u64, Person>,
    assignments: &[Assignment],
) -> bool {
    let theirs: Vec<&Assignment> = assignments
        .iter()
        .filter(|one| one.subject_employee_id == participant.employee_id && one.relation == Relation::Manager)
        .collect();
    // Someone nobody was asked about when reviews opened is not reviewed now either, and what was
    // sent stays as it was.
    if !participant.asked_at_opening || theirs.iter().any(|one| one.submitted) {
        return false;
    }
    let wanted = wanted_manager(cycle, participant, people);
    let stray = theirs.iter().any(|one| Some(one.reviewer_employee_id) != wanted);
    let missing = wanted.is_some_and(|manager| theirs.iter().all(|one| one.reviewer_employee_id != manager))
        && people.get(&participant.employee_id).is_some_and(Person::here);

    stray || missing
}

/// While reviews are open, an unsent manager review moves to the manager of today, without the old
/// one's draft; one already sent stays as it was. Call it in a transaction.
pub(super) async fn follow_manager(
    ports: &impl Ports,
    tenant: &Tenant,
    cycle_id: u64,
    participant: &Participant,
    people: &HashMap<u64, Person>,
) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    ports.cycles().lock(scope, cycle_id).await?;
    let Some(cycle) = ports.cycles().find(scope, cycle_id).await? else {
        return Ok(());
    };
    if !cycle.status.takes_reviews() {
        return Ok(());
    }
    let all = ports.reviews().assignments(scope, cycle_id).await?;
    if !behind(&cycle, participant, people, &all) {
        return Ok(());
    }
    let subject = participant.employee_id;
    let wanted = wanted_manager(&cycle, participant, people);
    let mut kept = false;
    for one in all
        .iter()
        .filter(|one| one.subject_employee_id == subject && one.relation == Relation::Manager)
    {
        if Some(one.reviewer_employee_id) == wanted {
            kept = true;
            continue;
        }
        ports.reviews().remove_assignment(scope, one.id).await?;
        let owes_more = all.iter().any(|other| {
            other.id != one.id && other.reviewer_employee_id == one.reviewer_employee_id && !other.submitted
        });
        if !owes_more {
            settle(ports, tenant, &cycle, one.reviewer_employee_id).await?;
        }
    }
    let here = people.get(&subject).is_some_and(Person::here);
    if let Some(manager) = wanted.filter(|_| !kept && here) {
        let new = NewAssignment {
            subject_employee_id: subject,
            reviewer_employee_id: manager,
            relation: Relation::Manager,
        };
        ports.reviews().add_assignment(scope, cycle_id, new).await?;
        // They may have been told of the cycle's reviews already, and are told of this one too.
        settle(ports, tenant, &cycle, manager).await?;
        let key = format!("{}:moved:{}", notice_key(cycle.id, manager), str::uuid());
        ask(ports, tenant, &cycle, manager, &key, people).await?;
    }
    let entry = AuditEntry {
        action: AuditAction::ReviewerChanged,
        subject: format!("performance_cycle:{cycle_id}"),
        meta: json!({ "cycle_id": cycle_id, "employee_id": subject, "to": wanted }),
    };

    ports.journal().audit(tenant, None, entry).await
}

/// The cycles whose reviews have opened in which this person has something to review, the newest
/// first. Managers are brought up to date first, so that a new one finds theirs.
pub async fn cycles_for(ports: &impl Ports, tenant: &Tenant, reviewer: u64) -> laravel::Result<Vec<Cycle>> {
    let scope = TenantScope::of(tenant);
    let cycles = ports.cycles().list(scope).await?;
    for cycle in cycles.iter().filter(|cycle| cycle.status.takes_reviews()) {
        manage_participants::current(ports, tenant, cycle).await?;
    }
    let asked: HashSet<u64> = ports
        .reviews()
        .cycles_asking(scope, reviewer)
        .await?
        .into_iter()
        .collect();

    Ok(cycles
        .into_iter()
        .filter(|cycle| cycle.status.takes_reviews() || cycle.status.reviews_closed())
        .filter(|cycle| asked.contains(&cycle.id))
        .collect())
}

/// What this person has to review in a cycle.
pub async fn mine(
    ports: &impl Ports,
    scope: TenantScope,
    cycle_id: u64,
    reviewer: u64,
) -> laravel::Result<Vec<Assignment>> {
    ports.reviews().of_reviewer(scope, cycle_id, reviewer).await
}

/// One review as its reviewer works on it.
pub struct Form {
    pub cycle: Cycle,
    pub assignment: Assignment,
    pub competencies: Vec<CycleCompetency>,
    /// The person's goals and their weighted achievement, for their manager.
    pub goals: Option<(Participant, Vec<Goal>)>,
    /// What the person said of themselves, for their manager once it was sent.
    pub self_assessment: Option<Answers>,
}

/// The assignment, when it is this reviewer's, with the participant under today's manager. It moves
/// with a change of manager first, so that someone no longer asked finds nothing.
async fn held(
    ports: &impl Ports,
    tenant: &Tenant,
    reviewer: u64,
    assignment_id: u64,
) -> Done<(Cycle, Participant, Assignment)> {
    let scope = TenantScope::of(tenant);
    let mine = |found: Option<Assignment>| found.filter(|one| one.reviewer_employee_id == reviewer);
    let Some(found) = mine(ports.reviews().assignment(scope, assignment_id).await?) else {
        return Ok(Err(ReviewRefusal::Unknown));
    };
    let Some(cycle) = ports.cycles().find(scope, found.cycle_id).await? else {
        return Ok(Err(ReviewRefusal::Unknown));
    };
    let participant = manage_participants::current_one(ports, tenant, &cycle, found.subject_employee_id).await?;
    let (Some(participant), Some(assignment)) = (
        participant,
        mine(ports.reviews().assignment(scope, assignment_id).await?),
    ) else {
        return Ok(Err(ReviewRefusal::Unknown));
    };

    Ok(Ok((cycle, participant, assignment)))
}

fn competencies_of(participant: &Participant, chosen: &[CycleCompetency]) -> Vec<CycleCompetency> {
    policies::competencies_for(
        participant.department.as_deref(),
        participant.position.as_deref(),
        chosen,
    )
    .into_iter()
    .cloned()
    .collect()
}

/// The form of one review, for its reviewer alone: to anyone else there is nothing there. A draft is
/// given back only to the account that wrote it.
pub async fn form(ports: &impl Ports, tenant: &Tenant, user: &User, reviewer: u64, assignment_id: u64) -> Done<Form> {
    let scope = TenantScope::of(tenant);
    let (cycle, participant, mut assignment) = match held(ports, tenant, reviewer, assignment_id).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if !assignment.submitted && assignment.drafted_by.as_deref() != Some(user.sub.as_str()) {
        assignment.answers = None;
    }
    let chosen = ports.cycles().competencies(scope, cycle.id).await?;
    let competencies = competencies_of(&participant, &chosen);
    let (mut goals, mut self_assessment) = (None, None);
    // Only for whoever manages them now: a review sent before the line changed stays its author's,
    // and nothing more of the person is shown with it.
    if assignment.relation == Relation::Manager && participant.manager_employee_id == Some(reviewer) {
        let theirs = ports
            .goals()
            .of_employee(scope, cycle.id, participant.employee_id)
            .await?;
        self_assessment = ports
            .reviews()
            .assignments(scope, cycle.id)
            .await?
            .into_iter()
            .find(|one| {
                one.subject_employee_id == participant.employee_id && one.relation == Relation::Own && one.submitted
            })
            .and_then(|one| one.answers);
        goals = Some((participant, theirs));
    }

    Ok(Ok(Form {
        cycle,
        assignment,
        competencies,
        goals,
        self_assessment,
    }))
}

/// Keeps a draft, or sends the review when `submit` is set. What is sent cannot be changed.
pub async fn write(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    reviewer: u64,
    assignment_id: u64,
    answers: Answers,
    submit: bool,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let answers = policies::tidy_answers(answers);

    db::transaction(async |_| {
        let Some(found) = ports.reviews().assignment(scope, assignment_id).await? else {
            return Ok(Err(ReviewRefusal::Unknown));
        };
        if found.reviewer_employee_id != reviewer {
            return Ok(Err(ReviewRefusal::Unknown));
        }
        // Sending, and closing reviews, take turns: nothing arrives once results may be read.
        ports.cycles().lock(scope, found.cycle_id).await?;
        let (cycle, participant, assignment) = match held(ports, tenant, reviewer, assignment_id).await? {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if !cycle.status.takes_reviews() {
            return Ok(Err(ReviewRefusal::Closed));
        }
        if assignment.submitted {
            return Ok(Err(ReviewRefusal::Submitted));
        }
        let chosen = ports.cycles().competencies(scope, cycle.id).await?;
        let ids: Vec<u64> = competencies_of(&participant, &chosen)
            .iter()
            .map(|one| one.competency_id)
            .collect();
        if let Err(refusal) = policies::validate_answers(&answers, &ids, submit) {
            return Ok(Err(refusal));
        }
        if !submit {
            ports
                .reviews()
                .save_draft(scope, assignment.id, &answers, &user.sub)
                .await?;
            return Ok(Ok(()));
        }
        record_sent(ports, tenant, user, &cycle, &assignment, answers.clone()).await?;
        let waiting = mine(ports, scope, cycle.id, reviewer)
            .await?
            .iter()
            .any(|one| !one.submitted);
        if !waiting {
            settle(ports, tenant, &cycle, reviewer).await?;
        }

        Ok::<_, laravel::Error>(Ok(()))
    })
    .await
}

/// Keeps what was sent and notes that it was. For a peer or subordinate the answers move away from
/// the assignment, and neither the audit trail nor the outbox says who sent them or about whom.
async fn record_sent(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    cycle: &Cycle,
    assignment: &Assignment,
    answers: Answers,
) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let subject = format!("performance_cycle:{}", cycle.id);
    let (actor, meta) = if assignment.relation.anonymous() {
        let response = Response {
            relation: assignment.relation,
            answers,
        };
        ports
            .reviews()
            .add_anonymous(scope, cycle.id, assignment.subject_employee_id, response)
            .await?;
        ports.reviews().close_assignment(scope, assignment.id, None).await?;
        (None, json!({ "cycle_id": cycle.id }))
    } else {
        ports
            .reviews()
            .close_assignment(scope, assignment.id, Some(&answers))
            .await?;
        let meta = json!({
            "cycle_id": cycle.id,
            "employee_id": assignment.subject_employee_id,
            "relation": assignment.relation,
        });
        (Some(user), meta)
    };
    let entry = AuditEntry {
        action: AuditAction::ReviewSubmitted,
        subject: subject.clone(),
        meta: meta.clone(),
    };
    ports.journal().audit(tenant, actor, entry).await?;

    ports
        .journal()
        .publish(tenant, actor, REVIEW_SUBMITTED, &subject, meta)
        .await
}

/// How many of one person's reviewers have sent theirs. Counts only: who is missing among peers and
/// subordinates is not said, and nothing of what was sent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Completion {
    /// Sent or not; None when nobody was asked.
    pub own: Option<bool>,
    pub manager: Option<bool>,
    pub peers: (u32, u32),
    pub subordinates: (u32, u32),
}

/// The completion of every person reviewed in the cycle, by employee. Someone who left is no longer
/// waited for.
pub async fn completion(
    ports: &impl Ports,
    scope: TenantScope,
    cycle: &Cycle,
) -> laravel::Result<BTreeMap<u64, Completion>> {
    let mut found: BTreeMap<u64, Completion> = BTreeMap::new();
    if matches!(
        cycle.status,
        CycleStatus::Draft | CycleStatus::GoalSetting | CycleStatus::InProgress
    ) {
        return Ok(found);
    }
    let people = people(ports, scope).await?;
    for one in ports.reviews().assignments(scope, cycle.id).await? {
        if !one.submitted && !people.get(&one.reviewer_employee_id).is_some_and(Person::here) {
            continue;
        }
        let counted = found.entry(one.subject_employee_id).or_default();
        let sent = u32::from(one.submitted);
        match one.relation {
            Relation::Own => counted.own = Some(one.submitted),
            Relation::Manager => counted.manager = Some(counted.manager == Some(true) || one.submitted),
            Relation::Peer => counted.peers = (counted.peers.0 + sent, counted.peers.1 + 1),
            Relation::Subordinate => counted.subordinates = (counted.subordinates.0 + sent, counted.subordinates.1 + 1),
        }
    }

    Ok(found)
}
