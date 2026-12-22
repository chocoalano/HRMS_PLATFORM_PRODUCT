//! Offers: writing one, having pay above the requisition's maximum agreed to, sending it, recording
//! the answer, and letting it run out. Only ids and the status go into the audit trail and the
//! outbox, never whose it is or what is paid.
//!
//! Every change holds the tenant's candidates lock and then the requisition's, as the pipeline does.

use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::time::civil::Date;
use serde_json::json;

use super::manage_candidates::Download;
use super::manage_pipeline::{converted, covered, held, person};
use super::manage_requisitions::rupiah;
use crate::domains::approvals::{
    Actor, ApprovalRefusal, Check, Reply, Request, State, Subject, Submission, run_approvals,
};
use crate::domains::ats::application::commands::{Outcome, Writing};
use crate::domains::ats::application::ports::{Journal, Letters, Ports, Team};
use crate::domains::ats::domain::repositories::{
    CandidateRepository, OfferRepository, OnboardingRepository, PipelineRepository, RequisitionRepository,
};
use crate::domains::ats::domain::{
    Application, ApplicationStatus, AuditAction, AuditEntry, Candidate, NewOffer, OFFER_ACCEPTED, OFFER_APPROVED,
    OFFER_CREATED, OFFER_DECLINED, OFFER_EXPIRED, OFFER_NO_RESPONSE, OFFER_REJECTED, OFFER_SENT, OFFER_SUBMITTED,
    OFFER_UPDATED, OFFER_WITHDRAWN, Offer, OfferAction, OfferRefusal, OfferStamp, OfferStatus, OfferTerms, Requisition,
    RequisitionStatus, needs_approval, next_offer_status, offer_lapsed, reminder_due, stays_on_merge, validate_offer,
};
use crate::domains::employees::{Applied, SignatureReport};
use crate::domains::employees::{LetterValues, fill};
use crate::shared::auth::User;
use crate::shared::files::pdf::{self, Paper};
use crate::shared::tenancy::{self, Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, OfferRefusal>>;

/// The longest reason an offer ends with.
const REASON: usize = 500;

/// How full a requisition is: how many it asks for, how many of those are taken by people hired or
/// who accepted, and how many would be if every offer waiting were accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seats {
    pub headcount: u32,
    pub taken: u32,
    pub offered: u32,
}

/// One version with what may be done to it now.
pub struct Version {
    pub offer: Offer,
    /// As it was sent, or as it would be now; why there is none otherwise.
    pub letter: Result<String, OfferRefusal>,
    pub approval: Option<Request>,
    pub above_budget: bool,
    pub send: bool,
    pub submit: bool,
    pub revise: bool,
    pub withdraw: bool,
    pub respond: bool,
}

/// An application's offers, the newest first, and what a new one is written against.
pub struct OfferFile {
    pub versions: Vec<Version>,
    pub salary_min: i64,
    pub salary_max: i64,
    /// The letters to choose from, by id and name.
    pub templates: Vec<(u64, String)>,
    /// Why no offer can be made or sent for this application now.
    pub blocked: Option<OfferRefusal>,
    pub can_create: bool,
    pub seats: Seats,
}

/// Why an answer to the second approval was not taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Offer(OfferRefusal),
    Approval(ApprovalRefusal),
}

/// An application with its requisition and candidate, all held until the transaction ends.
struct Held {
    application: Application,
    requisition: Requisition,
    candidate: Candidate,
}

async fn hold(ports: &impl Ports, scope: TenantScope, application_id: u64) -> laravel::Result<Option<Held>> {
    let Some((application, requisition)) = held(ports, scope, application_id).await? else {
        return Ok(None);
    };
    let Some(candidate) = person(ports, scope, application.candidate_id).await? else {
        return Ok(None);
    };

    Ok(Some(Held {
        application,
        requisition,
        candidate,
    }))
}

/// The offer and what it is for, read again once everything is held.
async fn hold_offer(ports: &impl Ports, scope: TenantScope, offer_id: u64) -> laravel::Result<Option<(Offer, Held)>> {
    let Some(offer) = ports.offers().find(scope, offer_id).await? else {
        return Ok(None);
    };
    let Some(set) = hold(ports, scope, offer.application_id).await? else {
        return Ok(None);
    };

    Ok(ports.offers().find(scope, offer_id).await?.map(|offer| (offer, set)))
}

/// Why an offer cannot be made or sent for this application now, when it cannot.
async fn barred(ports: &impl Ports, scope: TenantScope, set: &Held) -> laravel::Result<Option<OfferRefusal>> {
    Ok(if converted(&set.candidate, &set.application) {
        Some(OfferRefusal::CandidateHired)
    } else if !set.application.status.runs() {
        Some(OfferRefusal::Ended)
    } else if set.requisition.status != RequisitionStatus::Open {
        Some(OfferRefusal::NotOpen)
    } else if !covered(ports, scope, set.candidate.id, tenancy::today()).await? {
        Some(OfferRefusal::NoConsent)
    } else {
        None
    })
}

/// The offers of one requisition, and which of its applications an employee was made from.
async fn standing_offers(
    ports: &impl Ports,
    scope: TenantScope,
    requisition_id: u64,
) -> laravel::Result<(Vec<Application>, HashSet<u64>, Vec<Offer>)> {
    let applications = ports
        .pipeline()
        .applications_of_requisition(scope, requisition_id)
        .await?;
    let picked: Vec<u64> = applications
        .iter()
        .filter(|one| one.status == ApplicationStatus::Hired)
        .map(|one| one.candidate_id)
        .collect();
    let candidates: HashMap<u64, Candidate> = ports
        .candidates()
        .by_ids(scope, &picked)
        .await?
        .into_iter()
        .map(|one| (one.id, one))
        .collect();
    let made = applications
        .iter()
        .filter(|one| {
            candidates
                .get(&one.candidate_id)
                .is_some_and(|candidate| converted(candidate, one))
        })
        .map(|one| one.id)
        .collect();
    let ids: Vec<u64> = applications.iter().map(|one| one.id).collect();
    let offers = ports.offers().of_applications(scope, &ids).await?;

    Ok((applications, made, offers))
}

/// The accepted offers of a requisition whose candidate is not an employee yet: each holds a seat.
pub(super) async fn accepted(
    ports: &impl Ports,
    scope: TenantScope,
    requisition_id: u64,
) -> laravel::Result<Vec<Offer>> {
    let (_, made, offers) = standing_offers(ports, scope, requisition_id).await?;

    Ok(offers
        .into_iter()
        .filter(|one| one.status == OfferStatus::Accepted && !made.contains(&one.application_id))
        .collect())
}

fn counted(number: usize) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

/// Those hired and those who accepted take a seat each; one who is both is counted once, as hired.
async fn seats(ports: &impl Ports, scope: TenantScope, requisition: &Requisition) -> laravel::Result<Seats> {
    let (_, made, offers) = standing_offers(ports, scope, requisition.id).await?;
    let accepted = offers
        .iter()
        .filter(|one| one.status == OfferStatus::Accepted && !made.contains(&one.application_id))
        .count();
    let waiting = offers.iter().filter(|one| one.status == OfferStatus::Sent).count();
    let taken = requisition.hired_count.saturating_add(counted(accepted));

    Ok(Seats {
        headcount: requisition.details.headcount,
        taken,
        offered: taken.saturating_add(counted(waiting)),
    })
}

/// How many of a requisition's seats someone already has a claim on: hired, in the hired stage, or
/// having accepted an offer. A requisition cannot ask for fewer.
pub(super) async fn claimed(ports: &impl Ports, scope: TenantScope, requisition: &Requisition) -> laravel::Result<u32> {
    let (applications, _, offers) = standing_offers(ports, scope, requisition.id).await?;
    let given_back = ports.onboarding().seats_given_back(scope, requisition.id).await?;
    let claiming: HashSet<u64> = applications
        .iter()
        .filter(|one| one.status == ApplicationStatus::Hired)
        .map(|one| one.id)
        .chain(
            offers
                .iter()
                .filter(|one| one.status == OfferStatus::Accepted)
                .map(|one| one.application_id),
        )
        .filter(|application| !given_back.contains(application))
        .collect();

    Ok(seats(ports, scope, requisition)
        .await?
        .taken
        .max(counted(claiming.len())))
}

/// The letter of these terms for this person, or why there is none.
async fn letter(
    ports: &impl Ports,
    scope: TenantScope,
    candidate: &Candidate,
    terms: &OfferTerms,
) -> laravel::Result<Result<(String, String), OfferRefusal>> {
    let templates = ports.letters().templates(scope).await?;
    let Some(template) = templates.into_iter().find(|one| one.id == terms.template_id) else {
        return Ok(Err(OfferRefusal::NoTemplate));
    };
    // A candidate has no employee number and no contract end, so a letter asking for them is refused.
    let values = LetterValues {
        full_name: Some(candidate.details.full_name.clone()),
        job_title: Some(terms.job_title.clone()),
        start_date: Some(terms.start_date),
        salary: Some(rupiah(terms.salary)),
        offer_expires_on: Some(terms.expires_on),
        ..LetterValues::default()
    };

    Ok(fill(&template.details.body, &values)
        .map(|filled| (template.details.name, filled))
        .map_err(OfferRefusal::Missing))
}

fn subject_of(offer_id: u64) -> String {
    format!("ats_offer:{offer_id}")
}

/// Where the reminder that an offer is about to end is kept.
fn reminder_key(offer_id: u64) -> String {
    format!("ats:offer:{offer_id}:expiry")
}

/// The audit line and the event of a change. Call it in the transaction that made the change.
/// `actor` is `None` for what the clock did.
async fn record(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    action: AuditAction,
    event: &'static str,
    offer: (u64, u64, u64, u32, OfferStatus),
) -> laravel::Result<()> {
    let (offer_id, application_id, requisition_id, version, status) = offer;
    let subject = subject_of(offer_id);
    let payload = json!({
        "offer_id": offer_id,
        "application_id": application_id,
        "requisition_id": requisition_id,
        "version": version,
        "status": status,
    });
    let entry = AuditEntry {
        action,
        subject: subject.clone(),
        meta: payload.clone(),
    };
    ports.journal().audit(tenant, actor, entry).await?;

    ports.journal().publish(tenant, actor, event, &subject, payload).await
}

fn about(offer: &Offer, set: &Held, status: OfferStatus) -> (u64, u64, u64, u32, OfferStatus) {
    (
        offer.id,
        offer.application_id,
        set.requisition.id,
        offer.version,
        status,
    )
}

/// Moves an offer on and says so. `false` when it was no longer where it was read.
#[allow(clippy::too_many_arguments)]
async fn advance(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    offer: &Offer,
    set: &Held,
    action: OfferAction,
    stamp: OfferStamp,
    told: (AuditAction, &'static str),
) -> Done<()> {
    let to = match next_offer_status(offer.status, action) {
        Ok(to) => to,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let scope = TenantScope::of(tenant);
    if !ports
        .offers()
        .transition(scope, offer.id, offer.status, to, stamp)
        .await?
    {
        return Ok(Err(OfferRefusal::BadStatus));
    }
    record(ports, tenant, actor, told.0, told.1, about(offer, set, to)).await?;

    Ok(Ok(()))
}

fn ended(reason: Option<String>) -> OfferStamp {
    OfferStamp::Ended {
        at: laravel::now().timestamp(),
        reason,
    }
}

/// Takes a live offer back, with what was waiting on it.
async fn take_back(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    offer: &Offer,
    set: &Held,
    reason: Option<String>,
) -> Done<()> {
    if offer.status == OfferStatus::PendingApproval {
        run_approvals::retract(ports.approvals(), tenant, user, Subject::Offer, offer.id).await?;
    }
    ports.team().settle(tenant, &reminder_key(offer.id)).await?;

    advance(
        ports,
        tenant,
        Some(user),
        offer,
        set,
        OfferAction::Withdraw,
        ended(reason),
        (AuditAction::OfferWithdrawn, OFFER_WITHDRAWN),
    )
    .await
}

fn trimmed(terms: OfferTerms) -> OfferTerms {
    OfferTerms {
        job_title: terms.job_title.trim().to_owned(),
        ..terms
    }
}

async fn add_version(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    set: &Held,
    terms: OfferTerms,
    client_key: Option<String>,
    version: u32,
) -> laravel::Result<u64> {
    let new = NewOffer {
        application_id: set.application.id,
        version,
        terms,
        client_key,
        created_by_sub: user.sub.clone(),
    };
    let made = ports.offers().add(TenantScope::of(tenant), new).await?;
    record(
        ports,
        tenant,
        Some(user),
        AuditAction::OfferCreated,
        OFFER_CREATED,
        about(&made, set, made.status),
    )
    .await?;

    Ok(made.id)
}

/// Writes a first offer for an application, or one after the last one ended. A form sent twice makes
/// one.
pub async fn create(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    application_id: u64,
    writing: Writing,
) -> Done<u64> {
    let scope = TenantScope::of(tenant);
    let terms = trimmed(writing.terms);

    db::transaction(async |_| {
        let Some(set) = hold(ports, scope, application_id).await? else {
            return Ok(Err(OfferRefusal::Unknown));
        };
        if let Some(key) = &writing.client_key
            && let Some(made) = ports.offers().by_client_key(scope, &user.sub, key).await?
        {
            return Ok(Ok(made.id));
        }
        if let Err(refusal) = validate_offer(&terms, tenancy::today()) {
            return Ok(Err(refusal));
        }
        if let Some(refusal) = barred(ports, scope, &set).await? {
            return Ok(Err(refusal));
        }
        let before = ports.offers().of_applications(scope, &[application_id]).await?;
        if before.iter().any(|one| one.status.live()) {
            return Ok(Err(OfferRefusal::LiveOffer));
        }
        if let Err(refusal) = letter(ports, scope, &set.candidate, &terms).await? {
            return Ok(Err(refusal));
        }
        let version = before.iter().map(|one| one.version).max().unwrap_or(0) + 1;
        let id = add_version(
            ports,
            tenant,
            user,
            &set,
            terms.clone(),
            writing.client_key.clone(),
            version,
        )
        .await?;

        Ok(Ok(id))
    })
    .await
}

/// Changes a live offer. A draft that was never put to anyone is changed where it is; anything that
/// was is withdrawn for a new version, so that what was agreed to, turned down or sent stays on
/// record. The same terms again change nothing.
pub async fn revise(ports: &impl Ports, tenant: &Tenant, user: &User, offer_id: u64, writing: Writing) -> Done<u64> {
    let scope = TenantScope::of(tenant);
    let terms = trimmed(writing.terms);

    db::transaction(async |_| {
        let Some((offer, set)) = hold_offer(ports, scope, offer_id).await? else {
            return Ok(Err(OfferRefusal::Unknown));
        };
        if let Some(key) = &writing.client_key
            && let Some(made) = ports.offers().by_client_key(scope, &user.sub, key).await?
        {
            return Ok(Ok(made.id));
        }
        if !offer.status.live() || offer.status == OfferStatus::Accepted {
            return Ok(Err(OfferRefusal::BadStatus));
        }
        if let Err(refusal) = validate_offer(&terms, tenancy::today()) {
            return Ok(Err(refusal));
        }
        if let Some(refusal) = barred(ports, scope, &set).await? {
            return Ok(Err(refusal));
        }
        if terms == offer.terms {
            return Ok(Ok(offer.id));
        }
        if let Err(refusal) = letter(ports, scope, &set.candidate, &terms).await? {
            return Ok(Err(refusal));
        }
        if offer.status == OfferStatus::Draft && offer.approval_request_id.is_none() {
            ports.offers().save_terms(scope, offer.id, &terms).await?;
            let told = about(&offer, &set, offer.status);
            record(
                ports,
                tenant,
                Some(user),
                AuditAction::OfferUpdated,
                OFFER_UPDATED,
                told,
            )
            .await?;

            return Ok(Ok(offer.id));
        }
        let versions = ports.offers().of_applications(scope, &[offer.application_id]).await?;
        let next = versions.iter().map(|one| one.version).max().unwrap_or(0) + 1;
        let replaced = Some(format!("Diganti versi {next}"));
        if let Err(refusal) = take_back(ports, tenant, user, &offer, &set, replaced).await? {
            return Ok(Err(refusal));
        }
        let id = add_version(
            ports,
            tenant,
            user,
            &set,
            terms.clone(),
            writing.client_key.clone(),
            next,
        )
        .await?;

        Ok(Ok(id))
    })
    .await
}

fn submission(user: &User, offer: &Offer, set: &Held) -> Submission {
    let details = &set.requisition.details;
    let terms = &offer.terms;
    let day = |date: Date| date.strftime("%d/%m/%Y").to_string();
    let detail = [
        format!("{} · gaji {} per bulan", terms.job_title, rupiah(terms.salary)),
        format!("maksimum permintaan {}", rupiah(details.salary_max)),
        format!("mulai {}", day(terms.start_date)),
        format!("berlaku sampai {}", day(terms.expires_on)),
    ]
    .join(" · ");

    Submission {
        subject: Subject::Offer,
        subject_id: offer.id,
        // The same people who answered the requisition answer what goes above it.
        employee_id: set.requisition.requested_by_employee_id,
        requested_by_sub: user.sub.clone(),
        title: format!(
            "Offer di atas anggaran {}: {}",
            set.requisition.number, set.candidate.details.full_name
        ),
        detail,
        evidence_url: None,
        checks: vec![Check::new(
            "Di atas maksimum per bulan",
            rupiah(terms.salary.saturating_sub(details.salary_max)),
            false,
        )],
        adjustable: None,
    }
}

/// Puts an offer above the requisition's maximum to an approver. One already waiting is left so.
pub async fn submit(ports: &impl Ports, tenant: &Tenant, user: &User, offer_id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        let Some((offer, set)) = hold_offer(ports, scope, offer_id).await? else {
            return Ok(Err(OfferRefusal::Unknown));
        };
        if offer.status == OfferStatus::PendingApproval {
            return Ok(Ok(()));
        }
        if let Err(refusal) = next_offer_status(offer.status, OfferAction::Submit) {
            return Ok(Err(refusal));
        }
        if !needs_approval(offer.terms.salary, set.requisition.details.salary_max) {
            return Ok(Err(OfferRefusal::NoApprovalNeeded));
        }
        if offer.approval_request_id.is_some() {
            return Ok(Err(OfferRefusal::TurnedDown));
        }
        if let Some(refusal) = barred(ports, scope, &set).await? {
            return Ok(Err(refusal));
        }
        if offer_lapsed(offer.terms.expires_on, tenancy::today()) {
            return Ok(Err(OfferRefusal::Expired));
        }
        let asked = run_approvals::submit(ports.approvals(), tenant, user, submission(user, &offer, &set)).await?;
        let stamp = OfferStamp::Submitted {
            approval_request_id: asked.id,
        };

        advance(
            ports,
            tenant,
            Some(user),
            &offer,
            &set,
            OfferAction::Submit,
            stamp,
            (AuditAction::OfferSubmitted, OFFER_SUBMITTED),
        )
        .await
    })
    .await
}

/// Answers the turn an offer waits on. Whoever asked may not.
pub async fn decide(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    actor: &Actor,
    offer_id: u64,
    reply: Reply<'_>,
) -> laravel::Result<Result<(), Refused>> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        let Some((offer, set)) = hold_offer(ports, scope, offer_id).await? else {
            return Ok(Err(Refused::Offer(OfferRefusal::Unknown)));
        };
        let asked = run_approvals::of(ports.approvals(), scope, Subject::Offer, &[offer_id]).await?;
        let Some(approval) = asked.first() else {
            return Ok(Err(Refused::Offer(OfferRefusal::Unknown)));
        };
        if actor.sub == approval.requested_by_sub {
            return Ok(Err(Refused::Offer(OfferRefusal::OwnRequest)));
        }
        let after = match run_approvals::decide(ports.approvals(), tenant, user, actor, approval.id, reply).await? {
            Ok(after) => after,
            Err(refusal) => return Ok(Err(Refused::Approval(refusal))),
        };
        let (action, told) = match after.state {
            State::Approved => (OfferAction::Approve, (AuditAction::OfferApproved, OFFER_APPROVED)),
            State::Rejected => (OfferAction::Reject, (AuditAction::OfferRejected, OFFER_REJECTED)),
            State::Pending | State::Cancelled => return Ok(Ok(())),
        };
        let moved = advance(ports, tenant, Some(user), &offer, &set, action, OfferStamp::None, told).await?;

        Ok(moved.map_err(Refused::Offer))
    })
    .await
}

/// Freezes the letter and hands it to the signature provider. Sending what was sent changes nothing.
/// HRMS does not send it to the candidate: whoever recruits downloads it and passes it on.
pub async fn send(ports: &impl Ports, tenant: &Tenant, user: &User, offer_id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        let Some((offer, set)) = hold_offer(ports, scope, offer_id).await? else {
            return Ok(Err(OfferRefusal::Unknown));
        };
        if offer.status == OfferStatus::Sent {
            return Ok(Ok(()));
        }
        if let Err(refusal) = next_offer_status(offer.status, OfferAction::Send) {
            return Ok(Err(refusal));
        }
        if offer.status == OfferStatus::Draft && needs_approval(offer.terms.salary, set.requisition.details.salary_max)
        {
            return Ok(Err(OfferRefusal::NeedsApproval));
        }
        if let Some(refusal) = barred(ports, scope, &set).await? {
            return Ok(Err(refusal));
        }
        if offer_lapsed(offer.terms.expires_on, tenancy::today()) {
            return Ok(Err(OfferRefusal::Expired));
        }
        let seats = seats(ports, scope, &set.requisition).await?;
        if seats.taken >= seats.headcount {
            return Ok(Err(OfferRefusal::NoSeat));
        }
        let (title, filled) = match letter(ports, scope, &set.candidate, &offer.terms).await? {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        };
        // Held locks make a second click wait and find it sent, so the provider is asked once.
        let reference = ports.letters().hand_over(&title, &filled).await?;
        let stamp = OfferStamp::Sent {
            letter: filled,
            provider: ports.letters().provider().to_owned(),
            reference,
            by_sub: user.sub.clone(),
            at: laravel::now().timestamp(),
        };

        advance(
            ports,
            tenant,
            Some(user),
            &offer,
            &set,
            OfferAction::Send,
            stamp,
            (AuditAction::OfferSent, OFFER_SENT),
        )
        .await
    })
    .await
}

fn reason_of(typed: Option<&str>) -> Result<Option<String>, OfferRefusal> {
    let reason = typed.unwrap_or_default().replace('\0', "").trim().to_owned();
    if reason.chars().count() > REASON {
        return Err(OfferRefusal::LongReason);
    }

    Ok((!reason.is_empty()).then_some(reason))
}

/// Records what the candidate answered. Accepting does not move the application: becoming an
/// employee is the conversion's.
pub async fn respond(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    offer_id: u64,
    outcome: Outcome,
    reason: Option<String>,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let reason = match reason_of(reason.as_deref()) {
        Ok(reason) => reason,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let (action, status, told) = match outcome {
        Outcome::Accepted => (
            OfferAction::Accept,
            OfferStatus::Accepted,
            (AuditAction::OfferAccepted, OFFER_ACCEPTED),
        ),
        Outcome::Declined => (
            OfferAction::Decline,
            OfferStatus::Declined,
            (AuditAction::OfferDeclined, OFFER_DECLINED),
        ),
        Outcome::NoResponse => (
            OfferAction::GiveUp,
            OfferStatus::NoResponse,
            (AuditAction::OfferUnanswered, OFFER_NO_RESPONSE),
        ),
    };

    db::transaction(async |_| {
        let Some((offer, set)) = hold_offer(ports, scope, offer_id).await? else {
            return Ok(Err(OfferRefusal::Unknown));
        };
        if offer.status == status {
            return Ok(Ok(()));
        }
        if let Err(refusal) = next_offer_status(offer.status, action) {
            return Ok(Err(refusal));
        }
        // Nobody answers for a place already filled by them.
        if converted(&set.candidate, &set.application) {
            return Ok(Err(OfferRefusal::CandidateHired));
        }
        if outcome == Outcome::Accepted {
            if offer_lapsed(offer.terms.expires_on, tenancy::today()) {
                return Ok(Err(OfferRefusal::Expired));
            }
            if !matches!(
                set.requisition.status,
                RequisitionStatus::Open | RequisitionStatus::OnHold | RequisitionStatus::Filled
            ) {
                return Ok(Err(OfferRefusal::NotOpen));
            }
            let seats = seats(ports, scope, &set.requisition).await?;
            if seats.taken >= seats.headcount {
                return Ok(Err(OfferRefusal::NoSeat));
            }
        } else if reason.is_none() {
            return Ok(Err(OfferRefusal::NeedsReason));
        }
        ports.team().settle(tenant, &reminder_key(offer.id)).await?;
        let reason = reason.clone().filter(|_| outcome != Outcome::Accepted);
        let done = advance(ports, tenant, actor, &offer, &set, action, ended(reason), told).await?;
        // Nobody at HR wrote this answer down, so whoever sent the offer is told of it.
        if done.is_ok() && actor.is_none() {
            let verb = if outcome == Outcome::Accepted {
                "menerima"
            } else {
                "menolak"
            };
            let said = format!("{} {verb} offer lewat tanda tangan", set.candidate.details.full_name);
            tell_sender(ports, tenant, &offer, &said).await?;
        }

        Ok(done)
    })
    .await
}

/// Says to whoever sent the offer what the signature provider brought back.
async fn tell_sender(ports: &impl Ports, tenant: &Tenant, offer: &Offer, said: &str) -> laravel::Result<()> {
    let Some(sender) = offer.sent_by_sub.as_deref() else {
        return Ok(());
    };
    let key = format!("ats:offer:{}:answer", offer.id);
    let link = format!("/ats/applications/{}", offer.application_id);

    ports.team().tell(tenant, sender, &key, said, Some(&link)).await
}

/// What the signature provider says of an offer letter. `None` when the reference names no offer.
/// A signature accepts the offer and a refusal declines it, both by the same rules as when HR
/// writes the answer down; one that can no longer be taken is left to whoever sent the offer.
pub async fn reported(
    ports: &impl Ports,
    tenant: &Tenant,
    reference: &str,
    report: SignatureReport,
    reason: Option<String>,
) -> laravel::Result<Option<Applied>> {
    let scope = TenantScope::of(tenant);
    let Some(offer) = ports.offers().by_reference(scope, reference).await? else {
        return Ok(None);
    };
    let (outcome, already, reason) = match report {
        SignatureReport::Viewed => return Ok(Some(Applied::Ignored)),
        SignatureReport::Signed => (Outcome::Accepted, OfferStatus::Accepted, None),
        SignatureReport::Declined => {
            let said = reason.filter(|text| !text.trim().is_empty());
            let said = said.unwrap_or_else(|| "Ditolak lewat penyedia tanda tangan.".to_owned());

            (Outcome::Declined, OfferStatus::Declined, Some(said))
        }
    };
    if offer.status == already {
        return Ok(Some(Applied::Duplicate));
    }
    if respond(ports, tenant, None, offer.id, outcome, reason).await?.is_ok() {
        return Ok(Some(Applied::Done));
    }
    // A signature that cannot be taken must not be lost in silence.
    if outcome == Outcome::Accepted && offer.status == OfferStatus::Sent {
        let said = "Offer ditandatangani, tetapi tidak bisa diterima otomatis. Periksa offernya.";
        tell_sender(ports, tenant, &offer, said).await?;
    }

    Ok(Some(Applied::Ignored))
}

/// Takes an offer back. Withdrawing what is withdrawn changes nothing.
pub async fn withdraw(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    offer_id: u64,
    reason: Option<String>,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let reason = match reason_of(reason.as_deref()) {
        Ok(reason) => reason,
        Err(refusal) => return Ok(Err(refusal)),
    };

    db::transaction(async |_| {
        let Some((offer, set)) = hold_offer(ports, scope, offer_id).await? else {
            return Ok(Err(OfferRefusal::Unknown));
        };
        if offer.status == OfferStatus::Withdrawn {
            return Ok(Ok(()));
        }

        take_back(ports, tenant, user, &offer, &set, reason.clone()).await
    })
    .await
}

/// Takes back what stands for an application that was rejected or withdrawn. Call it in the
/// transaction that ends the application, which holds the locks.
pub(super) async fn end_for_application(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    application_id: u64,
    reason: &str,
) -> laravel::Result<()> {
    take_back_where(ports, tenant, user, application_id, reason, OfferStatus::live).await
}

/// Takes back what still waits on an application that became an employee: an accepted offer is what
/// was agreed and stays. Call it in the transaction that converts.
pub(super) async fn end_unanswered(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    application_id: u64,
) -> laravel::Result<()> {
    let waits = |status: OfferStatus| status.live() && status != OfferStatus::Accepted;
    let reason = "Kandidat sudah menjadi karyawan";

    take_back_where(ports, tenant, user, application_id, reason, waits).await
}

async fn take_back_where(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    application_id: u64,
    reason: &str,
    wanted: impl Fn(OfferStatus) -> bool,
) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let live = ports
        .offers()
        .of_applications(scope, &[application_id])
        .await?
        .into_iter()
        .filter(|one| wanted(one.status));
    for offer in live {
        let Some(set) = hold(ports, scope, application_id).await? else {
            return Ok(());
        };
        // It was read under the locks this transaction holds, so it is still where it was.
        let _ = take_back(ports, tenant, user, &offer, &set, Some(reason.to_owned())).await?;
    }

    Ok(())
}

/// Moves the offers of an application that is being folded into another, after its own. Where both
/// have a live one, the one further along stays and the other is withdrawn. Call it in the
/// transaction that merges, before the folded application is removed.
pub(super) async fn fold(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    gone: u64,
    keep: u64,
) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let offers = ports.offers().of_applications(scope, &[gone, keep]).await?;
    let (mut moving, kept): (Vec<Offer>, Vec<Offer>) = offers.into_iter().partition(|one| one.application_id == gone);
    let live = |of: &[Offer]| of.iter().find(|one| one.status.live()).cloned();
    if let (Some(mine), Some(other)) = (live(&kept), live(&moving)) {
        let stays = stays_on_merge((mine.status, mine.id), (other.status, other.id));
        let dropped = if stays { other } else { mine };
        if let Some(set) = hold(ports, scope, dropped.application_id).await? {
            let reason = Some("Catatan kandidat digabung: offer lain yang berlaku dipertahankan".to_owned());
            let _ = take_back(ports, tenant, user, &dropped, &set, reason).await?;
        }
    }
    moving.sort_by_key(|one| one.version);
    let last = kept.iter().map(|one| one.version).max().unwrap_or(0);
    for (version, offer) in (last + 1..).zip(moving) {
        ports.offers().reassign(scope, offer.id, keep, version).await?;
    }

    Ok(())
}

/// Everything about one application's offers. `None` where there is no such application.
pub async fn of_application(
    ports: &impl Ports,
    scope: TenantScope,
    application_id: u64,
) -> laravel::Result<Option<OfferFile>> {
    let Some(application) = ports.pipeline().application(scope, application_id).await? else {
        return Ok(None);
    };
    let Some(candidate) = person(ports, scope, application.candidate_id).await? else {
        return Ok(None);
    };
    let Some(requisition) = ports.requisitions().find(scope, application.requisition_id).await? else {
        return Ok(None);
    };
    let set = Held {
        application,
        requisition,
        candidate,
    };
    let mut offers = ports.offers().of_applications(scope, &[application_id]).await?;
    offers.sort_by_key(|one| std::cmp::Reverse(one.version));
    let ids: Vec<u64> = offers.iter().map(|one| one.id).collect();
    let mut approvals: HashMap<u64, Request> = run_approvals::of(ports.approvals(), scope, Subject::Offer, &ids)
        .await?
        .into_iter()
        .map(|one| (one.subject_id, one))
        .collect();
    let blocked = barred(ports, scope, &set).await?;
    let seats = seats(ports, scope, &set.requisition).await?;
    let today = tenancy::today();
    let mut versions = Vec::new();
    let can_create = blocked.is_none() && !offers.iter().any(|one| one.status.live());
    for offer in offers {
        let letter = match &offer.letter {
            Some(sent) => Ok(sent.clone()),
            None => letter(ports, scope, &set.candidate, &offer.terms)
                .await?
                .map(|(_, filled)| filled),
        };
        let above_budget = needs_approval(offer.terms.salary, set.requisition.details.salary_max);
        let status = offer.status;
        let ready = blocked.is_none() && !offer_lapsed(offer.terms.expires_on, today);
        let draft = status == OfferStatus::Draft;

        versions.push(Version {
            send: ready && (status == OfferStatus::Approved || draft && !above_budget),
            submit: ready && draft && above_budget && offer.approval_request_id.is_none(),
            revise: blocked.is_none() && status.live() && status != OfferStatus::Accepted,
            withdraw: status.live(),
            respond: status == OfferStatus::Sent && !converted(&set.candidate, &set.application),
            approval: approvals.remove(&offer.id),
            above_budget,
            letter,
            offer,
        });
    }
    let templates = ports
        .letters()
        .templates(scope)
        .await?
        .into_iter()
        .map(|one| (one.id, one.details.name))
        .collect();

    Ok(Some(OfferFile {
        versions,
        salary_min: set.requisition.details.salary_min,
        salary_max: set.requisition.details.salary_max,
        templates,
        blocked,
        can_create,
        seats,
    }))
}

/// The letter of a sent offer as a PDF, noting who took it. `None` when there is none.
pub async fn download(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    offer_id: u64,
) -> laravel::Result<Option<Download>> {
    let scope = TenantScope::of(tenant);
    let Some(offer) = ports.offers().find(scope, offer_id).await? else {
        return Ok(None);
    };
    let Some(letter) = &offer.letter else {
        return Ok(None);
    };
    let Some(application) = ports.pipeline().application(scope, offer.application_id).await? else {
        return Ok(None);
    };
    let Some(requisition) = ports.requisitions().find(scope, application.requisition_id).await? else {
        return Ok(None);
    };
    let sender = offer.sent_by_sub.clone().unwrap_or_default();
    let names = ports.candidates().account_names(std::slice::from_ref(&sender)).await?;

    let heading = [
        format!("Surat penawaran · {} · {}", requisition.number, offer.terms.job_title),
        String::new(),
    ];
    let mut body: Vec<String> = letter.lines().map(str::to_owned).collect();
    body.extend([
        String::new(),
        format!(
            "Diterbitkan oleh {}, {}",
            names.get(&sender).map(String::as_str).unwrap_or_default(),
            offer.sent_at.map(tenancy::stamp).unwrap_or_default()
        ),
        format!(
            "Referensi: {} (SIMULASI, bukan tanda tangan elektronik tersertifikasi)",
            offer.provider_reference.as_deref().unwrap_or_default()
        ),
    ]);
    let contents = pdf::document(Paper::Portrait, &heading, &body);

    let entry = AuditEntry {
        action: AuditAction::OfferDownloaded,
        subject: format!("ats_candidate:{}", application.candidate_id),
        meta: json!({ "offer_id": offer.id, "version": offer.version }),
    };
    ports.journal().audit(tenant, Some(user), entry).await?;

    Ok(Some(Download {
        name: format!("surat-penawaran-{}-v{}.pdf", requisition.number, offer.version),
        mime: "application/pdf".to_owned(),
        contents,
    }))
}

/// Ends the sent offers whose last day has passed, by the company's calendar. Returns how many.
pub async fn expire_due(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let today = tenancy::today();
    let mut ended_now = 0;
    for waiting in ports.offers().sent(scope).await? {
        if !offer_lapsed(waiting.terms.expires_on, today) {
            continue;
        }
        let done = db::transaction(async |_| {
            let Some((offer, set)) = hold_offer(ports, scope, waiting.id).await? else {
                return Ok(Err(OfferRefusal::Unknown));
            };
            if offer.status != OfferStatus::Sent {
                return Ok(Err(OfferRefusal::BadStatus));
            }
            ports.team().settle(tenant, &reminder_key(offer.id)).await?;

            advance(
                ports,
                tenant,
                None,
                &offer,
                &set,
                OfferAction::Expire,
                ended(None),
                (AuditAction::OfferExpired, OFFER_EXPIRED),
            )
            .await
        })
        .await?;
        ended_now += usize::from(done.is_ok());
    }

    Ok(ended_now)
}

/// Reminds whoever sent an offer, once, shortly before its last day. Returns how many.
pub async fn remind_due(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let today = tenancy::today();
    let mut told = 0;
    for waiting in ports.offers().sent(scope).await? {
        if waiting.reminded_on.is_some() || !reminder_due(waiting.terms.expires_on, today) {
            continue;
        }
        told += db::transaction(async |_| {
            let Some((offer, set)) = hold_offer(ports, scope, waiting.id).await? else {
                return Ok::<_, laravel::Error>(0);
            };
            let Some(sender) = offer.sent_by_sub.clone() else {
                return Ok(0);
            };
            if offer.status != OfferStatus::Sent || offer.reminded_on.is_some() {
                return Ok(0);
            }
            let title = format!(
                "Offer untuk {} berakhir {}: catat jawabannya",
                set.candidate.details.full_name,
                offer.terms.expires_on.strftime("%d/%m/%Y")
            );
            let link = format!("/ats/applications/{}", offer.application_id);
            ports
                .team()
                .tell(tenant, &sender, &reminder_key(offer.id), &title, Some(&link))
                .await?;
            ports.offers().set_reminded(scope, offer.id, today).await?;

            Ok(1)
        })
        .await?;
    }

    Ok(told)
}
