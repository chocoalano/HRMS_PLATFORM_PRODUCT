//! The PostgreSQL repository against a tenant database: what counts as taken, and whose rows it sees.

use crate::testing::fixtures as common;

use crate::domains::employees::{
    Employee, EmployeeCriteria, EmployeeDetails, EmployeeRepository, EmployeeStatus, Ports, ports,
};
use crate::shared::tenancy::{Tenant, TenantScope};
use common::{create, in_tenant, tenant_id};
use laravel::model::create;
use laravel::testing::prelude::*;

async fn scope() -> TenantScope {
    let tenant = Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")),
        create!(Tenant { name: "Maju Jaya", .. }),
    )
    .await
    .unwrap();

    TenantScope::of(&tenant)
}

fn details(number: &str, email: &str, status: EmployeeStatus) -> EmployeeDetails {
    EmployeeDetails {
        employee_number: number.to_owned(),
        full_name: format!("Karyawan {number}"),
        email: Some(email.to_owned()),
        phone: None,
        birth_date: None,
        gender: None,
        department: Some("Keuangan".to_owned()),
        position: None,
        hire_date: None,
        status,
        address: None,
    }
}

fn numbers(employees: Vec<Employee>) -> Vec<String> {
    employees.into_iter().map(|employee| employee.employee_number).collect()
}

/// A deleted record keeps its number for good, and frees its email, as someone who left does.
#[laravel::test(app = create)]
async fn a_number_stays_taken_and_an_email_is_freed(_app: Application) {
    let scope = scope().await;
    in_tenant("maju-jaya", async || {
        let ports = ports();
        let employees = ports.employees();
        let mut deleted = employees
            .insert(scope, &details("E-1", "satu@example.test", EmployeeStatus::Active))
            .await
            .unwrap();
        employees
            .insert(scope, &details("E-2", "dua@example.test", EmployeeStatus::Terminated))
            .await
            .unwrap();
        employees.delete(scope, &mut deleted).await.unwrap();

        assert!(employees.number_taken(scope, "E-1", None).await.unwrap());
        assert!(
            !employees
                .email_taken(scope, Some("satu@example.test"), None)
                .await
                .unwrap()
        );
        assert!(
            !employees
                .email_taken(scope, Some("dua@example.test"), None)
                .await
                .unwrap()
        );
        assert!(employees.find(scope, deleted.id).await.unwrap().is_none());
        assert_eq!(
            numbers(employees.by_numbers(scope, vec!["E-1".to_owned()]).await.unwrap()),
            ["E-1"]
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_list_is_narrowed_in_the_database_and_ordered_by_number(_app: Application) {
    let scope = scope().await;
    in_tenant("maju-jaya", async || {
        let ports = ports();
        let employees = ports.employees();
        for (number, status) in [
            ("E-2", EmployeeStatus::Active),
            ("E-1", EmployeeStatus::Active),
            ("E-3", EmployeeStatus::Inactive),
        ] {
            let email = format!("{number}@example.test");
            employees.insert(scope, &details(number, &email, status)).await.unwrap();
        }
        let active = EmployeeCriteria {
            status: Some(EmployeeStatus::Active),
            department: Some("keuangan".to_owned()),
            q: None,
        };

        assert_eq!(
            numbers(employees.matching(scope, &active).await.unwrap()),
            ["E-1", "E-2"]
        );
        let page = employees.list_page(scope, &active, 1, Some(2)).await.unwrap();
        assert_eq!(numbers(page.items().to_vec()), ["E-2"]);
        let counts = employees.status_counts(scope).await.unwrap();
        assert_eq!((counts.all, counts.active, counts.inactive), (3, 2, 1));
    })
    .await;
}

/// The second lock beside the database itself: a scope reads only its own tenant's rows.
#[laravel::test(app = create)]
async fn a_scope_sees_no_row_of_another_tenant_id(_app: Application) {
    let scope = scope().await;
    in_tenant("maju-jaya", async || {
        let ports = ports();
        let employees = ports.employees();
        let foreign = create!(crate::domains::employees::records::Employee {
            tenant_id: scope.id() + 1000,
            employee_number: "X-1",
            full_name: "Milik Tenant Lain",
            email: "lain@example.test",
        })
        .await
        .unwrap();

        assert!(employees.find(scope, foreign.id).await.unwrap().is_none());
        assert!(!employees.number_taken(scope, "X-1", None).await.unwrap());
        assert!(
            !employees
                .email_taken(scope, Some("lain@example.test"), None)
                .await
                .unwrap()
        );
        assert!(
            employees
                .matching(scope, &EmployeeCriteria::default())
                .await
                .unwrap()
                .is_empty()
        );
    })
    .await;
}
