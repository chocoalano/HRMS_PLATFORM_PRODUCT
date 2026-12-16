//! The file of identity, tax, insurance and bank numbers, for those who report them outside. One
//! person asks, another approves, and the one who asked has a day to take it. It says on itself
//! that it is secret, who took it, when and what for, and the trail keeps the same.

use std::collections::HashMap;

use laravel::db;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use crate::domains::employees::application::commands::EmployeeFilters;
use crate::domains::employees::application::ports::{Journal, Notices, Ports};
use crate::domains::employees::application::services::export_employees::{Format, applied};
use crate::domains::employees::domain::repositories::{
    AccountDirectory, EmployeeRepository, ExportRequestRepository, IdentityRepository, PermissionRepository,
};
use crate::domains::employees::domain::{
    Account, AuditAction, AuditEntry, Decision, HOURS_TO_DOWNLOAD, IdentityRequest, RequestState, Wanted,
};
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::files::spreadsheet::{self, safe_cell};
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

const HEADER: [&str; 10] = [
    "employee_number",
    "full_name",
    "nik",
    "npwp",
    "ptkp_status",
    "bpjs_health",
    "bpjs_employment",
    "bank_name",
    "bank_account",
    "bank_holder",
];
/// How many requests the page lists.
const LISTED: u64 = 10;
/// Where the requests are decided and the files taken.
const PAGE: &str = "/employee-reports";

/// Where the notice of a request that waits is kept.
fn waiting_key(id: u64) -> String {
    format!("identity-export:{id}")
}

/// Those who may approve: everyone, besides the asker, who could have asked.
pub async fn approvers(ports: &impl Ports, tenant: &Tenant, except_sub: &str) -> laravel::Result<Vec<Account>> {
    let permissions = ports.permissions();
    let exporters = permissions.holding(tenant, permission::EMPLOYEES_EXPORT).await?;
    let trusted = permissions.holding(tenant, permission::EMPLOYEES_SENSITIVE).await?;

    Ok(trusted
        .into_iter()
        .filter(|person| person.sub != except_sub)
        .filter(|person| exporters.iter().any(|exporter| exporter.sub == person.sub))
        .collect())
}

/// Records the request and puts it in the bell of everyone who may approve it.
pub async fn request(ports: &impl Ports, tenant: &Tenant, actor: &User, wanted: Wanted) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        let request = ports.export_requests().add(scope, &actor.sub, &wanted).await?;
        record(
            ports,
            tenant,
            actor,
            AuditAction::IdentityExportRequested,
            &request,
            json!({}),
        )
        .await?;

        ask(ports, tenant, &actor.name, &request).await
    })
    .await
}

/// Asks whoever may approve only since it was made. One whose asker may no longer be told of
/// anything is left be: there is nobody to hand the file to.
pub async fn chase(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let accounts = ports.accounts();
    for request in ports.export_requests().pending(scope).await? {
        let Some(asker) = accounts.by_sub(&request.requested_by_sub).await? else {
            continue;
        };
        if accounts.may_be_told(scope, asker.id).await? {
            ask(ports, tenant, &asker.name, &request).await?;
        }
    }

    Ok(())
}

/// Puts a waiting request in the bell of those who may approve it now, once each. With nobody who
/// may, whoever manages access is told.
async fn ask(ports: &impl Ports, tenant: &Tenant, asker: &str, request: &IdentityRequest) -> laravel::Result<()> {
    let title = format!("{asker} meminta export data identitas: {}", request.wanted.purpose);
    let key = waiting_key(request.id);
    let approvers = approvers(ports, tenant, &request.requested_by_sub).await?;
    for approver in &approvers {
        ports
            .notices()
            .in_app(tenant, &approver.sub, &key, &title, Some(PAGE))
            .await?;
    }
    if approvers.is_empty() {
        ports.notices().stuck(tenant, &key, &title).await?;
    }

    Ok(())
}

/// What came of deciding a request.
#[derive(Debug, PartialEq, Eq)]
pub enum Decided {
    Done,
    NotFound,
    /// Nobody approves what they asked for themselves.
    OwnRequest,
    AlreadyDecided,
}

pub async fn decide(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    approve: bool,
) -> laravel::Result<Decided> {
    let scope = TenantScope::of(tenant);
    let Some(request) = ports.export_requests().find(scope, id).await? else {
        return Ok(Decided::NotFound);
    };
    if request.requested_by_sub == actor.sub {
        return Ok(Decided::OwnRequest);
    }
    let (decision, action, word) = match approve {
        true => (Decision::Approved, AuditAction::IdentityExportApproved, "disetujui"),
        false => (Decision::Rejected, AuditAction::IdentityExportRejected, "ditolak"),
    };
    let expires: Option<Timestamp> = approve.then(|| {
        let now = laravel::now().timestamp();
        now.checked_add(HOURS_TO_DOWNLOAD.hours())
            .expect("a day from now is a time")
    });

    db::transaction(async |_| {
        let written = ports
            .export_requests()
            .decide(scope, id, &actor.sub, decision, expires)
            .await?;
        if !written {
            return Ok(Decided::AlreadyDecided);
        }
        record(ports, tenant, actor, action, &request, json!({})).await?;
        ports.notices().settled(tenant, &waiting_key(id)).await?;
        let key = format!("{}:{word}", waiting_key(id));
        let title = format!("Permintaan export data identitas Anda {word} oleh {}.", actor.name);
        ports
            .notices()
            .in_app(tenant, &request.requested_by_sub, &key, &title, Some(PAGE))
            .await?;

        Ok(Decided::Done)
    })
    .await
}

/// What came of asking for the file of a request.
pub enum Taken {
    File(Vec<u8>, Format),
    /// No such request of this person's.
    NotFound,
    NotApproved,
    Expired,
}

/// The file of an approved request, made from the records as they are now, with its audit event.
/// As with the employee export, no event means no file.
pub async fn take(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> laravel::Result<Taken> {
    let scope = TenantScope::of(tenant);
    let found = ports.export_requests().find(scope, id).await?;
    let Some(request) = found.filter(|request| request.requested_by_sub == actor.sub) else {
        return Ok(Taken::NotFound);
    };
    match request.state(laravel::now().timestamp()) {
        RequestState::Approved => {}
        RequestState::Expired => return Ok(Taken::Expired),
        RequestState::Pending | RequestState::Rejected => return Ok(Taken::NotApproved),
    }
    let Some(format) = Format::parse(Some(&request.wanted.format)) else {
        return Ok(Taken::NotFound);
    };

    let filters = EmployeeFilters {
        q: None,
        status: request.wanted.status,
        department: None,
        page: None,
    };
    let employees = ports.employees().matching(scope, &filters.criteria()).await?;
    let mut identities = ports.identities().all(scope).await?;

    // The same width as every other row, which CSV asks for.
    let mut notice = vec![String::new(); HEADER.len()];
    notice[0] = safe_cell(&format!(
        "RAHASIA. Diekspor oleh {} ({}) pada {}. Keperluan: {}",
        actor.name,
        actor.email,
        tenancy::stamp(laravel::now().timestamp()),
        request.wanted.purpose,
    ));
    let mut rows = vec![notice, HEADER.iter().map(|name| (*name).to_owned()).collect()];
    for employee in &employees {
        let identity = identities.remove(&employee.id).unwrap_or_default();
        rows.push(
            [
                Some(employee.employee_number.clone()),
                Some(employee.full_name.clone()),
                identity.nik,
                identity.npwp,
                identity.ptkp_status,
                identity.bpjs_health,
                identity.bpjs_employment,
                identity.bank_name,
                identity.bank_account,
                identity.bank_holder,
            ]
            .into_iter()
            .map(|value| safe_cell(&value.unwrap_or_default()))
            .collect(),
        );
    }
    let bytes = match format {
        Format::Csv => spreadsheet::csv_bytes(&rows)?,
        _ => spreadsheet::xlsx_bytes(&rows)?,
    };
    let meta = json!({
        "format": format.extension(),
        "count": employees.len(),
        "filters": applied(&filters),
        "approved_by": request.decided_by_sub,
    });
    record(ports, tenant, actor, AuditAction::IdentityExported, &request, meta).await?;

    Ok(Taken::File(bytes, format))
}

/// The latest requests with the names of who asked and who decided.
pub async fn listed(
    ports: &impl Ports,
    tenant: &Tenant,
) -> laravel::Result<Vec<(IdentityRequest, String, Option<String>)>> {
    let requests = ports.export_requests().recent(TenantScope::of(tenant), LISTED).await?;
    let mut names: HashMap<String, String> = HashMap::new();
    for request in &requests {
        for sub in std::iter::once(&request.requested_by_sub).chain(request.decided_by_sub.iter()) {
            if !names.contains_key(sub)
                && let Some(account) = ports.accounts().by_sub(sub).await?
            {
                names.insert(sub.clone(), account.name);
            }
        }
    }
    let name = |sub: &String| names.get(sub).cloned();

    Ok(requests
        .into_iter()
        .map(|request| {
            let asked = name(&request.requested_by_sub).unwrap_or_else(|| "Akun dihapus".to_owned());
            let decided = request.decided_by_sub.as_ref().and_then(name);

            (request, asked, decided)
        })
        .collect())
}

/// One step of a request in the trail: which request, what it is for, and `more` of that step.
async fn record(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    action: AuditAction,
    request: &IdentityRequest,
    more: Value,
) -> laravel::Result<()> {
    let mut meta = json!({ "request": request.id, "purpose": request.wanted.purpose });
    if let (Some(meta), Some(more)) = (meta.as_object_mut(), more.as_object()) {
        meta.extend(more.clone());
    }
    let entry = AuditEntry {
        action,
        subject: "employees".to_owned(),
        meta,
        before: None,
        after: None,
    };

    ports.journal().audit(tenant, Some(actor), entry).await
}
