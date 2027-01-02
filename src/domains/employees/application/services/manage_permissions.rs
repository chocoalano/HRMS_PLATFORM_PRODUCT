//! Who in a tenant may do what: the roles and direct permissions of the people in it.

use laravel::db;
use laravel::pagination::Paginator;
use serde_json::json;

use crate::domains::employees::application::ports::{Journal, Ports};
use crate::domains::employees::domain::repositories::PermissionRepository;
use crate::domains::employees::domain::{AuditAction, AuditEntry, Member, PermissionRefusal, Snapshot};
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::branch_access;
use crate::shared::tenancy::{Tenant, TenantScope};

pub async fn page(
    ports: &impl Ports,
    tenant: &Tenant,
    page: Option<u64>,
    per_page: u64,
) -> laravel::Result<Paginator<Member>> {
    ports.permissions().members(tenant, page, per_page).await
}

pub async fn find(ports: &impl Ports, tenant: &Tenant, id: u64) -> laravel::Result<Option<Member>> {
    ports.permissions().member(tenant, id).await
}

/// Gives the person exactly these roles and direct permissions, on behalf of `actor`. Both lists are
/// sorted and hold each name once. `true` when something changed.
pub async fn update(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    actor_is_admin: bool,
    id: u64,
    roles: Vec<String>,
    permissions: Vec<String>,
) -> laravel::Result<Result<bool, PermissionRefusal>> {
    save(ports, tenant, actor, actor_is_admin, id, |_| {
        (roles.clone(), permissions.clone())
    })
    .await
}

/// One step away from what the person holds now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adjustment<'a> {
    AddRole(&'a str),
    RemoveRole(&'a str),
    Grant(&'a str),
    Revoke(&'a str),
}

impl Adjustment<'_> {
    /// What the person holds after the step, sorted and each once.
    fn apply(self, before: &Member) -> (Vec<String>, Vec<String>) {
        let (mut roles, mut permissions) = (before.roles.clone(), before.permissions.clone());
        match self {
            Self::AddRole(name) => roles.push(name.to_owned()),
            Self::RemoveRole(name) => roles.retain(|held| held != name),
            Self::Grant(name) => permissions.push(name.to_owned()),
            Self::Revoke(name) => permissions.retain(|held| held != name),
        }
        for names in [&mut roles, &mut permissions] {
            names.sort();
            names.dedup();
        }

        (roles, permissions)
    }
}

/// Moves one role or permission of the person, as it stands when this one's turn comes, on behalf of
/// `actor`, who never counts as an administrator of the platform. Whoever saves at the same moment
/// is kept, not written over. `true` when something changed.
pub async fn adjust(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    step: Adjustment<'_>,
) -> laravel::Result<Result<bool, PermissionRefusal>> {
    save(ports, tenant, actor, false, id, |before| step.apply(before)).await
}

async fn save(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    actor_is_admin: bool,
    id: u64,
    chosen: impl Fn(&Member) -> (Vec<String>, Vec<String>),
) -> laravel::Result<Result<bool, PermissionRefusal>> {
    // Setting up the tenant may not happen inside the transaction below.
    ports.permissions().prepare(tenant).await?;

    db::transaction(async |_| {
        // Two saves for the same person take turns here; the second judges what the first wrote
        // and not what it saw before, or it could bring back a permission just taken away.
        ports.permissions().take_turn(id).await?;
        let Some(before) = ports.permissions().member(tenant, id).await? else {
            return Err(laravel::abort_with(404, "Not Found"));
        };
        let (roles, permissions) = chosen(&before);
        let manage = permission::PERMISSIONS_MANAGE.to_owned();
        if !actor_is_admin && before.permissions.contains(&manage) != permissions.contains(&manage) {
            return Ok(Err(PermissionRefusal::ManageOnlyByAdmins));
        }
        if before.roles == roles && before.permissions == permissions {
            return Ok(Ok(false));
        }

        ports.permissions().replace(tenant, id, &roles, &permissions).await?;
        let entry = AuditEntry {
            action: AuditAction::PermissionsUpdated,
            subject: id.to_string(),
            meta: json!({
                "roles_before": before.roles,
                "roles_after": roles,
                "permissions_before": before.permissions,
                "permissions_after": permissions,
            }),
            before: Some(Snapshot::new(
                json!({ "roles": before.roles, "permissions": before.permissions }),
            )),
            after: Some(Snapshot::new(json!({ "roles": roles, "permissions": permissions }))),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(true))
    })
    .await
}

/// Limits the person to these branches, or lifts the limit with none. `true` when something changed.
pub async fn limit_branches(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    mut branches: Vec<u64>,
) -> laravel::Result<bool> {
    branches.sort_unstable();
    branches.dedup();
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.permissions().take_turn(id).await?;
        let before = branch_access::of(scope, id).await?;
        if before == branches {
            return Ok(false);
        }
        branch_access::save(scope, id, &branches).await?;
        let entry = AuditEntry {
            action: AuditAction::BranchAccessUpdated,
            subject: id.to_string(),
            meta: json!({ "branches_before": before, "branches_after": branches }),
            before: Some(Snapshot::new(json!({ "branches": before }))),
            after: Some(Snapshot::new(json!({ "branches": branches }))),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(true)
    })
    .await
}
