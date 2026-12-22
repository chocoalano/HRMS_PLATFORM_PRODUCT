//! How far each person's view reaches, from the permissions they hold, the grants that limit them to
//! branches, the departments they head and those who report to them today.

use std::collections::HashSet;
use std::sync::Arc;

use crate::domains::analytics::application::ports::{Audiences, Scoped};
use crate::domains::analytics::domain::{Audience, Reach, audience_of};
use crate::domains::organization::{
    Department, LineKind, People as _, Person, Ports as _, manage_structure, ports as organization,
    report_organization, same_name,
};
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::{self, Tenant, TenantScope, TenantUser, branch_access};

pub struct ReaderAudiences;

impl Audiences for ReaderAudiences {
    async fn of(&self, tenant: &Tenant, user: &User) -> laravel::Result<Option<Scoped>> {
        let scope = TenantScope::of(tenant);
        if !access::shut_out(scope, vec![user.id]).await?.is_empty()
            || !access::can(user, tenant, permission::ANALYTICS_VIEW).await?
        {
            return Ok(None);
        }

        // A platform administrator is never limited to branches, as in every other request.
        let administers = TenantUser::query()
            .filter(
                TenantUser::tenant_id.eq(tenant.id) & TenantUser::user_id.eq(user.id) & TenantUser::is_admin.eq(true),
            )
            .exists()
            .await?;
        let limited = if administers {
            None
        } else {
            branch_access::seen_by(scope, user.id).await?
        };
        let mut reach = Reach {
            may_view: true,
            restricted: limited.is_some(),
            ..Reach::default()
        };
        if !reach.restricted {
            for wider in [
                permission::ANALYTICS_MANAGE,
                permission::ANALYTICS_EXPORT,
                permission::EMPLOYEES_VIEW,
            ] {
                reach.company_reach = reach.company_reach || access::can(user, tenant, wider).await?;
            }
        }
        if reach.restricted || reach.company_reach {
            let branches = if limited.is_some() {
                branch_access::of(scope, user.id).await?
            } else {
                Vec::new()
            };

            return Ok(audience_of(&reach).map(|audience| Scoped {
                audience,
                people: limited,
                branches,
            }));
        }

        let ports = organization();
        let team = report_organization::team(&ports, scope, user.id, tenancy::today()).await?;
        let reports: Vec<u64> = team
            .members
            .iter()
            .filter(|member| member.kind == LineKind::Primary)
            .map(|member| member.person.id)
            .collect();
        let headed = match &team.me {
            Some(me) => headed_by(manage_structure::departments(&ports, scope).await?, me.id),
            None => Vec::new(),
        };
        reach.heads_department = !headed.is_empty();
        reach.has_reports = !reports.is_empty();

        let Some(audience) = audience_of(&reach) else {
            return Ok(None);
        };
        let people: HashSet<u64> = match audience {
            Audience::Department => ports
                .people()
                .all(scope)
                .await?
                .iter()
                .filter(|person| in_one_of(person, &headed))
                .map(|person| person.id)
                .collect(),
            Audience::Team => reports.into_iter().collect(),
            _ => team.me.iter().map(|me| me.id).collect(),
        };

        Ok(Some(Scoped {
            audience,
            people: Some(Arc::new(people)),
            branches: Vec::new(),
        }))
    }
}

/// The names of the departments the employee heads and of those beneath them.
fn headed_by(departments: Vec<Department>, employee: u64) -> Vec<String> {
    let mut ids: Vec<u64> = departments
        .iter()
        .filter(|department| department.head_employee_id == Some(employee))
        .map(|department| department.id)
        .collect();
    loop {
        let before = ids.len();
        for department in &departments {
            if department.parent_id.is_some_and(|parent| ids.contains(&parent)) && !ids.contains(&department.id) {
                ids.push(department.id);
            }
        }
        if ids.len() == before {
            break;
        }
    }

    departments
        .into_iter()
        .filter(|department| ids.contains(&department.id))
        .map(|department| department.name)
        .collect()
}

/// Whether the person is in one of the departments, who has not still to start.
fn in_one_of(person: &Person, departments: &[String]) -> bool {
    !person.incoming
        && person
            .department
            .as_ref()
            .is_some_and(|name| departments.iter().any(|department| same_name(department, name)))
}
