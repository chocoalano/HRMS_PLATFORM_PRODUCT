//! How long a candidate's record is kept, what a candidate asks to have removed, and the removing.
//! Removing cannot be undone: each record is looked at again under the lock before anything of it
//! goes, and files go before the rows that name them, so that a failure is tried again.

use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::time::civil::Date;
use serde_json::json;

use super::manage_pipeline;
use crate::domains::approvals::{Subject, run_approvals};
use crate::domains::ats::application::commands::Requesting;
use crate::domains::ats::application::ports::{Journal, Ports, Team, Vault};
use crate::domains::ats::domain::repositories::{
    CandidateRepository, InterviewRepository, OfferRepository, PipelineRepository, RetentionRepository,
};
use crate::domains::ats::domain::{
    Application, ApplicationStatus, AuditAction, AuditEntry, CANDIDATE_REMOVED, Candidate, CandidateRefusal,
    CandidateStatus, Consent, DATA_REQUEST_CANCELLED, DATA_REQUESTED, DataRequest, DataRequestKind, Held,
    NewDataRequest, Removal, RetentionRefusal, RetentionSettings, TERM_BOUND_VERSION, kept_until, removal_due,
    valid_months,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{self, Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, CandidateRefusal>>;

/// What stands in the approvals where an offer named a candidate and their pay.
const REDACTED: &str = "Offer (data kandidat telah dihapus)";

/// The company's own settings, or the usual ones.
pub async fn settings(ports: &impl Ports, scope: TenantScope) -> laravel::Result<RetentionSettings> {
    Ok(ports.retention().settings(scope).await?.unwrap_or_default())
}

pub async fn save_settings(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    asked: RetentionSettings,
) -> laravel::Result<Result<(), RetentionRefusal>> {
    let scope = TenantScope::of(tenant);
    if !valid_months(asked.months) {
        return Ok(Err(RetentionRefusal::BadMonths));
    }

    db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        if settings(ports, scope).await? == asked {
            return Ok(Ok(()));
        }
        ports.retention().save_settings(scope, asked, &user.sub).await?;
        let entry = AuditEntry {
            action: AuditAction::RetentionSettingsSaved,
            subject: "ats_retention_settings".to_owned(),
            meta: json!({ "months": asked.months, "mode": asked.mode.as_str() }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;

        Ok(Ok(()))
    })
    .await
}

async fn note(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    action: AuditAction,
    event: &'static str,
    candidate_id: u64,
    request: (u64, DataRequestKind),
) -> laravel::Result<()> {
    let subject = format!("ats_candidate:{candidate_id}");
    let meta = json!({ "candidate_id": candidate_id, "request_id": request.0, "kind": request.1.as_str() });
    let entry = AuditEntry {
        action,
        subject: subject.clone(),
        meta: meta.clone(),
    };
    ports.journal().audit(tenant, Some(user), entry).await?;

    ports.journal().publish(tenant, Some(user), event, &subject, meta).await
}

/// Writes down that a candidate takes their consent back, or asks to be erased. At once their
/// consents no longer count, what runs of theirs ends and they leave the talent pool; their data goes
/// at the next daily run. Recording the same kind again changes nothing.
pub async fn record_request(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    candidate_id: u64,
    asked: Requesting,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    if asked.received_on > tenancy::today() {
        return Ok(Err(CandidateRefusal::RequestFuture));
    }

    db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        let Some(candidate) = manage_pipeline::person(ports, scope, candidate_id).await? else {
            return Ok(Err(CandidateRefusal::Unknown));
        };
        let requests = ports.retention().requests_of(scope, candidate_id).await?;
        if let Some(waiting) = requests.iter().find(|one| one.waits()) {
            return Ok(if waiting.kind == asked.kind {
                Ok(())
            } else {
                Err(CandidateRefusal::RequestPending)
            });
        }
        let new = NewDataRequest {
            candidate_id,
            kind: asked.kind,
            method: asked.method,
            received_on: asked.received_on,
            recorded_by_sub: user.sub.clone(),
        };
        let made = ports.retention().add_request(scope, new).await?;
        ports
            .retention()
            .withdraw_consents(scope, candidate_id, made.id)
            .await?;
        let reason = match asked.kind {
            DataRequestKind::Withdrawal => "Persetujuan data dicabut",
            DataRequestKind::Erasure => "Kandidat meminta datanya dihapus",
        };
        let hired = candidate.status == CandidateStatus::Hired;
        let running: Vec<Application> = ports
            .pipeline()
            .applications_of_candidates(scope, &[candidate_id])
            .await?
            .into_iter()
            // The application someone was hired from is what made them an employee.
            .filter(|one| one.status.runs() && !(hired && one.status == ApplicationStatus::Hired))
            .collect();
        for application in running {
            let ending = manage_pipeline::Ending::Withdrawn;
            manage_pipeline::end(ports, tenant, user, &application, ending, reason).await?;
        }
        if candidate.talent_pool {
            ports.candidates().set_talent_pool(scope, candidate_id, false).await?;
        }
        manage_pipeline::settle_standing(ports, scope, candidate_id).await?;
        let request = (made.id, made.kind);
        note(
            ports,
            tenant,
            user,
            AuditAction::DataRequestRecorded,
            DATA_REQUESTED,
            candidate_id,
            request,
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// Takes back a request recorded by mistake, before it was carried out: the consents it took count
/// again. What it ended stays ended.
pub async fn cancel_request(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    candidate_id: u64,
    request_id: u64,
) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        let requests = ports.retention().requests_of(scope, candidate_id).await?;
        let Some(request) = requests.into_iter().find(|one| one.id == request_id && one.waits()) else {
            return Ok(Err(CandidateRefusal::Unknown));
        };
        ports.retention().cancel_request(scope, request.id, true).await?;
        note(
            ports,
            tenant,
            user,
            AuditAction::DataRequestCancelled,
            DATA_REQUEST_CANCELLED,
            candidate_id,
            (request.id, request.kind),
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// A consent obtained since a request waits replaces it: the request is taken back, and the consents
/// it took stay taken. One obtained before is refused. Call it in the transaction that records the
/// consent, which holds the candidates lock.
pub(super) async fn superseded(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    candidate_id: u64,
    obtained_on: Date,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let requests = ports.retention().requests_of(scope, candidate_id).await?;
    let Some(request) = requests.into_iter().find(DataRequest::waits) else {
        return Ok(Ok(()));
    };
    if obtained_on < request.received_on {
        return Ok(Err(CandidateRefusal::ConsentBeforeRequest));
    }
    ports.retention().cancel_request(scope, request.id, false).await?;
    note(
        ports,
        tenant,
        user,
        AuditAction::DataRequestCancelled,
        DATA_REQUEST_CANCELLED,
        candidate_id,
        (request.id, request.kind),
    )
    .await?;

    Ok(Ok(()))
}

/// What the retention rules look at of one record.
fn held_of(candidate: &Candidate, consents: &[Consent], applications: &[Application], asked: bool) -> Held {
    let consent = consents
        .iter()
        .filter(|one| one.candidate_id == candidate.id && !one.withdrawn)
        // The latest; of two on one day, the one that promised less binding a limit.
        .max_by_key(|one| (one.term.obtained_on, one.text_version != TERM_BOUND_VERSION))
        .map(|one| (one.term, one.text_version == TERM_BOUND_VERSION));

    Held {
        status: candidate.status,
        created_on: tenancy::date_of(candidate.created_at),
        closed_on: candidate.closed_on,
        running: applications
            .iter()
            .any(|one| one.candidate_id == candidate.id && one.status.runs()),
        consent,
        purged: candidate.purged_on.is_some(),
        asked,
    }
}

/// The requests of one candidate, and until when their record is kept.
pub struct Keeping {
    /// The newest first.
    pub requests: Vec<DataRequest>,
    /// None while nothing sets a day: an application runs, or a hired record was already cleared.
    pub kept_until: Option<Date>,
    /// Who recorded the requests, by their platform id.
    pub recorders: HashMap<String, String>,
}

pub async fn of_candidate(ports: &impl Ports, scope: TenantScope, candidate: &Candidate) -> laravel::Result<Keeping> {
    let requests = ports.retention().requests_of(scope, candidate.id).await?;
    let consents = ports.candidates().consents(scope, &[candidate.id]).await?;
    let applications = ports
        .pipeline()
        .applications_of_candidates(scope, &[candidate.id])
        .await?;
    let asked = requests.iter().any(DataRequest::waits);
    let held = held_of(candidate, &consents, &applications, asked);
    let months = settings(ports, scope).await?.months;

    let subs: Vec<String> = requests.iter().map(|one| one.recorded_by_sub.clone()).collect();
    let recorders = ports.candidates().account_names(&subs).await?;

    Ok(Keeping {
        requests,
        kept_until: kept_until(&held, months),
        recorders,
    })
}

/// The requests that wait for the next run, with the candidate of each.
pub async fn waiting(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<(DataRequest, Candidate)>> {
    let requests = ports.retention().waiting_requests(scope).await?;
    let ids: Vec<u64> = requests.iter().map(|one| one.candidate_id).collect();
    let candidates: HashMap<u64, Candidate> = ports
        .candidates()
        .by_ids(scope, &ids)
        .await?
        .into_iter()
        .map(|one| (one.id, one))
        .collect();

    Ok(requests
        .into_iter()
        .filter_map(|request| {
            let candidate = candidates.get(&request.candidate_id)?.clone();

            Some((request, candidate))
        })
        .collect())
}

/// What one run removed, and how many it could not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Removed {
    pub purged: usize,
    pub anonymized: usize,
    pub deleted: usize,
    pub failed: usize,
}

/// Removes what is past the time it is kept, and what candidates asked to have removed. One record
/// that cannot be removed is counted and left for the next run; the rest go on.
pub async fn run_due(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<Removed> {
    let scope = TenantScope::of(tenant);
    let today = tenancy::today();
    let settings = settings(ports, scope).await?;
    let asked: HashSet<u64> = ports
        .retention()
        .waiting_requests(scope)
        .await?
        .into_iter()
        .map(|one| one.candidate_id)
        .collect();
    let candidates = ports.candidates().holding(scope).await?;
    let ids: Vec<u64> = candidates.iter().map(|one| one.id).collect();
    let consents = ports.candidates().consents(scope, &ids).await?;
    let applications = ports.pipeline().applications_of_candidates(scope, &ids).await?;
    let due = candidates.iter().filter(|candidate| {
        let held = held_of(candidate, &consents, &applications, asked.contains(&candidate.id));
        removal_due(&held, settings, today).is_some()
    });

    let mut removed = Removed::default();
    for candidate in due {
        match Box::pin(remove(ports, tenant, candidate.id, settings, today)).await {
            Ok(Some(Removal::Purge)) => removed.purged += 1,
            Ok(Some(Removal::Anonymize)) => removed.anonymized += 1,
            Ok(Some(Removal::Delete)) => removed.deleted += 1,
            Ok(None) => {}
            Err(error) => {
                tracing::error!(tenant_id = %tenant.sso_tenant_id, "candidate {} not removed: {error}", candidate.id);
                removed.failed += 1;
            }
        }
    }

    Ok(removed)
}

/// Removes one record, if it is still due once everything about it is held.
async fn remove(
    ports: &impl Ports,
    tenant: &Tenant,
    candidate_id: u64,
    settings: RetentionSettings,
    today: Date,
) -> laravel::Result<Option<Removal>> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        let Some(candidate) = manage_pipeline::person(ports, scope, candidate_id).await? else {
            return Ok(None);
        };
        let consents = ports.candidates().consents(scope, &[candidate_id]).await?;
        let applications = ports
            .pipeline()
            .applications_of_candidates(scope, &[candidate_id])
            .await?;
        let requests = ports.retention().requests_of(scope, candidate_id).await?;
        let asked = requests.iter().any(DataRequest::waits);
        let held = held_of(&candidate, &consents, &applications, asked);
        let Some(removal) = removal_due(&held, settings, today) else {
            return Ok(None);
        };

        let application_ids: Vec<u64> = applications.iter().map(|one| one.id).collect();
        let interviews = ports.interviews().of_applications(scope, &application_ids).await?;
        let offers = ports.offers().of_applications(scope, &application_ids).await?;
        // The files first: one that stays leaves its row naming it, and the next run tries again.
        let cvs = [&candidate.cv, &candidate.shared_cv];
        for cv in cvs.into_iter().flatten() {
            ports.vault().remove(&cv.path).await?;
        }
        for evidence in consents.iter().filter_map(|one| one.evidence.as_ref()) {
            ports.vault().remove(&evidence.path).await?;
        }
        let offer_ids: Vec<u64> = offers.iter().map(|one| one.id).collect();
        run_approvals::redact(ports.approvals(), tenant, Subject::Offer, &offer_ids, REDACTED).await?;
        for id in &offer_ids {
            ports.team().forget(tenant, &format!("ats:offer:{id}:")).await?;
        }
        for interview in &interviews {
            let told = format!("ats:interview:{}:", interview.id);
            ports.team().forget(tenant, &told).await?;
        }
        ports.retention().forget_text(scope, &application_ids).await?;
        ports.retention().forget_files(scope, candidate_id, today).await?;
        ports.retention().fulfil_requests(scope, candidate_id).await?;
        let action = match removal {
            Removal::Purge => {
                // Contacts written back since the hire go again.
                ports.candidates().strip(scope, candidate_id).await?;
                AuditAction::CandidatePurged
            }
            Removal::Anonymize => {
                ports.retention().anonymize(scope, candidate_id).await?;
                AuditAction::CandidateAnonymized
            }
            Removal::Delete => {
                ports.retention().delete(scope, candidate_id).await?;
                AuditAction::CandidateDeleted
            }
        };
        let subject = format!("ats_candidate:{candidate_id}");
        let meta = json!({ "candidate_id": candidate_id, "how": removal.as_str(), "asked": asked });
        let entry = AuditEntry {
            action,
            subject: subject.clone(),
            meta: meta.clone(),
        };
        ports.journal().audit(tenant, None, entry).await?;
        ports
            .journal()
            .publish(tenant, None, CANDIDATE_REMOVED, &subject, meta)
            .await?;

        Ok(Some(removal))
    })
    .await
}
