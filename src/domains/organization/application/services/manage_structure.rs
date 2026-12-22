//! Keeps departments and positions, and the records that name them in step.

use laravel::db;
use serde_json::json;

use crate::domains::organization::application::ports::{Journal, People, Ports};
use crate::domains::organization::domain::repositories::{
    AnnouncementRepository, PlaceRepository, StructureRepository,
};
use crate::domains::organization::domain::{
    AuditAction, AuditEntry, Branch, CHANGED, Department, DepartmentDetails, Field, Person, Position, PositionDetails,
    StructureRefusal, department_in_use, department_refusal, holders, position_refusal, same_name,
};
use crate::shared::auth::User;
use crate::shared::tenancy::branch_access;
use crate::shared::tenancy::{Tenant, TenantScope};

pub type Outcome = laravel::Result<Result<(), StructureRefusal>>;

/// The structure in use, each with how many people hold it now.
pub struct Overview {
    pub departments: Vec<(Department, usize)>,
    pub positions: Vec<(Position, usize)>,
    pub branches: Vec<Branch>,
    /// Who may be named to head a department: those still working here.
    pub people: Vec<Person>,
}

pub async fn overview(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Overview> {
    let people = ports.people().all(scope).await?;
    let working: Vec<Person> = people.iter().filter(|person| !person.incoming).cloned().collect();
    let departments = departments(ports, scope)
        .await?
        .into_iter()
        .map(|department| {
            let held = holders(&working, &department.name, |person| person.department.as_deref()).count();
            (department, held)
        })
        .collect();
    let positions = positions(ports, scope)
        .await?
        .into_iter()
        .map(|position| {
            let held = holders(&working, &position.title, |person| person.position.as_deref()).count();
            (position, held)
        })
        .collect();

    Ok(Overview {
        departments,
        positions,
        branches: branches(ports).await?,
        people: people
            .into_iter()
            .filter(|person| !person.has_left && branch_access::sees(person.id))
            .collect(),
    })
}

/// The departments in use.
pub async fn departments(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Department>> {
    let mut departments = ports.structure().departments(scope).await?;
    departments.retain(|department| !department.archived);

    Ok(departments)
}

/// Who heads the department a record names, when the structure says.
pub async fn head_of(ports: &impl Ports, scope: TenantScope, name: &str) -> laravel::Result<Option<u64>> {
    Ok(departments(ports, scope)
        .await?
        .into_iter()
        .find(|department| same_name(&department.name, name))
        .and_then(|department| department.head_employee_id))
}

/// The positions in use.
pub async fn positions(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Position>> {
    let mut positions = ports.structure().positions(scope).await?;
    positions.retain(|position| !position.archived);

    Ok(positions)
}

pub async fn branches(ports: &impl Ports) -> laravel::Result<Vec<Branch>> {
    ports.places().branches().await
}

/// Whether the tenant has set its structure up, which is when records follow it.
pub async fn uses_structure(ports: &impl Ports, scope: TenantScope) -> laravel::Result<bool> {
    Ok(!departments(ports, scope).await?.is_empty() || !positions(ports, scope).await?.is_empty())
}

pub async fn save_department(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: Option<u64>,
    details: DepartmentDetails,
) -> Outcome {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.structure().lock(scope).await?;
        let departments = ports.structure().departments(scope).await?;
        let current = departments
            .iter()
            .find(|department| Some(department.id) == id && !department.archived);
        if id.is_some() && current.is_none() {
            return Ok(Err(StructureRefusal::NotFound));
        }
        if let Some(refusal) = department_refusal(&departments, id, &details) {
            return Ok(Err(refusal));
        }
        if let Some(head) = details.head_employee_id
            && !ports
                .people()
                .all(scope)
                .await?
                .iter()
                .any(|person| person.id == head && !person.has_left)
        {
            return Ok(Err(StructureRefusal::HeadUnknown));
        }

        let mut renamed = 0;
        let saved = match current {
            Some(current) => {
                ports.structure().update_department(scope, current.id, &details).await?;
                if current.name != details.name {
                    renamed = ports
                        .people()
                        .rename(scope, Field::Department, &current.name, &details.name)
                        .await?;
                    ports
                        .announcements()
                        .rename_department(scope, &current.name, &details.name)
                        .await?;
                }
                current.id
            }
            None => ports.structure().add_department(scope, &details).await?.id,
        };
        let entry = AuditEntry {
            action: AuditAction::DepartmentSaved,
            subject: format!("department:{saved}"),
            meta: json!({
                "code": details.code,
                "parent": details.parent_id,
                "head": details.head_employee_id,
                "renamed_records": renamed,
            }),
        };
        record(ports, tenant, actor, entry, "department", saved).await?;

        Ok(Ok(()))
    })
    .await
}

pub async fn archive_department(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> Outcome {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.structure().lock(scope).await?;
        let departments = ports.structure().departments(scope).await?;
        let Some(department) = departments.iter().find(|one| one.id == id && !one.archived) else {
            return Ok(Err(StructureRefusal::NotFound));
        };
        let positions = ports.structure().positions(scope).await?;
        let people = ports.people().all(scope).await?;
        if let Some(refusal) = department_in_use(&departments, &positions, &people, department) {
            return Ok(Err(refusal));
        }

        ports.structure().archive_department(scope, id).await?;
        let entry = AuditEntry {
            action: AuditAction::DepartmentArchived,
            subject: format!("department:{id}"),
            meta: json!({ "code": department.code }),
        };
        record(ports, tenant, actor, entry, "department", id).await?;

        Ok(Ok(()))
    })
    .await
}

pub async fn save_position(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: Option<u64>,
    details: PositionDetails,
) -> Outcome {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.structure().lock(scope).await?;
        let positions = ports.structure().positions(scope).await?;
        let current = positions
            .iter()
            .find(|position| Some(position.id) == id && !position.archived);
        if id.is_some() && current.is_none() {
            return Ok(Err(StructureRefusal::NotFound));
        }
        let departments = ports.structure().departments(scope).await?;
        if let Some(refusal) = position_refusal(&departments, &positions, id, &details) {
            return Ok(Err(refusal));
        }

        let mut renamed = 0;
        let saved = match current {
            Some(current) => {
                ports.structure().update_position(scope, current.id, &details).await?;
                if current.title != details.title {
                    renamed = ports
                        .people()
                        .rename(scope, Field::Position, &current.title, &details.title)
                        .await?;
                }
                current.id
            }
            None => ports.structure().add_position(scope, &details).await?.id,
        };
        let entry = AuditEntry {
            action: AuditAction::PositionSaved,
            subject: format!("position:{saved}"),
            meta: json!({ "code": details.code, "level": details.level, "renamed_records": renamed }),
        };
        record(ports, tenant, actor, entry, "position", saved).await?;

        Ok(Ok(()))
    })
    .await
}

pub async fn archive_position(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> Outcome {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.structure().lock(scope).await?;
        let positions = ports.structure().positions(scope).await?;
        let Some(position) = positions.iter().find(|one| one.id == id && !one.archived) else {
            return Ok(Err(StructureRefusal::NotFound));
        };
        let people = ports.people().all(scope).await?;
        let held = holders(&people, &position.title, |person| person.position.as_deref())
            .next()
            .is_some();
        if held {
            return Ok(Err(StructureRefusal::HasPeople));
        }

        ports.structure().archive_position(scope, id).await?;
        let entry = AuditEntry {
            action: AuditAction::PositionArchived,
            subject: format!("position:{id}"),
            meta: json!({ "code": position.code }),
        };
        record(ports, tenant, actor, entry, "position", id).await?;

        Ok(Ok(()))
    })
    .await
}

/// The trail and the event of one change. Call it in the transaction that made it.
async fn record(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    entry: AuditEntry,
    kind: &'static str,
    id: u64,
) -> laravel::Result<()> {
    let subject = entry.subject.clone();
    let payload = json!({ "kind": kind, "id": id, "action": entry.action.as_str() });
    ports.journal().audit(tenant, Some(actor), entry).await?;
    ports
        .journal()
        .publish(tenant, Some(actor), CHANGED, &subject, payload)
        .await
}
