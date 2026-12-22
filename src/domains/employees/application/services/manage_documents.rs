//! Keeps an employee's papers, and notes every time one is read.

use laravel::db;
use laravel::time::civil::Date;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::domains::employees::application::ports::{Files, Journal, Ports};
use crate::domains::employees::domain::repositories::DocumentRepository;
use crate::domains::employees::domain::{AuditAction, AuditEntry, Document, DocumentDetails, DocumentKind, Employee};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// A file as it came in, already found to be of an accepted type.
pub struct Upload {
    pub kind: DocumentKind,
    pub name: String,
    pub mime: String,
    pub expires_on: Option<Date>,
    pub contents: Vec<u8>,
}

/// The employee's papers, the newest first.
pub async fn of_employee(
    ports: &impl Ports,
    scope: TenantScope,
    employee: &Employee,
) -> laravel::Result<Vec<Document>> {
    ports.documents().of_employee(scope, employee.id).await
}

/// The file goes to disk first, so that there is never a row without its file, and it is taken away
/// again when the row could not be written.
pub async fn add(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &Employee,
    upload: Upload,
) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let details = DocumentDetails {
        kind: upload.kind,
        name: plain_name(&upload.name),
        mime: upload.mime,
        size: upload.contents.len() as u64,
        sha256: Sha256::digest(&upload.contents)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
        path: ports.files().put(tenant, &upload.contents).await?,
        expires_on: upload.expires_on,
    };

    let mut written = false;
    let added = db::transaction(async |_| {
        let document = ports.documents().add(scope, employee.id, &details, &actor.sub).await?;
        let entry = entry(AuditAction::DocumentUploaded, employee, &document);
        ports.journal().audit(tenant, Some(actor), entry).await?;
        written = true;

        Ok(())
    })
    .await;
    // Once everything is written only the commit can fail, and it may have saved the row after all.
    if added.is_err() && !written {
        take_back(ports, &details.path).await;
    }

    added
}

/// Removes a file that no row names. Whatever left it so is the failure to report, not this one.
pub(super) async fn take_back(ports: &impl Ports, path: &str) {
    if let Err(error) = ports.files().remove(path).await {
        tracing::warn!("a file no row names was left on the disk: {error}");
    }
}

/// The file of one of the employee's papers. `None` when there is no such paper of theirs.
pub async fn read(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &Employee,
    id: u64,
) -> laravel::Result<Option<(Document, Vec<u8>)>> {
    let Some(document) = find(ports, tenant, employee, id).await? else {
        return Ok(None);
    };
    let contents = ports.files().get(&document.details.path).await?;
    let entry = entry(AuditAction::DocumentDownloaded, employee, &document);
    ports.journal().audit(tenant, Some(actor), entry).await?;

    Ok(Some((document, contents)))
}

/// Takes the paper off the record. `false` when there is no such paper of the employee's.
pub async fn remove(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &Employee,
    id: u64,
) -> laravel::Result<bool> {
    let Some(document) = find(ports, tenant, employee, id).await? else {
        return Ok(false);
    };
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        if !ports.documents().remove(scope, document.id).await? {
            return Ok(false);
        }
        let entry = entry(AuditAction::DocumentDeleted, employee, &document);
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(true)
    })
    .await
}

async fn find(ports: &impl Ports, tenant: &Tenant, employee: &Employee, id: u64) -> laravel::Result<Option<Document>> {
    let documents = of_employee(ports, TenantScope::of(tenant), employee).await?;

    Ok(documents.into_iter().find(|document| document.id == id))
}

fn entry(action: AuditAction, employee: &Employee, document: &Document) -> AuditEntry {
    AuditEntry {
        action,
        subject: employee.employee_number.clone(),
        meta: json!({ "document": document.id, "kind": document.details.kind }),
        before: None,
        after: None,
    }
}

/// The last part of the name the browser sent, fit to store and to offer back.
fn plain_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last.chars().filter(|c| !c.is_control()).take(200).collect();

    if clean.trim().is_empty() {
        "dokumen".to_owned()
    } else {
        clean
    }
}
