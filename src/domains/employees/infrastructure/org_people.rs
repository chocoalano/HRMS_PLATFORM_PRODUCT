//! Employees as the organization sees them.

use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::model::update;

use super::records::{Employee, EmployeeHistory, EmploymentChange};
use crate::domains::employees::domain::EmployeeStatus;
use crate::domains::organization::{Answering, Field, People, Person};
use crate::shared::auth::User;
use crate::shared::tenancy;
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
            let undone = undone(scope, &rows, &latest).await?;

            Ok(rows
                .into_iter()
                .map(|row| Person {
                    joined_on: row.hire_date,
                    left_on: latest
                        .get(&row.id)
                        // Someone set back to work by a direct edit has not left either.
                        .filter(|change| change.movement.ends().is_some() && EmployeeStatus::has_left(row.status))
                        // Nor is it the day of this leaving, when they came back after it.
                        .filter(|change| !undone.contains(&change.id))
                        .map(|change| change.effective_date)
                        .or_else(|| row.deleted_at.map(tenancy::date_of)),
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
                    incoming: row.status == EmployeeStatus::Incoming && row.deleted_at.is_none(),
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

/// The leavings that someone who has left again came back from by a direct edit, which records no
/// change of its own. Gone a second time the same way, the day they left is not known.
async fn undone(
    scope: TenantScope,
    rows: &[Employee],
    latest: &HashMap<u64, &EmploymentChange>,
) -> laravel::Result<HashSet<u64>> {
    let leavings: HashMap<u64, &EmploymentChange> = rows
        .iter()
        .filter(|row| row.status.has_left())
        .filter_map(|row| latest.get(&row.id))
        .filter(|change| change.movement.ends().is_some())
        .map(|change| (change.employee_id, *change))
        .collect();
    let Some(since) = leavings.values().filter_map(|change| change.applied_at).min() else {
        return Ok(HashSet::new());
    };
    let employees: Vec<u64> = leavings.keys().copied().collect();
    let written = EmployeeHistory::query()
        .filter(
            EmployeeHistory::tenant_id.eq(scope.id())
                & EmployeeHistory::employee_id.is_in(employees)
                & EmployeeHistory::created_at.ge(since),
        )
        .get()
        .await?;

    let gone = |word: &Option<String>| {
        word.as_deref()
            .and_then(|word| serde_json::from_value::<EmployeeStatus>(word.into()).ok())
            .is_some_and(EmployeeStatus::has_left)
    };
    Ok(written
        .into_iter()
        .filter_map(|entry| {
            let leaving = leavings.get(&entry.employee_id)?;
            if leaving.applied_at.is_some_and(|applied| entry.created_at < applied) {
                return None;
            }
            let changes = entry.changes.map(|sealed| sealed.into_inner().changes)?;

            changes
                .iter()
                .any(|change| change.field == "status" && gone(&change.before) && !gone(&change.after))
                .then_some(leaving.id)
        })
        .collect())
}
