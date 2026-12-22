//! The pipeline of a requisition: its stages, the candidates on them, moving and ending
//! applications, and what that makes of a candidate. Only ids go into the audit trail and the
//! outbox; the reason for a move stays in the history.
//!
//! Every change takes the tenant's candidates lock and then the requisition's, in that order, so that
//! what is read about either cannot change until the transaction ends.

use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::{Value, json};

use super::{manage_interviews, manage_offers};
use crate::domains::ats::application::ports::{Journal, Ports};
use crate::domains::ats::domain::repositories::{
    CandidateRepository, InterviewRepository, OnboardingRepository, PipelineRepository, RequisitionRepository,
};
use crate::domains::ats::domain::{
    APPLICATION_ADDED, APPLICATION_MOVED, APPLICATION_WITHDRAWN, Application, ApplicationStatus, AuditAction,
    AuditEntry, Candidate, CandidateStatus, Change, DEFAULT_STAGES, HistoryEvent, MAX_STAGES, NewApplication,
    NewStageChange, PipelineRefusal, Reach, Requisition, RequisitionStatus, STAGES_CHANGED, Stage, StageKind,
    consent_covers, may_change, stage_name, standing, takes_over,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{self, Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, PipelineRefusal>>;

/// The candidates a board offers to take in. More are added from their own page.
pub const CHOICES: u64 = 500;
/// The longest reason for a move or a withdrawal.
const REASON: usize = 500;

/// Where a card should go. `version` is the one it was shown with.
pub struct Moving {
    pub stage_id: u64,
    pub version: u32,
    pub reason: Option<String>,
}

/// A requisition's pipeline as it stands.
pub struct Board {
    pub requisition: Requisition,
    pub stages: Vec<Stage>,
    pub applications: Vec<Application>,
    pub candidates: HashMap<u64, Candidate>,
    /// Those whose consent holds today.
    pub covered: HashSet<u64>,
}

/// One application of a candidate, as their page lists it.
pub struct Applied {
    pub application: Application,
    pub requisition: Requisition,
    pub stage: String,
}

async fn record(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    action: AuditAction,
    event: &'static str,
    subject: String,
    payload: Value,
) -> laravel::Result<()> {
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

fn told(application: u64, candidate: u64, requisition: u64, stage: u64, status: ApplicationStatus) -> Value {
    json!({
        "application_id": application,
        "candidate_id": candidate,
        "requisition_id": requisition,
        "stage_id": stage,
        "status": status,
    })
}

/// Whether a consent of theirs holds today. Without one a candidate is not taken in or moved on.
pub(super) async fn covered(
    ports: &impl Ports,
    scope: TenantScope,
    candidate_id: u64,
    today: Date,
) -> laravel::Result<bool> {
    Ok(ports
        .candidates()
        .consents(scope, &[candidate_id])
        .await?
        .iter()
        .any(|consent| !consent.withdrawn && consent_covers(&consent.term, today)))
}

/// The record, while it still holds a person.
pub(super) async fn person(
    ports: &impl Ports,
    scope: TenantScope,
    candidate_id: u64,
) -> laravel::Result<Option<Candidate>> {
    Ok(ports
        .candidates()
        .find(scope, candidate_id)
        .await?
        .filter(|found| found.merged_into_id.is_none() && found.status != CandidateStatus::Anonymized))
}

/// Writes down what the candidate's applications now make of them. The day they stopped being
/// considered starts how long their record is kept.
pub(super) async fn settle_standing(ports: &impl Ports, scope: TenantScope, candidate_id: u64) -> laravel::Result<()> {
    let Some(candidate) = person(ports, scope, candidate_id).await? else {
        return Ok(());
    };
    // Becoming an employee is the conversion's to say, not the pipeline's to undo.
    if candidate.status == CandidateStatus::Hired {
        return Ok(());
    }
    let applications = ports
        .pipeline()
        .applications_of_candidates(scope, &[candidate_id])
        .await?;
    let ends: Vec<(ApplicationStatus, Timestamp)> =
        applications.iter().map(|one| (one.status, one.changed_at)).collect();
    let Some(status) = standing(&ends) else {
        return Ok(());
    };
    let closed_on = match status {
        CandidateStatus::Active => None,
        _ => candidate.closed_on.or_else(|| Some(tenancy::today())),
    };
    if status == candidate.status && closed_on == candidate.closed_on {
        return Ok(());
    }

    ports
        .candidates()
        .set_standing(scope, candidate_id, status, closed_on)
        .await
}

/// Gives a requisition that is being opened its own copy of the usual stages, once. Call it in the
/// transaction that opens it.
pub(super) async fn copy_stages(ports: &impl Ports, scope: TenantScope, requisition_id: u64) -> laravel::Result<()> {
    if !ports.pipeline().stages(scope, &[requisition_id]).await?.is_empty() {
        return Ok(());
    }
    for (position, (name, kind)) in (1u32..).zip(DEFAULT_STAGES) {
        ports
            .pipeline()
            .add_stage(scope, requisition_id, name, position, kind)
            .await?;
    }

    Ok(())
}

const fn status_on(kind: StageKind) -> ApplicationStatus {
    match kind {
        StageKind::Active => ApplicationStatus::Active,
        StageKind::Hired => ApplicationStatus::Hired,
        StageKind::Rejected => ApplicationStatus::Rejected,
    }
}

/// Takes a candidate in for an open requisition, on its first stage. One whose application there had
/// ended is taken up again; one already running is left as it is.
pub async fn add(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    requisition_id: u64,
    candidate_id: u64,
) -> Done<u64> {
    let scope = TenantScope::of(tenant);
    let today = tenancy::today();

    db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        ports.requisitions().lock(scope, requisition_id).await?;
        let Some(candidate) = person(ports, scope, candidate_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        let Some(requisition) = ports.requisitions().find(scope, requisition_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        if let Err(refusal) = may_change(requisition.status, Change::Forward) {
            return Ok(Err(refusal));
        }
        let existing = ports
            .pipeline()
            .applications_of_candidates(scope, &[candidate_id])
            .await?
            .into_iter()
            .find(|one| one.requisition_id == requisition_id);
        if let Some(running) = existing.as_ref().filter(|one| one.status.runs()) {
            return Ok(Ok(running.id));
        }
        if candidate.status == CandidateStatus::Hired {
            return Ok(Err(PipelineRefusal::CandidateHired));
        }
        if !covered(ports, scope, candidate_id, today).await? {
            return Ok(Err(PipelineRefusal::NoConsent));
        }
        let stages = ports.pipeline().stages(scope, &[requisition_id]).await?;
        let Some(first) = stages.iter().find(|stage| stage.kind == StageKind::Active) else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        let now = laravel::now().timestamp();
        let (id, event, from) = match existing {
            Some(ended) => {
                ports
                    .pipeline()
                    .place(scope, ended.id, first.id, ApplicationStatus::Active, now)
                    .await?;
                let from = stages
                    .iter()
                    .find(|stage| stage.id == ended.stage_id)
                    .map(|stage| stage.name.clone());
                (ended.id, HistoryEvent::Reapplied, from)
            }
            None => {
                let new = NewApplication {
                    candidate_id,
                    requisition_id,
                    stage_id: first.id,
                    at: now,
                };
                let made = ports.pipeline().add_application(scope, new).await?;
                (made.id, HistoryEvent::Added, None)
            }
        };
        let change = NewStageChange {
            application_id: id,
            event,
            from_stage_name: from,
            to_stage_id: first.id,
            to_stage_name: first.name.clone(),
            by_sub: user.sub.clone(),
            reason: None,
            at: now,
        };
        ports.pipeline().record(scope, change).await?;
        settle_standing(ports, scope, candidate_id).await?;
        let payload = told(id, candidate_id, requisition_id, first.id, ApplicationStatus::Active);
        record(
            ports,
            tenant,
            user,
            AuditAction::ApplicationAdded,
            APPLICATION_ADDED,
            format!("ats_application:{id}"),
            payload,
        )
        .await?;

        Ok(Ok(id))
    })
    .await
}

fn reason_of(typed: Option<&str>) -> Result<Option<String>, PipelineRefusal> {
    let reason = typed.unwrap_or_default().replace('\0', "").trim().to_owned();
    if reason.chars().count() > REASON {
        return Err(PipelineRefusal::LongReason);
    }

    Ok((!reason.is_empty()).then_some(reason))
}

/// Whether the last thing that happened to the application was done by this account, which tells a
/// form sent twice from a card someone else moved.
async fn did_last(ports: &impl Ports, scope: TenantScope, application_id: u64, sub: &str) -> laravel::Result<bool> {
    Ok(ports
        .pipeline()
        .history(scope, application_id)
        .await?
        .last()
        .is_some_and(|change| change.by_sub == sub))
}

/// The application with the requisition it is for, both held until the transaction ends.
pub(super) async fn held(
    ports: &impl Ports,
    scope: TenantScope,
    application_id: u64,
) -> laravel::Result<Option<(Application, Requisition)>> {
    ports.candidates().lock(scope).await?;
    let Some(application) = ports.pipeline().application(scope, application_id).await? else {
        return Ok(None);
    };
    ports.requisitions().lock(scope, application.requisition_id).await?;
    let requisition = ports.requisitions().find(scope, application.requisition_id).await?;

    Ok(requisition.map(|requisition| (application, requisition)))
}

/// How an application is ended from outside the board.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Ending {
    /// The candidate leaves, on the stage they were on.
    Withdrawn,
    /// The company turns them down: the card goes to the rejected stage.
    Rejected,
}

/// Ends a running application for a reason of the company's, with its offers and the interviews
/// still to come. Call it in a transaction that holds the candidates lock.
pub(super) async fn end(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    application: &Application,
    ending: Ending,
    reason: &str,
) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    ports.requisitions().lock(scope, application.requisition_id).await?;
    let stages = ports.pipeline().stages(scope, &[application.requisition_id]).await?;
    let from = stages.iter().find(|stage| stage.id == application.stage_id);
    let to = match ending {
        Ending::Withdrawn => from,
        Ending::Rejected => stages.iter().find(|stage| stage.kind == StageKind::Rejected),
    };
    let stage_id = to.map_or(application.stage_id, |stage| stage.id);
    let (status, event, action, told_as) = match ending {
        Ending::Withdrawn => (
            ApplicationStatus::Withdrawn,
            HistoryEvent::Withdrawn,
            AuditAction::ApplicationWithdrawn,
            APPLICATION_WITHDRAWN,
        ),
        Ending::Rejected => (
            ApplicationStatus::Rejected,
            HistoryEvent::Moved,
            AuditAction::ApplicationMoved,
            APPLICATION_MOVED,
        ),
    };
    let now = laravel::now().timestamp();
    ports
        .pipeline()
        .place(scope, application.id, stage_id, status, now)
        .await?;
    let history = NewStageChange {
        application_id: application.id,
        event,
        from_stage_name: from.map(|stage| stage.name.clone()),
        to_stage_id: stage_id,
        to_stage_name: to.map(|stage| stage.name.clone()).unwrap_or_default(),
        by_sub: user.sub.clone(),
        reason: Some(reason.to_owned()),
        at: now,
    };
    ports.pipeline().record(scope, history).await?;
    manage_offers::end_for_application(ports, tenant, user, application.id, reason).await?;
    // Boxed: a conversion reaches this many calls deep.
    Box::pin(manage_interviews::call_off_coming(ports, tenant, user, application.id)).await?;
    let payload = told(
        application.id,
        application.candidate_id,
        application.requisition_id,
        stage_id,
        status,
    );

    record(
        ports,
        tenant,
        user,
        action,
        told_as,
        format!("ats_application:{}", application.id),
        payload,
    )
    .await
}

/// Ends the other applications of someone who has been taken on, with their offers. Call it in the
/// transaction that makes them an employee.
pub(super) async fn leave_the_rest(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    candidate_id: u64,
    taken: u64,
) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let others: Vec<Application> = ports
        .pipeline()
        .applications_of_candidates(scope, &[candidate_id])
        .await?
        .into_iter()
        .filter(|one| one.id != taken && one.status.runs())
        .collect();
    for application in others {
        let reason = "Sudah diterima di lowongan lain";
        end(ports, tenant, user, &application, Ending::Withdrawn, reason).await?;
    }

    Ok(())
}

/// What ending the rest of a requisition did: how many applications ended, and how many were left
/// because they were picked or had accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ended {
    pub ended: usize,
    pub left: usize,
}

/// The applications of a requisition that ending the rest would turn down.
pub async fn remaining(ports: &impl Ports, scope: TenantScope, requisition_id: u64) -> laravel::Result<usize> {
    let accepted = manage_offers::accepted(ports, scope, requisition_id).await?;

    Ok(ports
        .pipeline()
        .applications_of_requisition(scope, requisition_id)
        .await?
        .iter()
        .filter(|one| one.status == ApplicationStatus::Active)
        .filter(|one| !accepted.iter().any(|offer| offer.application_id == one.id))
        .count())
}

/// Turns down what still runs for a requisition that is closed, filled or cancelled: its offers are
/// withdrawn and the interviews still to come called off. Those in the hired stage and those who
/// accepted an offer are left for HR. Doing it twice ends nothing more.
pub async fn end_remaining(ports: &impl Ports, tenant: &Tenant, user: &User, requisition_id: u64) -> Done<Ended> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        ports.requisitions().lock(scope, requisition_id).await?;
        let Some(requisition) = ports.requisitions().find(scope, requisition_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        if !matches!(
            requisition.status,
            RequisitionStatus::Closed | RequisitionStatus::Filled | RequisitionStatus::Cancelled
        ) {
            return Ok(Err(PipelineRefusal::StillOpen));
        }
        let running: Vec<Application> = ports
            .pipeline()
            .applications_of_requisition(scope, requisition_id)
            .await?
            .into_iter()
            .filter(|one| one.status.runs())
            .collect();
        let accepted = manage_offers::accepted(ports, scope, requisition_id).await?;
        let mut done = Ended { ended: 0, left: 0 };
        for application in running {
            let kept = application.status == ApplicationStatus::Hired
                || accepted.iter().any(|offer| offer.application_id == application.id);
            if kept {
                done.left += 1;
                continue;
            }
            end(
                ports,
                tenant,
                user,
                &application,
                Ending::Rejected,
                "Permintaan ditutup",
            )
            .await?;
            settle_standing(ports, scope, application.candidate_id).await?;
            done.ended += 1;
        }

        Ok(Ok(done))
    })
    .await
}

/// Whether this is the application an employee was made from, which nothing here ends or moves.
pub(super) fn converted(candidate: &Candidate, application: &Application) -> bool {
    candidate.status == CandidateStatus::Hired && application.status == ApplicationStatus::Hired
}

/// Puts a card on another stage. Onto the rejected stage needs a reason; onto the hired one is
/// refused once as many are there as the requisition asks for; anywhere else needs a consent that
/// holds. A card someone else moved since it was shown is not moved again.
pub async fn move_to(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    application_id: u64,
    moving: Moving,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let today = tenancy::today();

    db::transaction(async |_| {
        let Some((application, requisition)) = held(ports, scope, application_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        let stages = ports.pipeline().stages(scope, &[requisition.id]).await?;
        let Some(target) = stages.iter().find(|stage| stage.id == moving.stage_id) else {
            return Ok(Err(PipelineRefusal::BadOrder));
        };
        let status = status_on(target.kind);
        let there = application.stage_id == target.id && application.status == status;
        if application.version != moving.version {
            let again = there && did_last(ports, scope, application_id, &user.sub).await?;
            return Ok(if again { Ok(()) } else { Err(PipelineRefusal::Stale) });
        }
        if there {
            return Ok(Ok(()));
        }
        let change = match target.kind {
            StageKind::Rejected => Change::End,
            StageKind::Active | StageKind::Hired => Change::Forward,
        };
        if let Err(refusal) = may_change(requisition.status, change) {
            return Ok(Err(refusal));
        }
        if application.status == ApplicationStatus::Withdrawn && change == Change::End {
            return Ok(Err(PipelineRefusal::Ended));
        }
        let reason = match reason_of(moving.reason.as_deref()) {
            Ok(reason) => reason,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if target.kind == StageKind::Rejected && reason.is_none() {
            return Ok(Err(PipelineRefusal::NeedsReason));
        }
        let Some(candidate) = person(ports, scope, application.candidate_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        if converted(&candidate, &application) {
            return Ok(Err(PipelineRefusal::CandidateHired));
        }
        if change == Change::Forward {
            if candidate.status == CandidateStatus::Hired {
                return Ok(Err(PipelineRefusal::CandidateHired));
            }
            if !covered(ports, scope, candidate.id, today).await? {
                return Ok(Err(PipelineRefusal::NoConsent));
            }
        }
        if target.kind == StageKind::Hired {
            // Someone who never started is still shown there, without holding the seat.
            let given_back = ports.onboarding().seats_given_back(scope, requisition.id).await?;
            let picked = ports
                .pipeline()
                .applications_of_requisition(scope, requisition.id)
                .await?
                .iter()
                .filter(|one| one.status == ApplicationStatus::Hired && one.id != application.id)
                .filter(|one| !given_back.contains(&one.id))
                .count();
            if u32::try_from(picked).unwrap_or(u32::MAX) >= requisition.details.headcount {
                return Ok(Err(PipelineRefusal::HiredFull));
            }
        }
        let now = laravel::now().timestamp();
        ports
            .pipeline()
            .place(scope, application.id, target.id, status, now)
            .await?;
        let taken_up = !application.status.runs() && change == Change::Forward;
        let history = NewStageChange {
            application_id: application.id,
            event: if taken_up {
                HistoryEvent::Reapplied
            } else {
                HistoryEvent::Moved
            },
            from_stage_name: stages
                .iter()
                .find(|stage| stage.id == application.stage_id)
                .map(|stage| stage.name.clone()),
            to_stage_id: target.id,
            to_stage_name: target.name.clone(),
            by_sub: user.sub.clone(),
            reason,
            at: now,
        };
        ports.pipeline().record(scope, history).await?;
        settle_standing(ports, scope, candidate.id).await?;
        if target.kind == StageKind::Rejected {
            manage_offers::end_for_application(ports, tenant, user, application.id, "Lamaran ditolak").await?;
            manage_interviews::call_off_coming(ports, tenant, user, application.id).await?;
        }
        let mut payload = told(application.id, candidate.id, requisition.id, target.id, status);
        payload["from_stage_id"] = json!(application.stage_id);
        record(
            ports,
            tenant,
            user,
            AuditAction::ApplicationMoved,
            APPLICATION_MOVED,
            format!("ats_application:{}", application.id),
            payload,
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// Records that the candidate left the process. The reason may be left out.
pub async fn withdraw(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    application_id: u64,
    version: u32,
    reason: Option<String>,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let reason = match reason_of(reason.as_deref()) {
        Ok(reason) => reason,
        Err(refusal) => return Ok(Err(refusal)),
    };

    db::transaction(async |_| {
        let Some((application, requisition)) = held(ports, scope, application_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        let gone = application.status == ApplicationStatus::Withdrawn;
        if application.version != version {
            let again = gone && did_last(ports, scope, application_id, &user.sub).await?;
            return Ok(if again { Ok(()) } else { Err(PipelineRefusal::Stale) });
        }
        if gone {
            return Ok(Ok(()));
        }
        if application.status == ApplicationStatus::Rejected {
            return Ok(Err(PipelineRefusal::Ended));
        }
        if let Err(refusal) = may_change(requisition.status, Change::End) {
            return Ok(Err(refusal));
        }
        let Some(candidate) = person(ports, scope, application.candidate_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        if converted(&candidate, &application) {
            return Ok(Err(PipelineRefusal::CandidateHired));
        }
        let now = laravel::now().timestamp();
        let status = ApplicationStatus::Withdrawn;
        ports
            .pipeline()
            .place(scope, application.id, application.stage_id, status, now)
            .await?;
        let stage = ports
            .pipeline()
            .stages(scope, &[requisition.id])
            .await?
            .into_iter()
            .find(|stage| stage.id == application.stage_id)
            .map(|stage| stage.name)
            .unwrap_or_default();
        let history = NewStageChange {
            application_id: application.id,
            event: HistoryEvent::Withdrawn,
            from_stage_name: Some(stage.clone()),
            to_stage_id: application.stage_id,
            to_stage_name: stage,
            by_sub: user.sub.clone(),
            reason: reason.clone(),
            at: now,
        };
        ports.pipeline().record(scope, history).await?;
        settle_standing(ports, scope, application.candidate_id).await?;
        manage_offers::end_for_application(ports, tenant, user, application.id, "Kandidat mundur").await?;
        manage_interviews::call_off_coming(ports, tenant, user, application.id).await?;
        let payload = told(
            application.id,
            application.candidate_id,
            requisition.id,
            application.stage_id,
            status,
        );
        record(
            ports,
            tenant,
            user,
            AuditAction::ApplicationWithdrawn,
            APPLICATION_WITHDRAWN,
            format!("ats_application:{}", application.id),
            payload,
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// A change to the stages of one requisition.
pub enum StageEdit {
    Add {
        name: String,
    },
    Rename {
        stage_id: u64,
        name: String,
    },
    /// Every stage on the way, in the order wanted. Hired and rejected stay at the end.
    Order {
        stage_ids: Vec<u64>,
    },
    Remove {
        stage_id: u64,
    },
}

/// Numbers the stages in the order given, hired and rejected after the rest, and writes those whose
/// number or name changed.
async fn renumber(
    ports: &impl Ports,
    scope: TenantScope,
    before: &[Stage],
    mut stages: Vec<Stage>,
) -> laravel::Result<()> {
    stages.sort_by_key(|stage| match stage.kind {
        StageKind::Active => 0,
        StageKind::Hired => 1,
        StageKind::Rejected => 2,
    });
    for (position, stage) in (1u32..).zip(&mut stages) {
        stage.position = position;
        let was = before.iter().find(|one| one.id == stage.id);
        if was.is_none_or(|was| was.position != position || was.name != stage.name) {
            ports.pipeline().save_stage(scope, stage).await?;
        }
    }

    Ok(())
}

fn taken(stages: &[Stage], name: &str, itself: Option<u64>) -> bool {
    let wanted = name.to_lowercase();

    stages
        .iter()
        .any(|stage| Some(stage.id) != itself && stage.name.to_lowercase() == wanted)
}

/// Renames, adds, orders or removes stages of a requisition that is being recruited for. A stage
/// with candidates on it is not removed; those who withdrew from it are moved to the first one.
pub async fn edit_stages(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    requisition_id: u64,
    edit: StageEdit,
) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        ports.requisitions().lock(scope, requisition_id).await?;
        let Some(requisition) = ports.requisitions().find(scope, requisition_id).await? else {
            return Ok(Err(PipelineRefusal::Unknown));
        };
        if let Err(refusal) = may_change(requisition.status, Change::Stages) {
            return Ok(Err(refusal));
        }
        let before = ports.pipeline().stages(scope, &[requisition_id]).await?;
        let mut stages = before.clone();
        let (action, stage_id) = match edit {
            StageEdit::Add { name } => {
                let name = match stage_name(&name) {
                    Ok(name) => name,
                    Err(refusal) => return Ok(Err(refusal)),
                };
                if stages.len() >= MAX_STAGES {
                    return Ok(Err(PipelineRefusal::TooManyStages));
                }
                if taken(&stages, &name, None) {
                    return Ok(Err(PipelineRefusal::StageNameTaken));
                }
                let last = stages.iter().filter(|stage| stage.kind == StageKind::Active).count();
                let position = u32::try_from(last).unwrap_or(0) + 1;
                let made = ports
                    .pipeline()
                    .add_stage(scope, requisition_id, &name, position, StageKind::Active)
                    .await?;
                let id = made.id;
                stages.insert(last, made);
                (AuditAction::StageAdded, Some(id))
            }
            StageEdit::Rename { stage_id, name } => {
                let name = match stage_name(&name) {
                    Ok(name) => name,
                    Err(refusal) => return Ok(Err(refusal)),
                };
                if taken(&stages, &name, Some(stage_id)) {
                    return Ok(Err(PipelineRefusal::StageNameTaken));
                }
                let Some(stage) = stages.iter_mut().find(|stage| stage.id == stage_id) else {
                    return Ok(Err(PipelineRefusal::Unknown));
                };
                if stage.name == name {
                    return Ok(Ok(()));
                }
                stage.name = name;
                (AuditAction::StageRenamed, Some(stage_id))
            }
            StageEdit::Order { stage_ids } => {
                let now: Vec<u64> = stages
                    .iter()
                    .filter(|stage| stage.kind == StageKind::Active)
                    .map(|stage| stage.id)
                    .collect();
                let named: HashSet<u64> = stage_ids.iter().copied().collect();
                if stage_ids.len() != now.len() || named != now.iter().copied().collect() {
                    return Ok(Err(PipelineRefusal::BadOrder));
                }
                if stage_ids == now {
                    return Ok(Ok(()));
                }
                stages.sort_by_key(|stage| stage_ids.iter().position(|id| *id == stage.id));
                (AuditAction::StagesReordered, None)
            }
            StageEdit::Remove { stage_id } => {
                let Some(at) = stages.iter().position(|stage| stage.id == stage_id) else {
                    return Ok(Err(PipelineRefusal::Unknown));
                };
                if stages[at].kind != StageKind::Active {
                    return Ok(Err(PipelineRefusal::FixedStage));
                }
                let Some(first) = stages
                    .iter()
                    .find(|stage| stage.kind == StageKind::Active && stage.id != stage_id)
                    .map(|stage| stage.id)
                else {
                    return Ok(Err(PipelineRefusal::LastStage));
                };
                let on_it: Vec<Application> = ports
                    .pipeline()
                    .applications_of_requisition(scope, requisition_id)
                    .await?
                    .into_iter()
                    .filter(|one| one.stage_id == stage_id)
                    .collect();
                if on_it.iter().any(|one| one.status != ApplicationStatus::Withdrawn) {
                    return Ok(Err(PipelineRefusal::StageInUse));
                }
                for one in on_it {
                    ports
                        .pipeline()
                        .place(scope, one.id, first, one.status, one.changed_at)
                        .await?;
                }
                ports.pipeline().remove_stage(scope, stage_id).await?;
                stages.remove(at);
                (AuditAction::StageRemoved, Some(stage_id))
            }
        };
        renumber(ports, scope, &before, stages).await?;
        let payload = json!({ "requisition_id": requisition_id, "stage_id": stage_id });
        record(
            ports,
            tenant,
            user,
            action,
            STAGES_CHANGED,
            format!("ats_requisition:{requisition_id}"),
            payload,
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// Moves the applications of a record that is being folded into another, their history, interviews
/// and scorecards along. Where both applied for one requisition the two are made one, standing where
/// the further of them stood; nothing that was recorded is dropped. Returns those requisitions. Call
/// it in the transaction that merges, which holds the candidates lock.
pub(super) async fn fold(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    keep: u64,
    gone: u64,
) -> laravel::Result<Vec<u64>> {
    let scope = TenantScope::of(tenant);
    let applications = ports
        .pipeline()
        .applications_of_candidates(scope, &[keep, gone])
        .await?;
    let (moving, kept): (Vec<Application>, Vec<Application>) =
        applications.into_iter().partition(|one| one.candidate_id == gone);
    let mut combined = Vec::new();
    for other in moving {
        let Some(mine) = kept.iter().find(|one| one.requisition_id == other.requisition_id) else {
            ports.pipeline().hand_over(scope, other.id, keep).await?;
            continue;
        };
        let stages = ports.pipeline().stages(scope, &[mine.requisition_id]).await?;
        let stage = |id: u64| stages.iter().find(|stage| stage.id == id);
        let position = |id: u64| stage(id).map_or(0, |stage| stage.position);
        let name = |id: u64| stage(id).map(|stage| stage.name.clone()).unwrap_or_default();
        let wins = takes_over(
            (mine.status, position(mine.stage_id)),
            (other.status, position(other.stage_id)),
        );
        let (stands, left) = if wins { (&other, mine) } else { (mine, &other) };
        ports
            .pipeline()
            .place(scope, mine.id, stands.stage_id, stands.status, stands.changed_at)
            .await?;
        ports.pipeline().move_history(scope, other.id, mine.id).await?;
        ports.interviews().move_to(scope, other.id, mine.id).await?;
        manage_offers::fold(ports, tenant, user, other.id, mine.id).await?;
        ports.pipeline().remove_application(scope, other.id).await?;
        let history = NewStageChange {
            application_id: mine.id,
            event: HistoryEvent::Merged,
            from_stage_name: Some(name(left.stage_id)),
            to_stage_id: stands.stage_id,
            to_stage_name: name(stands.stage_id),
            by_sub: user.sub.clone(),
            reason: None,
            at: laravel::now().timestamp(),
        };
        ports.pipeline().record(scope, history).await?;
        combined.push(mine.requisition_id);
    }

    Ok(combined)
}

/// The requisitions candidates can be taken in for now, the newest first.
pub async fn openings(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Requisition>> {
    ports
        .requisitions()
        .list(scope, &Reach::Everything, Some(RequisitionStatus::Open))
        .await
}

pub async fn board(ports: &impl Ports, scope: TenantScope, requisition_id: u64) -> laravel::Result<Option<Board>> {
    let Some(requisition) = ports.requisitions().find(scope, requisition_id).await? else {
        return Ok(None);
    };
    let stages = ports.pipeline().stages(scope, &[requisition_id]).await?;
    let applications = ports
        .pipeline()
        .applications_of_requisition(scope, requisition_id)
        .await?;
    let ids: Vec<u64> = applications.iter().map(|one| one.candidate_id).collect();
    let candidates = ports
        .candidates()
        .by_ids(scope, &ids)
        .await?
        .into_iter()
        .map(|candidate| (candidate.id, candidate))
        .collect();
    let covered = consented(ports, scope, &ids).await?;

    Ok(Some(Board {
        requisition,
        stages,
        applications,
        candidates,
        covered,
    }))
}

/// Those of these candidates with a consent that holds today.
async fn consented(ports: &impl Ports, scope: TenantScope, ids: &[u64]) -> laravel::Result<HashSet<u64>> {
    let today = tenancy::today();

    Ok(ports
        .candidates()
        .consents(scope, ids)
        .await?
        .into_iter()
        .filter(|consent| !consent.withdrawn && consent_covers(&consent.term, today))
        .map(|consent| consent.candidate_id)
        .collect())
}

/// Whom a board offers to take in: the newest candidates whose consent holds and who are not already
/// running for this requisition.
pub async fn choices(ports: &impl Ports, scope: TenantScope, board: &Board) -> laravel::Result<Vec<Candidate>> {
    let found = ports
        .candidates()
        .search(scope, &Default::default(), None, CHOICES, Some(1))
        .await?;
    let running: HashSet<u64> = board
        .applications
        .iter()
        .filter(|one| one.status.runs())
        .map(|one| one.candidate_id)
        .collect();
    let ids: Vec<u64> = found.items().iter().map(|one| one.id).collect();
    let consented = consented(ports, scope, &ids).await?;

    Ok(found
        .items()
        .iter()
        .filter(|one| one.status != CandidateStatus::Hired && !running.contains(&one.id) && consented.contains(&one.id))
        .cloned()
        .collect())
}

/// The applications of these candidates with the requisition and the stage of each, newest first.
pub async fn applied(
    ports: &impl Ports,
    scope: TenantScope,
    candidate_ids: &[u64],
) -> laravel::Result<HashMap<u64, Vec<Applied>>> {
    let applications = ports
        .pipeline()
        .applications_of_candidates(scope, candidate_ids)
        .await?;
    let mut found: HashMap<u64, Vec<Applied>> = HashMap::new();
    if applications.is_empty() {
        return Ok(found);
    }
    let requisitions: HashMap<u64, Requisition> = ports
        .requisitions()
        .list(scope, &Reach::Everything, None)
        .await?
        .into_iter()
        .map(|one| (one.id, one))
        .collect();
    let ids: Vec<u64> = applications.iter().map(|one| one.requisition_id).collect();
    let stages: HashMap<u64, String> = ports
        .pipeline()
        .stages(scope, &ids)
        .await?
        .into_iter()
        .map(|stage| (stage.id, stage.name))
        .collect();
    for application in applications.into_iter().rev() {
        let Some(requisition) = requisitions.get(&application.requisition_id) else {
            continue;
        };
        found.entry(application.candidate_id).or_default().push(Applied {
            stage: stages.get(&application.stage_id).cloned().unwrap_or_default(),
            requisition: requisition.clone(),
            application,
        });
    }

    Ok(found)
}
