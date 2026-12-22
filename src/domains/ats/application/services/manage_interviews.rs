//! Interviews and scorecards: arranging them, telling the interviewers, scoring, and what one
//! person may see of an application.

use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::time::civil::Date;
use serde_json::{Value, json};

use super::manage_candidates::{self, Download};
use super::manage_pipeline::{covered, person};
use crate::domains::ats::application::ports::{Journal, Ports, Team};
use crate::domains::ats::domain::repositories::{
    CandidateRepository, InterviewRepository, PipelineRepository, RequisitionRepository,
};
use crate::domains::ats::domain::{
    Application, AuditAction, AuditEntry, Candidate, CandidateStatus, Change, Criterion, INTERVIEW_CANCELLED,
    INTERVIEW_RESCHEDULED, INTERVIEW_SCHEDULED, Interview, Invite, MAX_INTERVIEWERS, Moved, NewInterview, NewScorecard,
    PipelineRefusal, Requisition, SCORECARD_SUBMITTED, Scorecard, Stage, StageChange, Viewer, calendar_file, clock,
    criteria, may_change, scored, visible_scores, weighted_score,
};
use crate::domains::organization::{People as _, Person, Ports as _};
use crate::shared::auth::User;
use crate::shared::tenancy::{self, Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, PipelineRefusal>>;

/// Where an interviewer's notices lead.
const MINE: &str = "/ats/my-interviews";

/// An interview as the form asks for it. The times are what the company's clocks show.
pub struct Scheduling {
    pub date: Date,
    pub starts: String,
    pub ends: String,
    pub place: String,
    pub note: String,
    pub criteria: Vec<Criterion>,
    pub interviewers: Vec<u64>,
    pub client_key: Option<String>,
}

/// An interview that was arranged, and who of its interviewers cannot score yet.
pub struct Scheduled {
    pub application_id: u64,
    pub interview_id: u64,
    /// The names of those without an account or the permission to score.
    pub unable: Vec<String>,
}

pub struct Submitting {
    /// One from 1 to 5 for each criterion, in their order.
    pub scores: Vec<u8>,
    pub note: String,
}

/// Who looks at an application: their employee record and what they hold.
#[derive(Clone, Copy, Debug)]
pub struct Looker {
    pub employee_id: Option<u64>,
    pub recruits: bool,
    pub evaluates: bool,
}

/// Everything about one application that the looker may see.
pub struct ApplicationFile {
    pub application: Application,
    pub candidate: Candidate,
    pub requisition: Requisition,
    pub stages: Vec<Stage>,
    pub history: Vec<StageChange>,
    /// Who is behind each step of the history, by their platform id. Read for recruiters only.
    pub actors: HashMap<String, String>,
    pub interviews: Vec<Interview>,
    /// The scorecards they may see.
    pub scorecards: Vec<Scorecard>,
    /// How many were handed in, seen or not.
    pub handed_in: usize,
    /// Whether their consent holds today.
    pub covered: bool,
}

/// One of an interviewer's interviews.
pub struct Mine {
    pub interview: Interview,
    pub candidate: Candidate,
    pub requisition: Requisition,
    pub scored: bool,
}

/// Someone who can be asked to interview, and whether they can score.
pub struct Panelist {
    pub person: Person,
    pub can_score: bool,
}

fn key(interview_id: u64, employee_id: u64) -> String {
    format!("ats:interview:{interview_id}:{employee_id}")
}

fn scorecard_key(interview_id: u64, employee_id: u64) -> String {
    format!("{}:scorecard", key(interview_id, employee_id))
}

async fn record(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    action: AuditAction,
    event: &'static str,
    interview_id: u64,
    payload: Value,
) -> laravel::Result<()> {
    let subject = format!("ats_interview:{interview_id}");
    let entry = AuditEntry {
        action,
        subject: subject.clone(),
        meta: payload.clone(),
    };
    ports.journal().audit(tenant, Some(user), entry).await?;

    ports
        .journal()
        .publish(tenant, Some(user), event, &subject, payload)
        .await
}

/// Who is still employed, by their employee id.
async fn staff(ports: &impl Ports, scope: TenantScope) -> laravel::Result<HashMap<u64, Person>> {
    Ok(ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .filter(|one| one.here())
        .map(|one| (one.id, one))
        .collect())
}

/// Everyone who can be asked, by name.
pub async fn panelists(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<Vec<Panelist>> {
    let evaluators = ports.team().evaluators(tenant).await?;
    let mut found: Vec<Panelist> = staff(ports, TenantScope::of(tenant))
        .await?
        .into_values()
        .map(|person| Panelist {
            can_score: person.user_id.is_some_and(|id| evaluators.contains(&id)),
            person,
        })
        .collect();
    found.sort_by(|a, b| (&a.person.name, a.person.id).cmp(&(&b.person.name, b.person.id)));

    Ok(found)
}

fn text(typed: &str) -> String {
    typed.replace('\0', "").trim().to_owned()
}

/// Where and when, checked: an end after the start, a place, and a note of reasonable length.
fn moment(date: Date, starts: &str, ends: &str, place: &str, note: &str) -> Done<Moved> {
    let (Some(starts), Some(ends)) = (clock(starts), clock(ends)) else {
        return Ok(Err(PipelineRefusal::BadTime));
    };
    if ends <= starts {
        return Ok(Err(PipelineRefusal::BadTime));
    }
    let zone = tenancy::zone::zone();
    let place = text(place);
    if place.is_empty() || place.chars().count() > 200 {
        return Ok(Err(PipelineRefusal::BadPlace));
    }
    let note = text(note);
    if note.chars().count() > 1000 {
        return Ok(Err(PipelineRefusal::BadNote));
    }

    Ok(Ok(Moved {
        starts_at: zone.instant(date.at(starts.0, starts.1, 0, 0))?,
        ends_at: zone.instant(date.at(ends.0, ends.1, 0, 0))?,
        place,
        note,
    }))
}

/// Arranges an interview for a running application and rings each interviewer's bell. A form sent
/// twice arranges one.
pub async fn schedule(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    application_id: u64,
    asked: Scheduling,
) -> Done<Scheduled> {
    let scope = TenantScope::of(tenant);
    let Moved {
        starts_at,
        ends_at,
        place,
        note,
    } = match moment(asked.date, &asked.starts, &asked.ends, &asked.place, &asked.note)? {
        Ok(moved) => moved,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let asked_criteria = match criteria(asked.criteria) {
        Ok(kept) => kept,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut seen = HashSet::new();
    let interviewers: Vec<u64> = asked.interviewers.into_iter().filter(|id| seen.insert(*id)).collect();
    if interviewers.is_empty() || interviewers.len() > MAX_INTERVIEWERS {
        return Ok(Err(PipelineRefusal::BadInterviewers));
    }
    let staff = staff(ports, scope).await?;
    let Some(panel) = interviewers
        .iter()
        .map(|id| staff.get(id))
        .collect::<Option<Vec<&Person>>>()
    else {
        return Ok(Err(PipelineRefusal::BadInterviewers));
    };
    let evaluators = ports.team().evaluators(tenant).await?;
    let can = |one: &Person| one.user_id.is_some_and(|id| evaluators.contains(&id));
    let unable: Vec<String> = panel
        .iter()
        .filter(|one| !can(one))
        .map(|one| one.name.clone())
        .collect();
    let today = tenancy::today();

    db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        if let Some(key) = &asked.client_key
            && let Some(made) = ports.interviews().by_client_key(scope, &user.sub, key).await?
        {
            return Ok(Ok(Scheduled {
                application_id: made.application_id,
                interview_id: made.id,
                unable: unable.clone(),
            }));
        }
        let Some(application) = ports.pipeline().application(scope, application_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        ports.requisitions().lock(scope, application.requisition_id).await?;
        let Some(requisition) = ports.requisitions().find(scope, application.requisition_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        if let Err(refusal) = may_change(requisition.status, Change::Forward) {
            return Ok(Err(refusal));
        }
        if !application.status.runs() {
            return Ok(Err(PipelineRefusal::Ended));
        }
        let Some(candidate) = person(ports, scope, application.candidate_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        if !covered(ports, scope, candidate.id, today).await? {
            return Ok(Err(PipelineRefusal::NoConsent));
        }
        let new = NewInterview {
            application_id,
            starts_at,
            ends_at,
            place: place.clone(),
            note: note.clone(),
            criteria: asked_criteria.clone(),
            interviewers: interviewers.clone(),
            client_key: asked.client_key.clone(),
            created_by_sub: user.sub.clone(),
        };
        let made = ports.interviews().add(scope, new).await?;
        let title = format!(
            "Anda diminta mewawancarai {} untuk {} pada {}",
            candidate.details.full_name,
            requisition.details.position_title,
            tenancy::stamp(starts_at)
        );
        for one in &panel {
            if let Some(account) = one.user_id {
                // Someone who may not score yet is told, but has nowhere to go.
                let link = can(one).then_some(MINE);
                ports
                    .team()
                    .notify(tenant, account, &key(made.id, one.id), &title, link)
                    .await?;
            }
        }
        let payload = json!({
            "interview_id": made.id,
            "application_id": application_id,
            "interviewer_ids": interviewers,
        });
        record(
            ports,
            tenant,
            user,
            AuditAction::InterviewScheduled,
            INTERVIEW_SCHEDULED,
            made.id,
            payload,
        )
        .await?;

        Ok(Ok(Scheduled {
            application_id,
            interview_id: made.id,
            unable: unable.clone(),
        }))
    })
    .await
}

/// Calls an interview off, which takes away what it let its interviewers see. One that has a
/// scorecard stays.
pub async fn call_off(ports: &impl Ports, tenant: &Tenant, user: &User, interview_id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        let Some(interview) = ports.interviews().find(scope, interview_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        if interview.cancelled_at.is_some() {
            return Ok(Ok(()));
        }
        if scored_at_all(ports, scope, &interview).await? {
            return Ok(Err(PipelineRefusal::Scored));
        }
        cancel(ports, tenant, user, &interview).await?;

        Ok(Ok(()))
    })
    .await
}

async fn scored_at_all(ports: &impl Ports, scope: TenantScope, interview: &Interview) -> laravel::Result<bool> {
    Ok(ports
        .interviews()
        .scorecards(scope, &[interview.application_id])
        .await?
        .iter()
        .any(|card| card.interview_id == interview.id))
}

/// Marks the interview called off and tells its interviewers. Call it in the transaction.
async fn cancel(ports: &impl Ports, tenant: &Tenant, user: &User, interview: &Interview) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    ports
        .interviews()
        .call_off(scope, interview.id, laravel::now().timestamp())
        .await?;
    let staff = staff(ports, scope).await?;
    let title = format!("Wawancara pada {} dibatalkan", tenancy::stamp(interview.starts_at));
    for &employee in &interview.interviewers {
        let asked = key(interview.id, employee);
        ports.team().settle(tenant, &asked).await?;
        if let Some(account) = staff.get(&employee).and_then(|one| one.user_id) {
            let told = format!("{asked}:cancelled");
            ports.team().notify(tenant, account, &told, &title, None).await?;
        }
    }
    let payload = json!({ "interview_id": interview.id, "application_id": interview.application_id });

    record(
        ports,
        tenant,
        user,
        AuditAction::InterviewCancelled,
        INTERVIEW_CANCELLED,
        interview.id,
        payload,
    )
    .await
}

/// Calls off the interviews of an application that are still to come and were not scored: it has
/// ended. Call it in the transaction that ends it, which holds the candidates lock.
pub(super) async fn call_off_coming(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    application_id: u64,
) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let now = laravel::now().timestamp();
    let coming: Vec<Interview> = ports
        .interviews()
        .of_applications(scope, &[application_id])
        .await?
        .into_iter()
        .filter(|one| one.cancelled_at.is_none() && one.starts_at > now)
        .collect();
    for interview in coming {
        if !scored_at_all(ports, scope, &interview).await? {
            cancel(ports, tenant, user, &interview).await?;
        }
    }

    Ok(())
}

/// Where and when an interview is moved to, as the form asks. The times are the company's clocks'.
pub struct Rescheduling {
    pub date: Date,
    pub starts: String,
    pub ends: String,
    pub place: String,
    pub note: String,
}

/// Moves an interview that was not scored, and tells its interviewers again. Who interviews and what
/// is judged stay; the same place and time again changes nothing.
pub async fn reschedule(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    interview_id: u64,
    asked: Rescheduling,
) -> Done<u64> {
    let scope = TenantScope::of(tenant);
    let moved = match moment(asked.date, &asked.starts, &asked.ends, &asked.place, &asked.note)? {
        Ok(moved) => moved,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let today = tenancy::today();

    db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        let Some(interview) = ports.interviews().find(scope, interview_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        if interview.cancelled_at.is_some() {
            return Ok(Err(PipelineRefusal::Cancelled));
        }
        let Some(application) = ports.pipeline().application(scope, interview.application_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        let was = Moved {
            starts_at: interview.starts_at,
            ends_at: interview.ends_at,
            place: interview.place.clone(),
            note: interview.note.clone(),
        };
        if was == moved {
            return Ok(Ok(application.id));
        }
        if scored_at_all(ports, scope, &interview).await? {
            return Ok(Err(PipelineRefusal::Scored));
        }
        ports.requisitions().lock(scope, application.requisition_id).await?;
        let Some(requisition) = ports.requisitions().find(scope, application.requisition_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        if let Err(refusal) = may_change(requisition.status, Change::Forward) {
            return Ok(Err(refusal));
        }
        if !application.status.runs() {
            return Ok(Err(PipelineRefusal::Ended));
        }
        let Some(candidate) = person(ports, scope, application.candidate_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        if !covered(ports, scope, candidate.id, today).await? {
            return Ok(Err(PipelineRefusal::NoConsent));
        }
        ports.interviews().reschedule(scope, interview.id, &moved).await?;
        // What was told of the old time goes, and is said again of the new one.
        ports
            .team()
            .forget(tenant, &format!("ats:interview:{}:", interview.id))
            .await?;
        let title = format!(
            "Jadwal wawancara {} diubah menjadi {}",
            candidate.details.full_name,
            tenancy::stamp(moved.starts_at)
        );
        let staff = staff(ports, scope).await?;
        let evaluators = ports.team().evaluators(tenant).await?;
        for &employee in &interview.interviewers {
            if let Some(account) = staff.get(&employee).and_then(|one| one.user_id) {
                let link = evaluators.contains(&account).then_some(MINE);
                ports
                    .team()
                    .notify(tenant, account, &key(interview.id, employee), &title, link)
                    .await?;
            }
        }
        let payload = json!({
            "interview_id": interview.id,
            "application_id": application.id,
            "revision": interview.revision + 1,
        });
        record(
            ports,
            tenant,
            user,
            AuditAction::InterviewRescheduled,
            INTERVIEW_RESCHEDULED,
            interview.id,
            payload,
        )
        .await?;

        Ok(Ok(application.id))
    })
    .await
}

/// Reminds, once, those who interviewed before today and have not scored a running application.
/// Returns how many were told.
pub async fn remind_scorecards(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let today = tenancy::today();
    let midnight = tenancy::zone::zone().instant(today.at(0, 0, 0, 0))?;
    let waiting = ports.interviews().unreminded(scope, midnight).await?;
    if waiting.is_empty() {
        return Ok(0);
    }
    let staff = staff(ports, scope).await?;
    let evaluators = ports.team().evaluators(tenant).await?;
    let mut told = 0;
    for (interview, employees) in waiting {
        told += db::transaction(async |_| {
            let Some(application) = ports.pipeline().application(scope, interview.application_id).await? else {
                return Ok::<_, laravel::Error>(0);
            };
            if !application.status.runs() {
                return Ok(0);
            }
            let Some(candidate) = person(ports, scope, application.candidate_id).await? else {
                return Ok(0);
            };
            if candidate.purged_on.is_some() {
                return Ok(0);
            }
            let cards = ports.interviews().scorecards(scope, &[application.id]).await?;
            let mut sent = 0;
            for &employee in &employees {
                let scored = cards
                    .iter()
                    .any(|card| card.interview_id == interview.id && card.evaluator_employee_id == employee);
                let account = staff
                    .get(&employee)
                    .and_then(|one| one.user_id)
                    .filter(|id| evaluators.contains(id));
                let (false, Some(account)) = (scored, account) else {
                    continue;
                };
                let title = format!(
                    "Penilaian wawancara {} pada {} belum diisi",
                    candidate.details.full_name,
                    tenancy::stamp(interview.starts_at)
                );
                let key = scorecard_key(interview.id, employee);
                ports.team().notify(tenant, account, &key, &title, Some(MINE)).await?;
                ports
                    .interviews()
                    .reminded(scope, interview.id, employee, today)
                    .await?;
                sent += 1;
            }

            Ok(sent)
        })
        .await?;
    }

    Ok(told)
}

/// The CV without contacts of an application, for a recruiter or someone who interviews for it,
/// noting who took it. `None` where there is none for this looker.
pub async fn shared_cv(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    looker: Looker,
    application_id: u64,
) -> laravel::Result<Option<Download>> {
    let scope = TenantScope::of(tenant);
    let Some(application) = ports.pipeline().application(scope, application_id).await? else {
        return Ok(None);
    };
    let interviews = ports.interviews().of_applications(scope, &[application_id]).await?;
    if !concerns(looker, &assigned(looker, &interviews)) {
        return Ok(None);
    }
    if !covered(ports, scope, application.candidate_id, tenancy::today()).await? {
        return Ok(None);
    }

    manage_candidates::download_shared_cv(ports, tenant, user, application.candidate_id).await
}

/// Takes the scorecard of one interviewer for one interview, once. Anyone not on the interview is
/// told it does not exist.
pub async fn submit_scorecard(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    employee_id: u64,
    interview_id: u64,
    asked: Submitting,
) -> Done<u64> {
    let scope = TenantScope::of(tenant);
    let note = text(&asked.note);
    if note.chars().count() > 2000 {
        return Ok(Err(PipelineRefusal::BadNote));
    }

    db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        let Some(interview) = ports.interviews().find(scope, interview_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        if !interview.interviewers.contains(&employee_id) {
            return Ok(Err(PipelineRefusal::Unknown));
        }
        if interview.cancelled_at.is_some() {
            return Ok(Err(PipelineRefusal::Cancelled));
        }
        let application_id = interview.application_id;
        let Some(application) = ports.pipeline().application(scope, application_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        // A note written now would never be cleared again.
        let Some(candidate) = person(ports, scope, application.candidate_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        if candidate.purged_on.is_some() {
            return Ok(Err(PipelineRefusal::Cleared));
        }
        let scores = match scored(&interview.criteria, &asked.scores) {
            Ok(scores) => scores,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let earlier = ports
            .interviews()
            .scorecards(scope, &[application_id])
            .await?
            .into_iter()
            .find(|card| card.interview_id == interview_id && card.evaluator_employee_id == employee_id);
        if let Some(earlier) = earlier {
            let same = earlier.scores == scores && earlier.note == note;
            return Ok(if same {
                Ok(application_id)
            } else {
                Err(PipelineRefusal::AlreadyScored)
            });
        }
        let new = NewScorecard {
            application_id,
            interview_id,
            evaluator_employee_id: employee_id,
            total: weighted_score(&scores),
            scores,
            note: note.clone(),
            submitted_at: laravel::now().timestamp(),
        };
        ports.interviews().add_scorecard(scope, new).await?;
        ports.team().settle(tenant, &key(interview_id, employee_id)).await?;
        ports
            .team()
            .settle(tenant, &scorecard_key(interview_id, employee_id))
            .await?;
        let payload = json!({
            "interview_id": interview_id,
            "application_id": application_id,
            "evaluator_employee_id": employee_id,
        });
        record(
            ports,
            tenant,
            user,
            AuditAction::ScorecardSubmitted,
            SCORECARD_SUBMITTED,
            interview_id,
            payload,
        )
        .await?;

        Ok(Ok(application_id))
    })
    .await
}

/// The interviews of an application the looker is on and that were not called off.
fn assigned(looker: Looker, interviews: &[Interview]) -> Vec<u64> {
    let Some(me) = looker.employee_id else {
        return Vec::new();
    };

    interviews
        .iter()
        .filter(|one| one.cancelled_at.is_none() && one.interviewers.contains(&me))
        .map(|one| one.id)
        .collect()
}

/// Whether the looker may know the application is there.
fn concerns(looker: Looker, assigned: &[u64]) -> bool {
    looker.recruits || (looker.evaluates && !assigned.is_empty())
}

/// One application, or `None` where there is none for this looker: recruiters see all, evaluators
/// only those they interview for.
pub async fn open(
    ports: &impl Ports,
    scope: TenantScope,
    looker: Looker,
    application_id: u64,
) -> laravel::Result<Option<ApplicationFile>> {
    let Some(application) = ports.pipeline().application(scope, application_id).await? else {
        return Ok(None);
    };
    let interviews = ports.interviews().of_applications(scope, &[application_id]).await?;
    let mine = assigned(looker, &interviews);
    if !concerns(looker, &mine) {
        return Ok(None);
    }
    let Some(candidate) = person(ports, scope, application.candidate_id).await? else {
        return Ok(None);
    };
    let Some(requisition) = ports.requisitions().find(scope, application.requisition_id).await? else {
        return Ok(None);
    };
    let stages = ports.pipeline().stages(scope, &[requisition.id]).await?;
    let history = ports.pipeline().history(scope, application_id).await?;
    let actors = if looker.recruits {
        let subs: Vec<String> = history.iter().map(|one| one.by_sub.clone()).collect();
        ports.candidates().account_names(&subs).await?
    } else {
        HashMap::new()
    };
    let cards = ports.interviews().scorecards(scope, &[application_id]).await?;
    let handed_in = cards.len();
    let viewer = Viewer {
        employee_id: looker.employee_id,
        interviews: mine,
        recruits: looker.recruits,
    };
    let covered = covered(ports, scope, candidate.id, tenancy::today()).await?;

    Ok(Some(ApplicationFile {
        application,
        candidate,
        requisition,
        stages,
        history,
        actors,
        interviews,
        scorecards: visible_scores(&viewer, cards),
        handed_in,
        covered,
    }))
}

/// The interviews of one interviewer, those still to be scored first.
pub async fn mine(ports: &impl Ports, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Mine>> {
    let interviews = ports.interviews().of_interviewer(scope, employee_id).await?;
    let ids: Vec<u64> = interviews.iter().map(|one| one.application_id).collect();
    let applications: HashMap<u64, Application> = ports
        .pipeline()
        .applications_by_ids(scope, &ids)
        .await?
        .into_iter()
        .map(|one| (one.id, one))
        .collect();
    let candidate_ids: Vec<u64> = applications.values().map(|one| one.candidate_id).collect();
    let candidates: HashMap<u64, Candidate> = ports
        .candidates()
        .by_ids(scope, &candidate_ids)
        .await?
        .into_iter()
        .map(|one| (one.id, one))
        .collect();
    let cards = ports.interviews().scorecards(scope, &ids).await?;
    let mut found = Vec::new();
    for interview in interviews {
        let Some(application) = applications.get(&interview.application_id) else {
            continue;
        };
        // One whose data was removed is nobody to interview any more.
        let Some(candidate) = candidates
            .get(&application.candidate_id)
            .filter(|one| one.status != CandidateStatus::Anonymized)
        else {
            continue;
        };
        let Some(requisition) = ports.requisitions().find(scope, application.requisition_id).await? else {
            continue;
        };
        let scored = cards
            .iter()
            .any(|card| card.interview_id == interview.id && card.evaluator_employee_id == employee_id);
        found.push(Mine {
            candidate: candidate.clone(),
            requisition,
            scored,
            interview,
        });
    }
    found.sort_by_key(|one| one.scored);

    Ok(found)
}

/// An interview as a calendar file, for a recruiter or one of its interviewers. `None` for anyone
/// else.
pub async fn invitation(
    ports: &impl Ports,
    tenant: &Tenant,
    looker: Looker,
    interview_id: u64,
) -> laravel::Result<Option<String>> {
    let scope = TenantScope::of(tenant);
    let Some(interview) = ports.interviews().find(scope, interview_id).await? else {
        return Ok(None);
    };
    let mine = assigned(looker, std::slice::from_ref(&interview));
    if !concerns(looker, &mine) || interview.cancelled_at.is_some() {
        return Ok(None);
    }
    let Some(application) = ports.pipeline().application(scope, interview.application_id).await? else {
        return Ok(None);
    };
    let Some(candidate) = person(ports, scope, application.candidate_id).await? else {
        return Ok(None);
    };
    let Some(requisition) = ports.requisitions().find(scope, application.requisition_id).await? else {
        return Ok(None);
    };

    Ok(Some(calendar_file(&Invite {
        uid: format!("wawancara-{interview_id}@{}", tenant.sso_tenant_id),
        sequence: interview.revision,
        made_at: laravel::now().timestamp(),
        starts_at: interview.starts_at,
        ends_at: interview.ends_at,
        summary: format!(
            "Wawancara: {} ({})",
            candidate.details.full_name, requisition.details.position_title
        ),
        location: interview.place,
        description: interview.note,
    })))
}
