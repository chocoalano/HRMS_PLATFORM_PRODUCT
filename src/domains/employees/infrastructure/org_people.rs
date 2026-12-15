//! Employees as the organization sees them.

use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::model::update;
use laravel::time::tz::TimeZone;

use super::records::{Employee, EmploymentChange};
use crate::domains::employees::domain::EmployeeStatus;
use crate::domains::organization::{Answering, Field, People, Person};
use crate::shared::auth::User;
use crate::shared::tenancy::TenantScope;

pub struct OrgPeople;

impl People for OrgPeople {
    fn all(&self, scope: TenantScope) -> Answering<'_, Vec<Person>> {
        Box::pin(async move {
            let rows = Employee::query()
                .filter(Employee::tenant_id.eq(scope.id()))
                .order_by(Employee::employee_number.asc())
                .get()
                .await?;

            let changes = EmploymentChange::query()
                .filter(
                    EmploymentChange::tenant_id.eq(scope.id())
                        & EmploymentChange::applied_at.is_not_null()
                        & EmploymentChange::cancelled_at.is_null(),
                )
                .order_by(EmploymentChange::effective_date.asc())
                .order_by(EmploymentChange::id.asc())
                .get()
                .await?;
            let accounts: Vec<u64> = rows.iter().filter_map(|row| row.user_id).collect();
            let suspended: HashSet<u64> = if accounts.is_empty() {
                HashSet::new()
            } else {
                User::query()
                    .filter(User::id.is_in(accounts) & User::suspended.eq(true))
                    .get()
                    .await?
                    .into_iter()
                    .map(|user| user.id)
                    .collect()
            };

            // The latest wins: someone taken on again has not left.
            let mut latest = HashMap::new();
            for change in &changes {
                latest.insert(change.employee_id, change);
            }

            Ok(rows
                .into_iter()
                .map(|row| Person {
                    joined_on: row.hire_date,
                    left_on: latest
                        .get(&row.id)
                        // Someone set back to work by a direct edit has not left either.
                        .filter(|change| change.movement.ends().is_some() && EmployeeStatus::has_left(row.status))
                        .map(|change| change.effective_date)
                        .or_else(|| row.deleted_at.map(|at| TimeZone::UTC.to_datetime(at).date())),
                    employment_type: latest
                        .get(&row.id)
                        .map(|change| change.employment_type.as_str().to_owned()),
                    id: row.id,
                    number: row.employee_number,
                    name: row.full_name,
                    department: row.department,
                    position: row.position,
                    branch: row.branch,
                    branch_id: row.branch_id,
                    user_id: row.user_id,
                    suspended: row.user_id.is_some_and(|id| suspended.contains(&id)),
                    has_left: EmployeeStatus::has_left(row.status) || row.deleted_at.is_some(),
                })
                .collect())
        })
    }

    fn rename<'a>(&'a self, scope: TenantScope, field: Field, from: &'a str, to: &'a str) -> Answering<'a, u64> {
        Box::pin(async move {
            let tenant = Employee::query().filter(Employee::tenant_id.eq(scope.id()));
            // A change still waiting would otherwise bring the old name back on its day.
            let waiting = EmploymentChange::query().filter(
                EmploymentChange::tenant_id.eq(scope.id())
                    & EmploymentChange::applied_at.is_null()
                    & EmploymentChange::cancelled_at.is_null(),
            );
            let name = from.to_lowercase();
            let renamed = match field {
                Field::Department => {
                    let named = db::raw!("lower(department) = {name}");
                    update!(waiting.filter(named.clone()) {
                        department: Some(to.to_owned()),
                    })
                    .await?;
                    update!(tenant.filter(named) {
                        department: Some(to.to_owned()),
                    })
                    .await?
                }
                Field::Position => {
                    let named = db::raw!("lower(position) = {name}");
                    update!(waiting.filter(named.clone()) {
                        position: Some(to.to_owned()),
                    })
                    .await?;
                    update!(tenant.filter(named) {
                        position: Some(to.to_owned()),
                    })
                    .await?
                }
            };

            Ok(renamed)
        })
    }
}
