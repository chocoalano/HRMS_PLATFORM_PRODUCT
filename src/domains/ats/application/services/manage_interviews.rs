//! Interviews and scorecards: arranging them, telling the interviewers, scoring, and what one
//! person may see of an application.

use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::time::civil::Date;
use serde_json::{Value, json};

use super::manage_pipeline::{covered, person};
use crate::domains::ats::application::ports::{Journal, Ports, Team};
use crate::domains::ats::domain::repositories::{
    CandidateRepository, InterviewRepository, PipelineRepository, RequisitionRepository,
};
use crate::domains::ats::domain::{
    Application, AuditAction, AuditEntry, Candidate, Change, Criterion, INTERVIEW_CANCELLED, INTERVIEW_SCHEDULED,
    Interview, Invite, MAX_INTERVIEWERS, NewInterview, NewScorecard, PipelineRefusal, Requisition, SCORECARD_SUBMITTED,
    Scorecard, Stage, StageChange, Viewer, calendar_file, clock, criteria, may_change, scored, visible_scores,
    weighted_score,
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
        .filter(|one| !one.has_left)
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
    let (Some(starts), Some(ends)) = (clock(&asked.starts), clock(&asked.ends)) else {
        return Ok(Err(PipelineRefusal::BadTime));
    };
    if ends <= starts {
        return Ok(Err(PipelineRefusal::BadTime));
    }
    let zone = tenancy::zone::zone();
    let starts_at = zone.instant(asked.date.at(starts.0, starts.1, 0, 0))?;
    let ends_at = zone.instant(asked.date.at(ends.0, ends.1, 0, 0))?;
    let place = text(&asked.place);
    if place.is_empty() || place.chars().count() > 200 {
        return Ok(Err(PipelineRefusal::BadPlace));
    }
    let note = text(&asked.note);
    if note.chars().count() > 1000 {
        return Ok(Err(PipelineRefusal::BadNote));
    }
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
        let cards = ports
            .interviews()
            .scorecards(scope, &[interview.application_id])
            .await?;
        if cards.iter().any(|card| card.interview_id == interview_id) {
            return Ok(Err(PipelineRefusal::Scored));
        }
        ports
            .interviews()
            .call_off(scope, interview_id, laravel::now().timestamp())
            .await?;
        let staff = staff(ports, scope).await?;
        let title = format!("Wawancara pada {} dibatalkan", tenancy::stamp(interview.starts_at));
        for &employee in &interview.interviewers {
            let asked = key(interview_id, employee);
            ports.team().settle(tenant, &asked).await?;
            if let Some(account) = staff.get(&employee).and_then(|one| one.user_id) {
                let told = format!("{asked}:cancelled");
                ports.team().notify(tenant, account, &told, &title, None).await?;
            }
        }
        let payload = json!({ "interview_id": interview_id, "application_id": interview.application_id });
        record(
            ports,
            tenant,
            user,
            AuditAction::InterviewCancelled,
            INTERVIEW_CANCELLED,
            interview_id,
            payload,
        )
        .await?;

        Ok(Ok(()))
    })
    .await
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
        let Some(candidate) = candidates.get(&application.candidate_id) else {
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
