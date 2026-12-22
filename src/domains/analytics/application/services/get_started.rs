//! Where someone stands in setting the application up and starting to use it.

use crate::domains::analytics::domain::policies::{Facts, Rights, Step, steps};
use crate::domains::attendance::{self, report_attendance};
use crate::domains::employees::{self, EmployeeStatus, browse_employees};
use crate::domains::organization::{self, manage_structure};
use crate::shared::auth::User;
use crate::shared::tenancy::TenantScope;

pub async fn run(
    employees: &impl employees::Ports,
    attendance: &impl attendance::Ports,
    organization: &impl organization::Ports,
    scope: TenantScope,
    user: &User,
    rights: Rights,
) -> laravel::Result<Vec<Step>> {
    let own = browse_employees::of_account(employees, scope, user.id)
        .await?
        .filter(|employee| !employee.status.has_left() && employee.status != EmployeeStatus::Incoming);
    let setup = report_attendance::setup(attendance, scope, own.as_ref().map(|employee| employee.id)).await?;
    let facts = Facts {
        has_structure: !manage_structure::departments(organization, scope).await?.is_empty()
            || !manage_structure::positions(organization, scope).await?.is_empty(),
        has_employees: browse_employees::status_counts(employees, scope).await?.all > 0,
        has_site: setup.has_site,
        has_shift: setup.has_shift,
        has_assignment: setup.has_assignment,
        linked: own.is_some(),
        own_site: setup.own_site,
        punched: setup.punched,
    };

    Ok(steps(rights, facts))
}
