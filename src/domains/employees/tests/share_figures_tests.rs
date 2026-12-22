//! The rows `employees` offers to those who count the workforce: who is in them, what is worked out
//! for them, and that a request sees no more of them than it sees of the list of people.

use std::collections::HashSet;
use std::sync::Arc;

use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::civil::Date;

use crate::domains::employees::records::{Employee, EmploymentChange};
use crate::domains::employees::{EmployeeStatus, EmploymentType, Movement, ports, share_figures};
use crate::shared::tenancy::{Tenant, TenantScope, branch_access};
use crate::testing::fixtures::{create, in_tenant, tenant_id};

fn day(text: &str) -> Date {
    text.parse().unwrap()
}

async fn tenant(slug: &str) -> TenantScope {
    let tenant = create!(Tenant {
        sso_tenant_id: tenant_id(slug),
        name: slug,
    })
    .await
    .unwrap();

    TenantScope::of(&tenant)
}

async fn staff(scope: TenantScope, number: &str, status: EmployeeStatus, hired: Option<&str>) -> Employee {
    create!(Employee {
        tenant_id: scope.id(),
        employee_number: number.to_owned(),
        full_name: format!("Nama {number}"),
        status: status,
        hire_date: hired.map(day),
    })
    .await
    .unwrap()
}

async fn ended(scope: TenantScope, employee: &Employee, movement: Movement, on: &str) {
    create!(EmploymentChange {
        tenant_id: scope.id(),
        employee_id: employee.id,
        movement: movement,
        employment_type: EmploymentType::Permanent,
        effective_date: day(on),
        reason: "Selesai",
        recorded_by_sub: "sub-budi",
        applied_at: Some(laravel::now().timestamp()),
    })
    .await
    .unwrap();
}

#[laravel::test(app = create)]
async fn roster_leaves_out_who_has_not_started_and_names_how_the_others_ended(_app: Application) {
    let scope = tenant("maju-jaya").await;
    in_tenant("maju-jaya", async || {
        let working = staff(scope, "E-1", EmployeeStatus::Active, Some("2024-01-02")).await;
        staff(scope, "E-2", EmployeeStatus::Incoming, Some("2027-01-04")).await;
        let resigned = staff(scope, "E-3", EmployeeStatus::Resigned, Some("2023-02-01")).await;
        let dismissed = staff(scope, "E-4", EmployeeStatus::Terminated, Some("2023-02-01")).await;
        let removed = staff(scope, "E-5", EmployeeStatus::Active, Some("2023-02-01")).await;
        ended(scope, &resigned, Movement::Resignation, "2026-11-30").await;
        ended(scope, &dismissed, Movement::Termination, "2026-10-15").await;
        update!(Employee::query().filter(Employee::id.eq(removed.id)) {
            deleted_at: Some(laravel::now().timestamp()),
        })
        .await
        .unwrap();

        let rows = share_figures::roster(&ports(), scope, day("2026-12-14")).await.unwrap();

        let by_number = |number: &str| rows.iter().find(|row| row.number == number).unwrap();
        assert_eq!(rows.len(), 4, "the one still to start is not in the workforce");
        assert_eq!(by_number("E-1").employee_id, working.id);
        assert_eq!(by_number("E-1").status, "active");
        assert_eq!(by_number("E-1").left_on, None);
        assert_eq!(by_number("E-3").status, "resigned");
        assert_eq!(by_number("E-3").left_on, Some(day("2026-11-30")));
        assert_eq!(by_number("E-4").status, "terminated");
        assert_eq!(by_number("E-4").left_on, Some(day("2026-10-15")));
        // Someone whose record was deleted has left too, and the day is the day it was deleted.
        assert_eq!(by_number("E-5").status, "removed");
        assert!(by_number("E-5").left_on.is_some());
    })
    .await;
}

#[laravel::test(app = create)]
async fn roster_works_out_age_and_tenure_to_the_day_asked_or_the_day_they_left(_app: Application) {
    let scope = tenant("maju-jaya").await;
    in_tenant("maju-jaya", async || {
        let staying = staff(scope, "E-1", EmployeeStatus::Active, Some("2020-03-01")).await;
        let gone = staff(scope, "E-2", EmployeeStatus::Resigned, Some("2020-03-01")).await;
        let unknown = staff(scope, "E-3", EmployeeStatus::Active, None).await;
        update!(Employee::query().filter(Employee::id.eq(staying.id)) {
            birth_date: Some(day("1990-12-15")),
            gender: Some("female".to_owned()),
        })
        .await
        .unwrap();
        ended(scope, &gone, Movement::Resignation, "2021-03-01").await;

        let rows = share_figures::roster(&ports(), scope, day("2026-12-14")).await.unwrap();

        let by_number = |number: &str| rows.iter().find(|row| row.number == number).unwrap();
        // The birthday is tomorrow: thirty-five still.
        assert_eq!(by_number("E-1").age, Some(35));
        assert_eq!(by_number("E-1").gender.as_deref(), Some("female"));
        assert_eq!(by_number("E-1").tenure_months, Some(81));
        // Tenure stops the day they left.
        assert_eq!(by_number("E-2").tenure_months, Some(12));
        assert_eq!(by_number("E-2").age, None);
        assert_eq!(by_number("E-3").tenure_months, None);
        assert_eq!(by_number("E-3").employee_id, unknown.id);
    })
    .await;
}

#[laravel::test(app = create)]
async fn roster_shows_only_the_people_the_request_may_see(_app: Application) {
    let scope = tenant("maju-jaya").await;
    in_tenant("maju-jaya", async || {
        let mine = staff(scope, "E-1", EmployeeStatus::Active, Some("2024-01-02")).await;
        staff(scope, "E-2", EmployeeStatus::Active, Some("2024-01-02")).await;
        let seen: HashSet<u64> = [mine.id].into();

        let rows = branch_access::within(Some(Arc::new(seen)), async {
            share_figures::roster(&ports(), scope, day("2026-12-14")).await.unwrap()
        })
        .await;

        assert_eq!(rows.iter().map(|row| row.number.as_str()).collect::<Vec<_>>(), ["E-1"]);
    })
    .await;
}

#[laravel::test(app = create)]
async fn roster_has_none_of_another_tenants_people(_app: Application) {
    let scope = tenant("maju-jaya").await;
    let other = tenant("sentosa").await;
    in_tenant("sentosa", async || {
        staff(other, "E-1", EmployeeStatus::Active, Some("2024-01-02")).await;
    })
    .await;
    in_tenant("maju-jaya", async || {
        staff(scope, "M-1", EmployeeStatus::Active, Some("2024-01-02")).await;
        let rows = share_figures::roster(&ports(), scope, day("2026-12-14")).await.unwrap();

        assert_eq!(rows.iter().map(|row| row.number.as_str()).collect::<Vec<_>>(), ["M-1"]);
    })
    .await;
    in_tenant("sentosa", async || {
        let rows = share_figures::roster(&ports(), other, day("2026-12-14")).await.unwrap();

        assert_eq!(rows.iter().map(|row| row.number.as_str()).collect::<Vec<_>>(), ["E-1"]);
    })
    .await;
}

#[laravel::test(app = create)]
async fn movements_are_the_applied_changes_of_the_period_for_those_the_request_sees(_app: Application) {
    let scope = tenant("maju-jaya").await;
    in_tenant("maju-jaya", async || {
        let one = staff(scope, "E-1", EmployeeStatus::Active, Some("2024-01-02")).await;
        let two = staff(scope, "E-2", EmployeeStatus::Active, Some("2024-01-02")).await;
        ended(scope, &one, Movement::Promotion, "2026-12-01").await;
        ended(scope, &one, Movement::Mutation, "2026-06-01").await;
        ended(scope, &two, Movement::Renewal, "2026-12-10").await;
        // Asked for and still waiting, so not yet a movement.
        create!(EmploymentChange {
            tenant_id: scope.id(),
            employee_id: one.id,
            movement: Movement::Demotion,
            employment_type: EmploymentType::Permanent,
            effective_date: day("2026-12-12"),
            reason: "Menunggu",
            recorded_by_sub: "sub-budi",
        })
        .await
        .unwrap();

        let all = share_figures::movements(&ports(), scope, day("2026-12-01"), day("2026-12-31"))
            .await
            .unwrap();
        assert_eq!(
            all.iter()
                .map(|row| (row.number.as_str(), row.movement))
                .collect::<Vec<_>>(),
            [("E-1", "promotion"), ("E-2", "renewal")]
        );

        let seen: HashSet<u64> = [two.id].into();
        let narrowed = branch_access::within(Some(Arc::new(seen)), async {
            share_figures::movements(&ports(), scope, day("2026-12-01"), day("2026-12-31"))
                .await
                .unwrap()
        })
        .await;
        assert_eq!(narrowed.len(), 1);
        assert_eq!(narrowed[0].number, "E-2");
    })
    .await;
}
