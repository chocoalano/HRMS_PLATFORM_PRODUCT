//! Keeping the places people clock in at, and who belongs where.

use std::collections::HashSet;

use laravel::db;
use laravel::time::civil::Date;
use serde_json::json;

use crate::domains::attendance::application::ports::{Journal, Ports};
use crate::domains::attendance::domain::repositories::SiteRepository;
use crate::domains::attendance::domain::{
    Assignment, AuditAction, AuditEntry, NetworkFault, Site, SiteDetails, SiteRefusal, networks,
};
use crate::domains::organization::{self, People as _, Ports as _, manage_structure, same_name};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

pub type Outcome = laravel::Result<Result<(), SiteRefusal>>;

/// The sites in use, and the assignments that hold today or later.
pub async fn overview(ports: &impl Ports, scope: TenantScope) -> laravel::Result<(Vec<Site>, Vec<Assignment>)> {
    let mut sites = ports.sites().sites(scope).await?;
    let now = laravel::now().timestamp();
    let mut assignments = ports.sites().assignments(scope).await?;
    assignments.retain(|one| {
        sites
            .iter()
            .find(|site| site.id == one.site_id && !site.archived)
            .is_some_and(|site| {
                one.ends_on
                    .is_none_or(|last| last >= site.details.zone.date(now) && last >= one.starts_on)
            })
    });
    sites.retain(|site| !site.archived);

    Ok((sites, assignments))
}

/// Adds a site, or with an id changes the one in use.
pub async fn save(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: Option<u64>,
    mut details: SiteDetails,
) -> Outcome {
    let scope = TenantScope::of(tenant);
    details.network = match details.network.tidied() {
        Ok(network) => network,
        Err(fault) => return Ok(Err(SiteRefusal::Network(fault))),
    };
    if let Some(branch_id) = details.branch_id {
        let organization: &organization::OrganizationPorts = ports.organization();
        let branches = manage_structure::branches(organization).await?;
        if !branches.iter().any(|branch| branch.id == branch_id) {
            return Ok(Err(SiteRefusal::UnknownBranch));
        }
    }

    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        let sites = ports.sites().sites(scope).await?;
        if let Some(id) = id
            && !sites.iter().any(|site| site.id == id && !site.archived)
        {
            return Ok(Err(SiteRefusal::NotFound));
        }
        let taken = sites
            .iter()
            .any(|site| !site.archived && Some(site.id) != id && same_name(&site.details.name, &details.name));
        if taken {
            return Ok(Err(SiteRefusal::NameTaken));
        }
        let id = match id {
            Some(id) => {
                ports.sites().update(scope, id, &details).await?;
                id
            }
            None => ports.sites().add(scope, &details).await?.id,
        };
        let entry = AuditEntry {
            action: AuditAction::SiteSaved,
            subject: format!("site:{id}"),
            meta: json!({
                "name": details.name,
                "latitude": details.point.latitude,
                "longitude": details.point.longitude,
                "radius_m": details.radius_m,
                "zone": details.zone,
                "allowed_networks": details.network.addresses,
                "wifi": details.network.wifi,
                "network_rule": details.network.rule,
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Sets the addresses and ranges every site accepts besides its own.
pub async fn keep_company_networks(ports: &impl Ports, tenant: &Tenant, actor: &User, addresses: &str) -> Outcome {
    let scope = TenantScope::of(tenant);
    let addresses = addresses.trim();
    if networks(addresses).is_none() {
        return Ok(Err(SiteRefusal::Network(NetworkFault::Addresses)));
    }

    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        ports.sites().set_company_networks(scope, addresses).await?;
        let entry = AuditEntry {
            action: AuditAction::NetworksSaved,
            subject: "attendance:networks".to_owned(),
            meta: json!({ "allowed_networks": addresses }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Takes a site out of use. One people are still assigned to stays.
pub async fn archive(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> Outcome {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        let (sites, assignments) = overview(ports, scope).await?;
        if !sites.iter().any(|site| site.id == id) {
            return Ok(Err(SiteRefusal::NotFound));
        }
        if assignments.iter().any(|one| one.site_id == id) {
            return Ok(Err(SiteRefusal::HasPeople));
        }
        ports.sites().archive(scope, id).await?;
        let entry = AuditEntry {
            action: AuditAction::SiteArchived,
            subject: format!("site:{id}"),
            meta: json!({}),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Assigns people to a site from a day on. What they held of the same site ends the day before.
pub async fn assign(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee_ids: &[u64],
    site_id: u64,
    flexible: bool,
    starts_on: Date,
) -> Outcome {
    let scope = TenantScope::of(tenant);
    let organization: &organization::OrganizationPorts = ports.organization();
    let people = organization.people().all(scope).await?;
    let here: HashSet<u64> = people.iter().filter(|one| !one.has_left).map(|one| one.id).collect();
    if employee_ids.is_empty() || !employee_ids.iter().all(|id| here.contains(id)) {
        return Ok(Err(SiteRefusal::UnknownEmployee));
    }
    let before = starts_on.yesterday()?;

    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        let sites = ports.sites().sites(scope).await?;
        if !sites.iter().any(|site| site.id == site_id && !site.archived) {
            return Ok(Err(SiteRefusal::NotFound));
        }
        let held = ports.sites().assignments(scope).await?;
        let mut chosen = employee_ids.to_vec();
        chosen.sort_unstable();
        chosen.dedup();
        for employee_id in chosen {
            let replaced = held.iter().filter(|one| {
                one.employee_id == employee_id
                    && one.site_id == site_id
                    && one.ends_on.is_none_or(|last| last >= starts_on)
            });
            for one in replaced {
                ports.sites().end(scope, one.id, before).await?;
            }
            let added = ports
                .sites()
                .assign(scope, employee_id, site_id, flexible, starts_on)
                .await?;
            let entry = AuditEntry {
                action: AuditAction::SiteAssigned,
                subject: format!("employee:{employee_id}"),
                meta: json!({
                    "assignment": added.id,
                    "site": site_id,
                    "flexible": flexible,
                    "starts_on": starts_on.to_string(),
                }),
            };
            ports.journal().audit(tenant, Some(actor), entry).await?;
        }

        Ok(Ok(()))
    })
    .await
}

/// Ends an assignment from today.
pub async fn unassign(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> Outcome {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        let (sites, assignments) = overview(ports, scope).await?;
        let found = assignments.iter().find(|one| one.id == id).and_then(|one| {
            let site = sites.iter().find(|site| site.id == one.site_id)?;
            Some((one, site.details.zone))
        });
        let Some((one, zone)) = found else {
            return Ok(Err(SiteRefusal::NotFound));
        };
        let last = zone.date(laravel::now().timestamp()).yesterday()?;
        ports.sites().end(scope, id, last).await?;
        let entry = AuditEntry {
            action: AuditAction::SiteUnassigned,
            subject: format!("employee:{}", one.employee_id),
            meta: json!({ "assignment": id, "site": one.site_id }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}
