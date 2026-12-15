//! The repository against a tenant database.

use laravel::model::create;
use laravel::testing::prelude::*;

use crate::domains::payroll::infrastructure::postgres_payroll_repository::PostgresPayrollRepository;
use crate::domains::payroll::{PayrollRepository as _, Salary};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::employee;
use crate::testing::fixtures::{self, create, tenant_id};

#[laravel::test(app = create)]
async fn keeps_every_salary_and_one_cut_off_within_their_tenant(_app: Application) -> laravel::Result<()> {
    let mut scopes = Vec::new();
    for slug in ["maju-jaya", "sentosa"] {
        let tenant = create!(Tenant {
            sso_tenant_id: tenant_id(slug),
            name: slug,
        })
        .await?;
        scopes.push(TenantScope::of(&tenant));
    }
    let (scope, other) = (scopes[0], scopes[1]);
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", None).await;

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresPayrollRepository;
        let salary = Salary {
            id: 0,
            employee_id: budi,
            effective_from: "2026-01-01".parse()?,
            basic: 8_000_000_000,
            fixed_allowance: 2_000_000,
            variable_allowance: 0,
            grade: Some("III/a".to_owned()),
        };
        let first = repository.add_salary(scope, &salary, "sub-sari").await?;
        // A correction of the same day is a row of its own.
        repository.add_salary(scope, &salary, "sub-sari").await?;
        let kept = repository.salaries(scope).await?;
        assert_eq!(kept.len(), 2);
        assert_eq!(
            kept[0],
            Salary {
                id: first.id,
                ..salary.clone()
            }
        );
        assert!(kept[1].id > first.id);
        assert!(repository.salaries(other).await?.is_empty());

        assert_eq!(repository.cutoff_day(scope).await?, None);
        repository.save_cutoff_day(scope, Some(25)).await?;
        repository.save_cutoff_day(scope, Some(20)).await?;
        assert_eq!(repository.cutoff_day(scope).await?, Some(20));
        assert_eq!(repository.cutoff_day(other).await?, None);
        repository.save_cutoff_day(scope, None).await?;
        assert_eq!(repository.cutoff_day(scope).await?, None);

        Ok(())
    })
    .await
}
