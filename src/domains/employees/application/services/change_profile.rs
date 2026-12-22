//! A person asks for their record to change, and someone who keeps such data decides. What is
//! agreed reaches the record the same way a change by HR does.

use laravel::db;
use serde_json::json;

use super::manage_documents::take_back;
use super::{manage_identity, update_employee};
use crate::domains::employees::application::ports::{Files, Journal, Notices, Ports};
use crate::domains::employees::domain::repositories::{
    EmployeeRepository, IdentityRepository, ProfileChangeRepository,
};
use crate::domains::employees::domain::{
    AuditAction, AuditEntry, Employee, EmployeeIdentity, Evidence, HistorySource, Note, ProfileChange, ProfileRefusal,
    ProfileRequest, ProfileRequestState, nik_taken,
};
use crate::domains::organization::{People as _, Ports as _, StructureRepository};
use crate::shared::auth::User;
use crate::shared::notifications::Aside;
use crate::shared::tenancy;
use crate::shared::tenancy::branch_access;
use crate::shared::tenancy::{Tenant, TenantScope};

/// A file as it came in, already found to be of an accepted type.
pub struct Paper {
    pub name: String,
    pub mime: String,
    pub contents: Vec<u8>,
}

pub type Outcome = laravel::Result<Result<ProfileRequest, ProfileRefusal>>;

fn key(id: u64) -> String {
    format!("profile-change:{id}")
}

pub async fn submit(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &Employee,
    change: ProfileChange,
    paper: Option<Paper>,
) -> Outcome {
    let scope = TenantScope::of(tenant);
    let held = ports.identities().of_employee(scope, employee.id).await?;
    let change = change.differing(employee, &held.unwrap_or_default());
    if change.fields().is_empty() {
        return Ok(Err(ProfileRefusal::NothingChanged));
    }
    if change.needs_proof() && paper.is_none() {
        return Ok(Err(ProfileRefusal::ProofRequired));
    }
    // The file first: should the row not be written it is taken away again below.
    let mut written = false;
    let evidence = match paper {
        Some(paper) => Some(Evidence {
            path: ports.files().put(tenant, &paper.contents).await?,
            name: paper.name,
            mime: paper.mime,
        }),
        None => None,
    };

    let added = db::transaction(async |_| {
        ports.organization().structure().lock(scope).await?;
        let waiting = ports
            .profile_changes()
            .of_employee(scope, employee.id)
            .await?
            .iter()
            .any(|one| one.state == ProfileRequestState::Pending);
        if waiting {
            return Ok(Err(ProfileRefusal::AlreadyWaiting));
        }
        let request = ports
            .profile_changes()
            .add(scope, employee.id, &actor.sub, &change, evidence.as_ref())
            .await?;
        let entry = entry(AuditAction::ProfileChangeRequested, employee, &request);
        ports.journal().audit(tenant, Some(actor), entry).await?;
        let title = waiting_title(employee);
        let aside = Aside {
            sub: &actor.sub,
            account: employee.user_id,
        };
        ports
            .notices()
            .profile_waiting(tenant, employee.id, &key(request.id), &title, aside)
            .await?;
        written = true;

        Ok::<_, laravel::Error>(Ok(request))
    })
    .await;
    // Once everything is written only the commit can fail, and it may have saved the row after all.
    let unnamed = match &added {
        Ok(outcome) => outcome.is_err(),
        Err(_) => !written,
    };
    if unnamed && let Some(evidence) = &evidence {
        take_back(ports, &evidence.path).await;
    }

    added
}

/// Takes back a request of one's own that still waits, with its paper.
pub async fn cancel(ports: &impl Ports, tenant: &Tenant, actor: &User, employee: &Employee, id: u64) -> Outcome {
    let scope = TenantScope::of(tenant);
    let taken = db::transaction(async |_| {
        ports.organization().structure().lock(scope).await?;
        let found = ports.profile_changes().find(scope, id).await?;
        let Some(request) = found.filter(|one| one.employee_id == employee.id) else {
            return Ok(Err(ProfileRefusal::NotFound));
        };
        let state = ProfileRequestState::Cancelled;
        if !ports
            .profile_changes()
            .settle(scope, id, state, &actor.sub, None)
            .await?
        {
            return Ok(Err(ProfileRefusal::NotPending));
        }
        let entry = entry(AuditAction::ProfileChangeCancelled, employee, &request);
        ports.journal().audit(tenant, Some(actor), entry).await?;
        ports.notices().settled(tenant, &key(id)).await?;

        Ok::<_, laravel::Error>(Ok(request))
    })
    .await?;
    if let Ok(request) = &taken
        && let Some(evidence) = &request.evidence
    {
        ports.files().remove(&evidence.path).await?;
    }

    Ok(taken)
}

/// Agrees to a request or turns it down. Whoever asked, and whoever it is about, can't.
pub async fn decide(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    approve: bool,
    note: Option<&str>,
) -> Outcome {
    let scope = TenantScope::of(tenant);
    let note = note.map(str::trim).filter(|note| !note.is_empty());

    db::transaction(async |_| {
        // Decisions take turns, so two can't both find the same request waiting.
        ports.organization().structure().lock(scope).await?;
        let Some(request) = ports.profile_changes().find(scope, id).await? else {
            return Ok(Err(ProfileRefusal::NotFound));
        };
        let Some(employee) = ports.employees().find(scope, request.employee_id).await? else {
            return Ok(Err(ProfileRefusal::NotFound));
        };
        if request.state != ProfileRequestState::Pending {
            return Ok(Err(ProfileRefusal::NotPending));
        }
        if request.requested_by_sub == actor.sub || employee.user_id == Some(actor.id) {
            return Ok(Err(ProfileRefusal::OwnRequest));
        }
        if !approve && note.is_none() {
            return Ok(Err(ProfileRefusal::ReasonRequired));
        }
        if approve && departed(ports, scope, employee.id).await? {
            return Ok(Err(ProfileRefusal::Departed));
        }
        if approve && !apply(ports, tenant, actor, &employee, &request.change).await? {
            return Ok(Err(ProfileRefusal::NikTaken));
        }
        let (state, action, title) = if approve {
            let title = "Perubahan data Anda disetujui.".to_owned();
            (ProfileRequestState::Approved, AuditAction::ProfileChangeApproved, title)
        } else {
            let title = format!("Perubahan data Anda ditolak: {}", note.unwrap_or_default());
            (ProfileRequestState::Rejected, AuditAction::ProfileChangeRejected, title)
        };
        ports
            .profile_changes()
            .settle(scope, id, state, &actor.sub, note)
            .await?;
        let entry = entry(action, &employee, &request);
        ports.journal().audit(tenant, Some(actor), entry).await?;
        ports.notices().settled(tenant, &key(id)).await?;
        ports
            .notices()
            .in_app(
                tenant,
                &request.requested_by_sub,
                &format!("{}:done", key(id)),
                &title,
                Some("/profile"),
            )
            .await?;

        Ok(Ok(request))
    })
    .await
}

async fn departed(ports: &impl Ports, scope: TenantScope, employee_id: u64) -> laravel::Result<bool> {
    let today = tenancy::today();
    let people = ports.organization().people().all(scope).await?;

    Ok(people
        .iter()
        .any(|person| person.id == employee_id && person.stopped_on(today).is_some()))
}

/// Closes what waits of those who left or may not sign in, with its paper. Returns how many.
pub async fn close_departed(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let mut papers = Vec::new();
    let closed = db::transaction(async |_| {
        ports.organization().structure().lock(scope).await?;
        let mut closed = 0;
        for request in ports.profile_changes().pending(scope).await? {
            let Some(employee) = ports.employees().find(scope, request.employee_id).await? else {
                continue;
            };
            let cancelled = ProfileRequestState::Cancelled;
            if !departed(ports, scope, employee.id).await?
                || !ports
                    .profile_changes()
                    .settle(scope, request.id, cancelled, "system", None)
                    .await?
            {
                continue;
            }
            let entry = entry(AuditAction::ProfileChangeCancelled, &employee, &request);
            ports.journal().audit(tenant, None, entry).await?;
            ports.notices().settled(tenant, &key(request.id)).await?;
            papers.extend(request.evidence.map(|evidence| evidence.path));
            closed += 1;
        }

        Ok::<_, laravel::Error>(closed)
    })
    .await?;
    for path in papers {
        ports.files().remove(&path).await?;
    }

    Ok(closed)
}

/// Asks whoever may decide only since it was made, and brings up again what has waited past the
/// queue's limit.
pub async fn chase(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    for request in ports.profile_changes().pending(scope).await? {
        let Some(employee) = ports.employees().find(scope, request.employee_id).await? else {
            continue;
        };
        let key = key(request.id);
        let title = waiting_title(&employee);
        let aside = || Aside {
            sub: &request.requested_by_sub,
            account: employee.user_id,
        };
        ports
            .notices()
            .profile_waiting(tenant, employee.id, &key, &title, aside())
            .await?;
        if let Some(again) = ports.notices().due(tenant, "profile_change", &key).await? {
            let title = again.title(&title);
            ports
                .notices()
                .profile_waiting(tenant, employee.id, &again.key, &title, aside())
                .await?;
        }
    }

    Ok(())
}

fn waiting_title(employee: &Employee) -> String {
    format!("Perubahan data {} menunggu keputusan.", employee.full_name)
}

/// Writes what was agreed. `false`, with nothing written, when the NIK is another's.
async fn apply(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &Employee,
    change: &ProfileChange,
) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);
    if let Some(nik) = &change.nik {
        ports.identities().take_nik(scope, nik).await?;
        if nik_taken(ports.employees(), ports.identities(), scope, nik, employee.id).await? {
            return Ok(false);
        }
    }
    let note = || Note {
        reason: "Pengajuan karyawan".to_owned(),
        effective_date: tenancy::today(),
        source: HistorySource::Profile,
    };
    if let Some(details) = change.onto_details(employee)
        && let Err(conflict) = update_employee::run(ports, tenant, actor, employee.clone(), details, note()).await?
    {
        return Err(laravel::Error::msg(format!(
            "the record refused the change: {conflict:?}"
        )));
    }
    let held = ports.identities().of_employee(scope, employee.id).await?;
    if let Some(identity) = change.onto_identity(&held.unwrap_or_default())
        && let Err(conflict) = manage_identity::update(ports, tenant, actor, employee, identity, note()).await?
    {
        return Err(laravel::Error::msg(format!(
            "the record refused the change: {conflict:?}"
        )));
    }

    Ok(true)
}

/// The latest of one's own, newest first.
pub async fn mine(ports: &impl Ports, scope: TenantScope, employee: &Employee) -> laravel::Result<Vec<ProfileRequest>> {
    ports.profile_changes().of_employee(scope, employee.id).await
}

/// Those waiting, of the employees the viewer may see.
pub async fn waiting(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<(ProfileRequest, Employee)>> {
    let mut waiting = Vec::new();
    for request in ports.profile_changes().pending(scope).await? {
        if !branch_access::sees(request.employee_id) {
            continue;
        }
        if let Some(employee) = ports.employees().find(scope, request.employee_id).await? {
            waiting.push((request, employee));
        }
    }

    Ok(waiting)
}

/// One request as whoever decides reads it: what is asked next to what the record says. The reading
/// is on the record before the numbers are handed over.
pub struct Review {
    pub request: ProfileRequest,
    pub employee: Employee,
    pub held: EmployeeIdentity,
}

pub async fn review(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> laravel::Result<Option<Review>> {
    let scope = TenantScope::of(tenant);
    let Some((request, employee)) = find(ports, scope, id).await? else {
        return Ok(None);
    };
    let held = ports.identities().of_employee(scope, employee.id).await?;
    let entry = entry(AuditAction::IdentityViewed, &employee, &request);
    ports.journal().audit(tenant, Some(actor), entry).await?;

    Ok(Some(Review {
        request,
        employee,
        held: held.unwrap_or_default(),
    }))
}

/// The paper that backs a request.
pub async fn evidence(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
) -> laravel::Result<Option<(Evidence, Vec<u8>)>> {
    let Some((request, employee)) = find(ports, TenantScope::of(tenant), id).await? else {
        return Ok(None);
    };
    let Some(evidence) = request.evidence.clone() else {
        return Ok(None);
    };
    let contents = ports.files().get(&evidence.path).await?;
    let entry = entry(AuditAction::DocumentDownloaded, &employee, &request);
    ports.journal().audit(tenant, Some(actor), entry).await?;

    Ok(Some((evidence, contents)))
}

async fn find(ports: &impl Ports, scope: TenantScope, id: u64) -> laravel::Result<Option<(ProfileRequest, Employee)>> {
    let Some(request) = ports.profile_changes().find(scope, id).await? else {
        return Ok(None);
    };
    if !branch_access::sees(request.employee_id) {
        return Ok(None);
    }
    let employee = ports.employees().find(scope, request.employee_id).await?;

    Ok(employee.map(|employee| (request, employee)))
}

/// The fields are named; what is in them never reaches the trail.
fn entry(action: AuditAction, employee: &Employee, request: &ProfileRequest) -> AuditEntry {
    AuditEntry {
        action,
        subject: employee.employee_number.clone(),
        meta: json!({ "profile_change": request.id, "fields": request.change.fields() }),
        before: None,
        after: None,
    }
}
