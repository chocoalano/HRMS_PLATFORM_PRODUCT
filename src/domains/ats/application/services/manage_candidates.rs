//! Keeping candidates: who they are, the consent that allows it, their CV, and folding two records of
//! one person into one. Nothing of a person goes into the audit trail or the outbox, only ids.

use std::collections::HashMap;

use laravel::db;
use laravel::pagination::Paginator;
use laravel::time::civil::Date;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{manage_pipeline, manage_retention};
use crate::domains::ats::application::commands::{Consenting, Registration, Upload};
use crate::domains::ats::application::ports::{Journal, Ports, Vault};
use crate::domains::ats::domain::repositories::{CandidateRepository, RetentionRepository};
use crate::domains::ats::domain::{
    AuditAction, AuditEntry, CANDIDATE_CREATED, CANDIDATE_UPDATED, CANDIDATES_MERGED, CONSENT_RECORDED,
    CONSENT_VERSION, CV_UPLOADED, Candidate, CandidateDetails, CandidateFilter, CandidateRefusal, CandidateStatus,
    Consent, ConsentMethod, ConsentTerm, Cv, DataRequest, Evidence, FileType, Identity, Match, NewCandidate,
    NewConsent, Search, TALENT_POOL_CHANGED, consent_covers, consent_expiry, download_name, duplicate_of, file_type,
    normalize_email, normalize_phone, prepare,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{self, Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, CandidateRefusal>>;

/// The largest CV or evidence, as the form also says.
pub const MAX_FILE_BYTES: usize = 5 * 1024 * 1024;

/// Candidates on one page of the list.
pub const PER_PAGE: u64 = 25;

/// A record with everything its page shows.
pub struct CandidateFile {
    pub candidate: Candidate,
    /// The newest first.
    pub consents: Vec<Consent>,
    /// Other records that look like the same person.
    pub duplicates: Vec<(Candidate, Match)>,
    /// Who recorded the consents, by their platform id.
    pub recorders: HashMap<String, String>,
}

/// A file as it is handed back to whoever may have it.
pub struct Download {
    pub name: String,
    pub mime: String,
    pub contents: Vec<u8>,
}

fn holds_a_person(candidate: &Candidate) -> bool {
    candidate.merged_into_id.is_none() && candidate.status != CandidateStatus::Anonymized
}

pub(super) fn digest(contents: &[u8]) -> String {
    Sha256::digest(contents)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The audit line and, when the rest of the platform should know, the event. Call it in the
/// transaction that made the change.
pub(super) async fn record(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    action: AuditAction,
    event: Option<&'static str>,
    candidate_id: u64,
    meta: Value,
) -> laravel::Result<()> {
    let subject = format!("ats_candidate:{candidate_id}");
    let mut payload = json!({ "candidate_id": candidate_id });
    if let (Value::Object(payload), Value::Object(meta)) = (&mut payload, &meta) {
        payload.extend(meta.clone());
    }
    let entry = AuditEntry {
        action,
        subject: subject.clone(),
        meta,
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;
    if let Some(name) = event {
        ports
            .journal()
            .publish(tenant, Some(actor), name, &subject, payload)
            .await?;
    }

    Ok(())
}

/// The days a consent obtained on `obtained_on` holds, when it may be recorded `today`.
pub(super) fn term(obtained_on: Date, today: Date) -> Result<ConsentTerm, CandidateRefusal> {
    if obtained_on > today {
        return Err(CandidateRefusal::ConsentFuture);
    }
    let term = ConsentTerm {
        obtained_on,
        expires_on: consent_expiry(obtained_on),
    };
    if !consent_covers(&term, today) {
        return Err(CandidateRefusal::ConsentExpired);
    }

    Ok(term)
}

/// What a consent's evidence is, when it is one that may be kept.
fn evidence_of(method: ConsentMethod, evidence: Option<&Upload>) -> Result<Option<FileType>, CandidateRefusal> {
    let Some(upload) = evidence else {
        return match method {
            ConsentMethod::UploadedForm => Err(CandidateRefusal::EvidenceRequired),
            _ => Ok(None),
        };
    };
    match file_type(&upload.contents) {
        Some(kind @ (FileType::Pdf | FileType::Png | FileType::Jpeg)) if upload.contents.len() <= MAX_FILE_BYTES => {
            Ok(Some(kind))
        }
        _ => Err(CandidateRefusal::BadEvidence),
    }
}

/// The first other record that is the same person, leaving out `itself`.
pub(super) fn first_duplicate(identity: &Identity, known: &[Candidate], itself: Option<u64>) -> Option<(u64, Match)> {
    known
        .iter()
        .filter(|other| Some(other.id) != itself)
        .find_map(|other| duplicate_of(identity, &other.details.identity()).map(|found| (other.id, found)))
}

/// Keeps the evidence, if any, and the consent. Call it in the transaction.
async fn keep_consent(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    candidate_id: u64,
    method: ConsentMethod,
    term: ConsentTerm,
    evidence: Option<(&Upload, FileType)>,
) -> laravel::Result<Consent> {
    let evidence = match evidence {
        Some((upload, kind)) => Some(Evidence {
            path: ports.vault().put(tenant, &upload.contents).await?,
            mime: kind.mime().to_owned(),
            sha256: digest(&upload.contents),
        }),
        None => None,
    };
    let new = NewConsent {
        text_version: CONSENT_VERSION.to_owned(),
        method,
        term,
        evidence,
        recorded_by_sub: actor.sub.clone(),
    };

    ports
        .candidates()
        .add_consent(TenantScope::of(tenant), candidate_id, new)
        .await
}

/// Keeps a new candidate with the consent that allows it. A form sent twice keeps one. A record that
/// looks like the same person stops it, unless whoever sends it says it is someone else.
pub async fn register(ports: &impl Ports, tenant: &Tenant, user: &User, asked: Registration) -> Done<Candidate> {
    let scope = TenantScope::of(tenant);
    let today = tenancy::today();
    let details = match prepare(asked.details, today) {
        Ok(details) => details,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let consent = &asked.consent;
    let term = match term(consent.obtained_on, today) {
        Ok(term) => term,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let kind = match evidence_of(consent.method, consent.evidence.as_ref()) {
        Ok(kind) => kind,
        Err(refusal) => return Ok(Err(refusal)),
    };

    db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        if let Some(key) = &asked.client_key
            && let Some(made) = ports.candidates().by_client_key(scope, &user.sub, key).await?
        {
            return Ok(Ok(made));
        }
        if !asked.allow_duplicate {
            let identity = details.identity();
            let known = ports
                .candidates()
                .sharing(scope, std::slice::from_ref(&identity))
                .await?;
            if let Some((id, found)) = first_duplicate(&identity, &known, None) {
                return Ok(Err(CandidateRefusal::Duplicate(found, id)));
            }
        }
        let new = NewCandidate {
            details: details.clone(),
            client_key: asked.client_key.clone(),
            created_by_sub: user.sub.clone(),
        };
        let made = ports.candidates().add(scope, new).await?;
        let evidence = consent.evidence.as_ref().zip(kind);
        let kept = keep_consent(ports, tenant, user, made.id, consent.method, term, evidence).await?;
        record(
            ports,
            tenant,
            user,
            AuditAction::CandidateCreated,
            Some(CANDIDATE_CREATED),
            made.id,
            json!({ "consent_id": kept.id }),
        )
        .await?;

        Ok(Ok(made))
    })
    .await
}

/// The names of the fields that differ, which is all the audit keeps of an edit.
fn changed(before: &CandidateDetails, after: &CandidateDetails) -> Vec<&'static str> {
    [
        ("full_name", before.full_name != after.full_name),
        ("email", before.email != after.email),
        ("phone", before.phone != after.phone),
        ("birth_date", before.birth_date != after.birth_date),
        ("source", before.source != after.source),
        ("source_note", before.source_note != after.source_note),
    ]
    .into_iter()
    .filter_map(|(name, differs)| differs.then_some(name))
    .collect()
}

pub async fn update(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    id: u64,
    details: CandidateDetails,
    allow_duplicate: bool,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let details = match prepare(details, tenancy::today()) {
        Ok(details) => details,
        Err(refusal) => return Ok(Err(refusal)),
    };

    db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        let Some(found) = ports.candidates().find(scope, id).await?.filter(holds_a_person) else {
            return Ok(Err(CandidateRefusal::Unknown));
        };
        let fields = changed(&found.details, &details);
        if fields.is_empty() {
            return Ok(Ok(()));
        }
        if !allow_duplicate {
            let (before, after) = (found.details.identity(), details.identity());
            let known = ports.candidates().sharing(scope, std::slice::from_ref(&after)).await?;
            // What already looked alike before the edit was let through then.
            let fresh: Vec<Candidate> = known
                .into_iter()
                .filter(|other| duplicate_of(&before, &other.details.identity()).is_none())
                .collect();
            if let Some((other, found)) = first_duplicate(&after, &fresh, Some(id)) {
                return Ok(Err(CandidateRefusal::Duplicate(found, other)));
            }
        }
        ports.candidates().save_details(scope, id, &details).await?;
        record(
            ports,
            tenant,
            user,
            AuditAction::CandidateUpdated,
            Some(CANDIDATE_UPDATED),
            id,
            json!({ "fields": fields }),
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

pub async fn set_talent_pool(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64, on: bool) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        let Some(found) = ports.candidates().find(scope, id).await?.filter(holds_a_person) else {
            return Ok(Err(CandidateRefusal::Unknown));
        };
        if found.talent_pool == on {
            return Ok(Ok(()));
        }
        ports.candidates().set_talent_pool(scope, id, on).await?;
        record(
            ports,
            tenant,
            user,
            AuditAction::TalentPoolChanged,
            Some(TALENT_POOL_CHANGED),
            id,
            json!({ "talent_pool": on }),
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// Records that consent was obtained again. The same day, way and evidence twice is one record.
pub async fn record_consent(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    id: u64,
    consent: Consenting,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let term = match term(consent.obtained_on, tenancy::today()) {
        Ok(term) => term,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let kind = match evidence_of(consent.method, consent.evidence.as_ref()) {
        Ok(kind) => kind,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let sha256 = consent.evidence.as_ref().map(|upload| digest(&upload.contents));

    db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        if ports
            .candidates()
            .find(scope, id)
            .await?
            .filter(holds_a_person)
            .is_none()
        {
            return Ok(Err(CandidateRefusal::Unknown));
        }
        if let Err(refusal) = manage_retention::superseded(ports, tenant, user, id, term.obtained_on).await? {
            return Ok(Err(refusal));
        }
        let kept = ports.candidates().consents(scope, &[id]).await?;
        let again = kept.iter().any(|one| {
            !one.withdrawn
                && one.method == consent.method
                && one.term == term
                && one.text_version == CONSENT_VERSION
                && one.evidence.as_ref().map(|evidence| &evidence.sha256) == sha256.as_ref()
        });
        if again {
            return Ok(Ok(()));
        }
        let evidence = consent.evidence.as_ref().zip(kind);
        let kept = keep_consent(ports, tenant, user, id, consent.method, term, evidence).await?;
        record(
            ports,
            tenant,
            user,
            AuditAction::ConsentRecorded,
            Some(CONSENT_RECORDED),
            id,
            json!({ "consent_id": kept.id }),
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// The evidence of one consent, noting who took it. `None` when there is none such.
pub async fn evidence(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    candidate_id: u64,
    consent_id: u64,
) -> laravel::Result<Option<Download>> {
    let scope = TenantScope::of(tenant);
    if ports
        .candidates()
        .find(scope, candidate_id)
        .await?
        .filter(holds_a_person)
        .is_none()
    {
        return Ok(None);
    }
    let kept = ports.candidates().consents(scope, &[candidate_id]).await?;
    let Some(evidence) = kept
        .into_iter()
        .find(|one| one.id == consent_id)
        .and_then(|one| one.evidence)
    else {
        return Ok(None);
    };
    let contents = ports.vault().get(&evidence.path).await?;
    record(
        ports,
        tenant,
        user,
        AuditAction::ConsentEvidenceViewed,
        None,
        candidate_id,
        json!({ "consent_id": consent_id }),
    )
    .await?;
    let extension = match evidence.mime.as_str() {
        "application/pdf" => "pdf",
        "image/png" => "png",
        _ => "jpg",
    };

    Ok(Some(Download {
        name: format!("bukti-persetujuan-{candidate_id}-{consent_id}.{extension}"),
        mime: evidence.mime,
        contents,
    }))
}

/// Which of a candidate's two CVs: the one as they sent it, or the one with no way to reach them in
/// it, which those who interview may read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Which {
    Whole,
    Shared,
}

impl Which {
    fn of(self, candidate: &Candidate) -> Option<&Cv> {
        match self {
            Self::Whole => candidate.cv.as_ref(),
            Self::Shared => candidate.shared_cv.as_ref(),
        }
    }
}

async fn set(ports: &impl Ports, scope: TenantScope, id: u64, which: Which, cv: Option<&Cv>) -> laravel::Result<()> {
    match which {
        Which::Whole => ports.candidates().set_cv(scope, id, cv).await,
        Which::Shared => ports.candidates().set_shared_cv(scope, id, cv).await,
    }
}

/// Puts a file on the record in place of the one before, or takes it away with `None`. The same file
/// again changes nothing.
async fn replace_cv(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    id: u64,
    which: Which,
    upload: Option<Upload>,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let kind = match &upload {
        None => None,
        Some(upload) => match file_type(&upload.contents) {
            Some(kind @ (FileType::Pdf | FileType::Docx)) if upload.contents.len() <= MAX_FILE_BYTES => Some(kind),
            _ => return Ok(Err(CandidateRefusal::BadCv)),
        },
    };
    let file = upload
        .zip(kind)
        .map(|(upload, kind)| (digest(&upload.contents), upload, kind));

    let replaced = db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        let Some(found) = ports.candidates().find(scope, id).await?.filter(holds_a_person) else {
            return Ok(Err(CandidateRefusal::Unknown));
        };
        let old = which.of(&found).cloned();
        let same = match &file {
            Some((sha256, ..)) => old.as_ref().is_some_and(|cv| &cv.sha256 == sha256),
            None => old.is_none(),
        };
        if same {
            return Ok(Ok(None));
        }
        let cv = match &file {
            Some((sha256, upload, kind)) => Some(Cv {
                path: ports.vault().put(tenant, &upload.contents).await?,
                name: download_name(&upload.name, *kind, "cv"),
                mime: kind.mime().to_owned(),
                sha256: sha256.clone(),
            }),
            None => None,
        };
        set(ports, scope, id, which, cv.as_ref()).await?;
        let (action, event) = match (which, &cv) {
            (Which::Whole, _) => (AuditAction::CvUploaded, Some(CV_UPLOADED)),
            (Which::Shared, Some(_)) => (AuditAction::SharedCvUploaded, None),
            (Which::Shared, None) => (AuditAction::SharedCvRemoved, None),
        };
        let meta = json!({ "replaced": old.is_some() });
        record(ports, tenant, user, action, event, id, meta).await?;

        Ok::<_, laravel::Error>(Ok(old))
    })
    .await?;

    match replaced {
        // The old file is let go only once the record points at the new one.
        Ok(Some(old)) => {
            ports.vault().remove(&old.path).await?;

            Ok(Ok(()))
        }
        Ok(None) => Ok(Ok(())),
        Err(refusal) => Ok(Err(refusal)),
    }
}

/// Puts a CV on the record, in place of the one before. The same file again changes nothing.
pub async fn attach_cv(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64, upload: Upload) -> Done<()> {
    replace_cv(ports, tenant, user, id, Which::Whole, Some(upload)).await
}

/// The same of the CV without contacts.
pub async fn attach_shared_cv(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64, upload: Upload) -> Done<()> {
    replace_cv(ports, tenant, user, id, Which::Shared, Some(upload)).await
}

pub async fn remove_shared_cv(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64) -> Done<()> {
    replace_cv(ports, tenant, user, id, Which::Shared, None).await
}

async fn download(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    id: u64,
    which: Which,
) -> laravel::Result<Option<Download>> {
    let scope = TenantScope::of(tenant);
    let Some(cv) = ports
        .candidates()
        .find(scope, id)
        .await?
        .filter(holds_a_person)
        .and_then(|candidate| which.of(&candidate).cloned())
    else {
        return Ok(None);
    };
    let contents = ports.vault().get(&cv.path).await?;
    let meta = match which {
        Which::Whole => json!({}),
        Which::Shared => json!({ "without_contacts": true }),
    };
    record(ports, tenant, user, AuditAction::CvDownloaded, None, id, meta).await?;

    Ok(Some(Download {
        name: cv.name,
        mime: cv.mime,
        contents,
    }))
}

/// The CV, noting who took it. `None` when there is none.
pub async fn download_cv(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    id: u64,
) -> laravel::Result<Option<Download>> {
    download(ports, tenant, user, id, Which::Whole).await
}

/// The CV without contacts, noting who took it.
pub async fn download_shared_cv(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    id: u64,
) -> laravel::Result<Option<Download>> {
    download(ports, tenant, user, id, Which::Shared).await
}

/// Folds the record `other` into `keep`: its consents and applications move over, what `keep` lacks
/// is filled in from it, and nothing of the person stays behind in it. Folding twice changes nothing.
/// Returns how many requisitions both had applied for, whose two applications were made one.
pub async fn merge(ports: &impl Ports, tenant: &Tenant, user: &User, keep: u64, other: u64) -> Done<usize> {
    let scope = TenantScope::of(tenant);
    if keep == other {
        return Ok(Err(CandidateRefusal::CannotMerge));
    }

    let dropped = db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        let Some(kept) = ports.candidates().find(scope, keep).await?.filter(holds_a_person) else {
            return Ok(Err(CandidateRefusal::Unknown));
        };
        let Some(gone) = ports.candidates().find(scope, other).await? else {
            return Ok(Err(CandidateRefusal::Unknown));
        };
        if gone.merged_into_id == Some(keep) {
            return Ok(Ok((Vec::new(), 0)));
        }
        if !holds_a_person(&gone) {
            return Ok(Err(CandidateRefusal::Unknown));
        }
        if gone.status == CandidateStatus::Hired {
            return Ok(Err(CandidateRefusal::CannotMerge));
        }
        if duplicate_of(&gone.details.identity(), &kept.details.identity()).is_none() {
            return Ok(Err(CandidateRefusal::NotDuplicate));
        }
        // A request left on the emptied record is never carried out, and one on the record kept would
        // end what the other one brings.
        for id in [keep, other] {
            let requests = ports.retention().requests_of(scope, id).await?;
            if requests.iter().any(DataRequest::waits) {
                return Ok(Err(CandidateRefusal::MergeWaiting));
            }
        }

        let filled = filled_from(&kept.details, &gone.details);
        let fields = changed(&kept.details, &filled);
        if !fields.is_empty() {
            ports.candidates().save_details(scope, keep, &filled).await?;
        }
        let mut spare = Vec::new();
        for (which, theirs, own) in [
            (Which::Whole, gone.cv, &kept.cv),
            (Which::Shared, gone.shared_cv, &kept.shared_cv),
        ] {
            match (own, theirs) {
                (None, Some(cv)) => set(ports, scope, keep, which, Some(&cv)).await?,
                (_, cv) => spare.extend(cv),
            }
        }
        if gone.talent_pool && !kept.talent_pool {
            ports.candidates().set_talent_pool(scope, keep, true).await?;
        }
        ports.candidates().move_consents(scope, other, keep).await?;
        ports.retention().move_requests(scope, other, keep).await?;
        // The retention clock of the merged record runs from the later of the two ends.
        if gone.closed_on > kept.closed_on {
            ports
                .candidates()
                .set_standing(scope, keep, kept.status, gone.closed_on)
                .await?;
        }
        let combined = manage_pipeline::fold(ports, tenant, user, keep, other).await?;
        ports.candidates().empty_into(scope, other, keep).await?;
        manage_pipeline::settle_standing(ports, scope, keep).await?;
        record(
            ports,
            tenant,
            user,
            AuditAction::CandidatesMerged,
            Some(CANDIDATES_MERGED),
            keep,
            json!({ "merged_candidate_id": other, "combined_requisition_ids": combined }),
        )
        .await?;

        Ok::<_, laravel::Error>(Ok((spare, combined.len())))
    })
    .await?;

    match dropped {
        Ok((spare, combined)) => {
            for cv in spare {
                ports.vault().remove(&cv.path).await?;
            }

            Ok(Ok(combined))
        }
        Err(refusal) => Ok(Err(refusal)),
    }
}

/// `kept`, with what it lacks taken from `gone`.
fn filled_from(kept: &CandidateDetails, gone: &CandidateDetails) -> CandidateDetails {
    CandidateDetails {
        full_name: kept.full_name.clone(),
        email: kept.email.clone().or_else(|| gone.email.clone()),
        phone: kept.phone.clone().or_else(|| gone.phone.clone()),
        birth_date: kept.birth_date.or(gone.birth_date),
        source: kept.source,
        source_note: match kept.source_note.is_empty() {
            true => gone.source_note.clone(),
            false => kept.source_note.clone(),
        },
    }
}

/// What someone typed to find a candidate, read as a name, an email and a phone number.
pub fn search_for(typed: &str) -> Option<Search> {
    let text = typed.trim();
    (!text.is_empty()).then(|| Search {
        text: text.to_owned(),
        email: normalize_email(text),
        phone: normalize_phone(text),
    })
}

/// A page of the list, and each listed candidate's latest consent.
pub async fn list(
    ports: &impl Ports,
    scope: TenantScope,
    filter: &CandidateFilter,
    typed: Option<&str>,
    page: Option<u64>,
) -> laravel::Result<(Paginator<Candidate>, HashMap<u64, Consent>)> {
    let search = typed.and_then(search_for);
    let found = ports
        .candidates()
        .search(scope, filter, search.as_ref(), PER_PAGE, page)
        .await?;
    let ids: Vec<u64> = found.items().iter().map(|one| one.id).collect();
    let mut latest: HashMap<u64, Consent> = HashMap::new();
    for consent in ports.candidates().consents(scope, &ids).await? {
        if consent.withdrawn {
            continue;
        }
        let longer = latest
            .get(&consent.candidate_id)
            .is_none_or(|held| consent.term.expires_on > held.term.expires_on);
        if longer {
            latest.insert(consent.candidate_id, consent);
        }
    }

    Ok((found, latest))
}

/// One record, without noting that anyone looked. Used to tell where a folded record went.
pub async fn find(ports: &impl Ports, scope: TenantScope, id: u64) -> laravel::Result<Option<Candidate>> {
    ports.candidates().find(scope, id).await
}

/// Everything about one candidate, their contacts included, noting who looked.
pub async fn open(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64) -> laravel::Result<Option<CandidateFile>> {
    let scope = TenantScope::of(tenant);
    let Some(candidate) = ports.candidates().find(scope, id).await?.filter(holds_a_person) else {
        return Ok(None);
    };
    let consents = ports.candidates().consents(scope, &[id]).await?;
    let identity = candidate.details.identity();
    let duplicates = ports
        .candidates()
        .sharing(scope, std::slice::from_ref(&identity))
        .await?
        .into_iter()
        .filter(|other| other.id != id)
        .filter_map(|other| duplicate_of(&identity, &other.details.identity()).map(|found| (other, found)))
        .collect();
    let subs: Vec<String> = consents.iter().map(|one| one.recorded_by_sub.clone()).collect();
    let recorders = ports.candidates().account_names(&subs).await?;
    record(ports, tenant, user, AuditAction::CandidateViewed, None, id, json!({})).await?;

    Ok(Some(CandidateFile {
        candidate,
        consents,
        duplicates,
        recorders,
    }))
}
