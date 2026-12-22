//! A letter from its draft to the signed copy: HR signs as it sends, the employee reads and then
//! signs or refuses, and what the provider reports moves it on once.

use laravel::db;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::json;
use sha2::{Digest, Sha256};

use super::link_account as linking;
use super::manage_documents::take_back;
use crate::domains::employees::application::ports::{
    Files, Journal, Notices, OtherSignatures, Ports, SignatureProvider,
};
pub use crate::domains::employees::domain::Applied;
use crate::domains::employees::domain::repositories::{
    DocumentRepository, EmployeeRepository, EmploymentRepository, IdentityRepository, SignatureRepository,
};
use crate::domains::employees::domain::{
    AuditAction, AuditEntry, DocumentDetails, Employee, EmploymentChange, LetterValues, SignatureReport,
    SignatureRequest, SignatureState, fill, placeholders,
};
use crate::shared::auth::User;
use crate::shared::files::pdf::{self, Paper};
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

/// What HR picks for a new letter. A day left out is taken from the record.
pub struct Draft {
    pub template: u64,
    pub start_date: Option<Date>,
    pub end_date: Option<Date>,
}

pub enum Drafting {
    Done,
    NoTemplate,
    /// The record lacks these values.
    Missing(Vec<String>),
}

pub enum Sending {
    Done,
    NotADraft,
    /// The employee has no account to read and sign with.
    NoAccount,
}

/// A report about one letter, from the provider or from the employee's own page.
pub struct Report {
    pub event_id: String,
    pub report: SignatureReport,
    pub reason: Option<String>,
}

pub async fn of_employee(
    ports: &impl Ports,
    scope: TenantScope,
    employee: &Employee,
) -> laravel::Result<Vec<SignatureRequest>> {
    ports.signatures().of_employee(scope, employee.id).await
}

/// One letter as the employee may see it: theirs, and sent.
pub async fn own(
    ports: &impl Ports,
    scope: TenantScope,
    employee: &Employee,
    id: u64,
) -> laravel::Result<Option<SignatureRequest>> {
    Ok(ports
        .signatures()
        .find(scope, id)
        .await?
        .filter(|request| request.employee_id == employee.id && request.state != SignatureState::Draft))
}

/// Fills the template in for the employee and keeps it as a draft.
pub async fn draft(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &Employee,
    draft: Draft,
) -> laravel::Result<Drafting> {
    let scope = TenantScope::of(tenant);
    let Some(template) = ports.signatures().template(scope, draft.template).await? else {
        return Ok(Drafting::NoTemplate);
    };
    let changes = ports.employments().of_employee(scope, employee.id).await?;
    let contract_end = EmploymentChange::in_force(&changes).and_then(|change| change.terms.contract_end);
    let body = &template.details.body;
    // Read only when the letter asks for it.
    let nik = if placeholders(body).contains(&"nik") {
        let identity = ports.identities().of_employee(scope, employee.id).await?;
        identity.and_then(|identity| identity.nik)
    } else {
        None
    };
    let values = LetterValues {
        full_name: Some(employee.full_name.clone()),
        nik,
        job_title: employee.position.clone(),
        start_date: draft.start_date.or(employee.hire_date),
        end_date: draft.end_date.or(contract_end),
        ..LetterValues::default()
    };
    let letter = match fill(body, &values) {
        Ok(letter) => letter,
        Err(missing) => return Ok(Drafting::Missing(missing)),
    };

    db::transaction(async |_| {
        let request = SignatureRequest {
            id: 0,
            employee_id: employee.id,
            title: template.details.name.clone(),
            kind: template.details.kind,
            letter,
            state: SignatureState::Draft,
            provider: ports.provider().name().to_owned(),
            provider_reference: None,
            requested_by_sub: actor.sub.clone(),
            hr_name: None,
            hr_signed_at: None,
            viewed_at: None,
            signer_name: None,
            signed_at: None,
            declined_at: None,
            decline_reason: None,
            document_id: None,
            created_at: laravel::now().timestamp(),
        };
        let id = ports.signatures().add(scope, &request).await?;
        let entry = entry(AuditAction::SignatureRequested, employee, id);
        ports.journal().audit(tenant, Some(actor), entry).await
    })
    .await?;

    Ok(Drafting::Done)
}

/// HR's signature, and with it the letter goes to the employee. `404` when there is none.
pub async fn send(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> laravel::Result<Sending> {
    let scope = TenantScope::of(tenant);
    let Some(request) = ports.signatures().find(scope, id).await? else {
        return Err(laravel::abort_with(404, "Dokumen tidak ditemukan."));
    };
    if request.state != SignatureState::Draft {
        return Ok(Sending::NotADraft);
    }
    let employee = ports.employees().find(scope, request.employee_id).await?;
    let Some(employee) = employee else {
        return Err(laravel::abort_with(404, "Karyawan tidak ditemukan."));
    };
    let Some(account) = linking::account_of(ports, &employee).await? else {
        return Ok(Sending::NoAccount);
    };
    let reference = ports.provider().send(&request.title, &request.letter).await?;

    let sent = db::transaction(async |_| {
        if !ports.signatures().sent(scope, id, &reference, &actor.name).await? {
            return Ok(false);
        }
        let entry = entry(AuditAction::SignatureSent, &employee, id);
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(true)
    })
    .await?;
    if !sent {
        return Ok(Sending::NotADraft);
    }
    let title = format!("Ada dokumen untuk Anda tanda tangani: {}", request.title);
    let link = format!("/profile/signature-requests/{id}");
    ports
        .notices()
        .in_app(tenant, &account.sub, &waiting_key(id), &title, Some(&link))
        .await?;

    Ok(Sending::Done)
}

/// Where the notice to the one who should sign is kept.
fn waiting_key(id: u64) -> String {
    format!("signature:{id}")
}

/// Throws a draft away. `false` when it has been sent: what was sent stays on record.
pub async fn discard(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);
    let Some(request) = ports.signatures().find(scope, id).await? else {
        return Err(laravel::abort_with(404, "Dokumen tidak ditemukan."));
    };
    // Found within the branches the actor works in, so nobody else's draft goes, or goes unrecorded.
    let Some(employee) = ports.employees().find(scope, request.employee_id).await? else {
        return Err(laravel::abort_with(404, "Karyawan tidak ditemukan."));
    };

    db::transaction(async |_| {
        if !ports.signatures().discard(scope, id).await? {
            return Ok(false);
        }
        let entry = entry(AuditAction::SignatureDiscarded, &employee, id);
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(true)
    })
    .await
}

/// Takes in one report. The same event delivered again, and a report that comes too late or too
/// early, change nothing. A signature makes the signed copy and files it with the employee's papers.
/// `actor` is the employee signing here, `None` for the provider.
pub async fn receive(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    request: &SignatureRequest,
    report: Report,
) -> laravel::Result<Applied> {
    let scope = TenantScope::of(tenant);
    let signatures = ports.signatures();
    if signatures.seen(scope, &request.provider, &report.event_id).await? {
        return Ok(Applied::Duplicate);
    }
    let employee = ports.employees().find(scope, request.employee_id).await?;
    let (Some(to), Some(employee)) = (request.state.after(report.report), employee) else {
        signatures
            .note_event(scope, &request.provider, &report.event_id)
            .await?;
        return Ok(Applied::Ignored);
    };
    let signer = (to == SignatureState::Signed).then(|| employee.full_name.clone());
    // The file goes to disk before the rows that name it, as for an uploaded paper.
    let copy = match &signer {
        Some(signer) => Some(copy(ports, tenant, request, signer).await?),
        None => None,
    };
    let uploader = actor.map_or(request.requested_by_sub.as_str(), |actor| actor.sub.as_str());

    let mut written = false;
    let moved = db::transaction(async |_| {
        let moved = signatures
            .move_on(scope, request, to, signer.as_deref(), report.reason.as_deref())
            .await?;
        if !moved {
            return Ok(false);
        }
        signatures
            .note_event(scope, &request.provider, &report.event_id)
            .await?;
        if let Some(details) = &copy {
            let document = ports.documents().add(scope, employee.id, details, uploader).await?;
            signatures.attach(scope, request.id, document.id).await?;
        }
        let action = match to {
            SignatureState::Signed => Some(AuditAction::SignatureSigned),
            SignatureState::Declined => Some(AuditAction::SignatureDeclined),
            _ => None,
        };
        if let Some(action) = action {
            ports
                .journal()
                .audit(tenant, actor, entry(action, &employee, request.id))
                .await?;
        }
        written = true;

        Ok(true)
    })
    .await;
    // Nobody is named by the copy when another report got there first, or when writing failed.
    let unnamed = match &moved {
        Ok(moved) => !moved,
        Err(_) => !written,
    };
    if unnamed && let Some(details) = &copy {
        take_back(ports, &details.path).await;
    }
    if !moved? {
        return Ok(Applied::Ignored);
    }

    let told = match to {
        SignatureState::Signed => Some("menandatangani"),
        SignatureState::Declined => Some("menolak"),
        _ => None,
    };
    if let Some(verb) = told {
        ports.notices().settled(tenant, &waiting_key(request.id)).await?;
        let title = format!("{} {verb} {}", employee.full_name, request.title);
        let key = format!("signature:{}:{}", request.id, to.as_str());
        let link = format!("/employees/{}", employee.id);
        ports
            .notices()
            .in_app(tenant, &request.requested_by_sub, &key, &title, Some(&link))
            .await?;
    }

    Ok(Applied::Done)
}

/// What the provider says of a letter it holds, which may be an employee's or one that another part
/// of the application sent. `None` when nobody knows the reference.
pub async fn reported(
    ports: &impl Ports,
    tenant: &Tenant,
    reference: &str,
    report: Report,
) -> laravel::Result<Option<Applied>> {
    let scope = TenantScope::of(tenant);

    match ports.signatures().by_reference(scope, reference).await? {
        Some(letter) => receive(ports, tenant, None, &letter, report).await.map(Some),
        // Not an employee's letter: it may be one another part of the application sent.
        None => {
            ports
                .others()
                .receive(tenant, reference, report.report, report.reason)
                .await
        }
    }
}

/// The signed copy as a file on the private disk.
async fn copy(
    ports: &impl Ports,
    tenant: &Tenant,
    request: &SignatureRequest,
    signer: &str,
) -> laravel::Result<DocumentDetails> {
    let at = |when: Option<Timestamp>| {
        let when = when.unwrap_or_else(|| laravel::now().timestamp());
        tenancy::stamp(when)
    };
    let heading = [request.title.clone(), String::new()];
    let mut body: Vec<String> = request.letter.lines().map(str::to_owned).collect();
    body.extend([
        String::new(),
        "Ditandatangani secara elektronik (SIMULASI, bukan tanda tangan elektronik tersertifikasi).".to_owned(),
        format!(
            "Perusahaan : {}, {}",
            request.hr_name.as_deref().unwrap_or_default(),
            at(request.hr_signed_at)
        ),
        format!("Karyawan   : {signer}, {}", at(None)),
        format!(
            "Referensi  : {}",
            request.provider_reference.as_deref().unwrap_or_default()
        ),
    ]);
    let contents = pdf::document(Paper::Portrait, &heading, &body);

    Ok(DocumentDetails {
        kind: request.kind,
        name: format!("{} (ditandatangani).pdf", request.title.replace(['/', '\\'], "-")),
        mime: "application/pdf".to_owned(),
        size: contents.len() as u64,
        sha256: Sha256::digest(&contents)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
        path: ports.files().put(tenant, &contents).await?,
        expires_on: None,
    })
}

fn entry(action: AuditAction, employee: &Employee, request: u64) -> AuditEntry {
    AuditEntry {
        action,
        subject: employee.employee_number.clone(),
        meta: json!({ "signature_request": request }),
        before: None,
        after: None,
    }
}
