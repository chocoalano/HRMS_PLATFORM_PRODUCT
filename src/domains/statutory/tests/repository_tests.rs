//! The repository against a tenant database.

use laravel::model::create;
use laravel::testing::prelude::*;

use crate::domains::statutory::infrastructure::postgres_statutory_repository::PostgresStatutoryRepository;
use crate::domains::statutory::{
    ContributionKind, Profile, Rate, RateKind, Settings, StatutoryRepository as _, ThrEvent,
};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::{self, create, tenant_id};

fn row(kind: RateKind, code: &str, from: &str, value: i64) -> Rate {
    Rate {
        id: 0,
        kind,
        code: code.to_owned(),
        effective_from: from.parse().unwrap(),
        lower: 0,
        upper: None,
        value,
        source: "PMK contoh".to_owned(),
        verified: true,
        note: String::new(),
    }
}

#[laravel::test(app = create)]
async fn keeps_everything_within_its_tenant(_app: Application) -> laravel::Result<()> {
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

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresStatutoryRepository;

        // Off, and class 1, until saved; saving twice leaves one row.
        assert_eq!(repository.settings(scope).await?, Settings::default());
        repository
            .save_settings(
                scope,
                Settings {
                    enabled: true,
                    risk_class: 4,
                },
            )
            .await?;
        repository
            .save_settings(
                scope,
                Settings {
                    enabled: true,
                    risk_class: 2,
                },
            )
            .await?;
        assert_eq!(
            repository.settings(scope).await?,
            Settings {
                enabled: true,
                risk_class: 2
            }
        );
        assert_eq!(repository.settings(other).await?, Settings::default());

        // Rows are added and found by kind, code and day; each tenant has its own.
        repository
            .add_rates(
                scope,
                &[row(RateKind::Ptkp, "TK/0", "2016-01-01", 54_000_000)],
                "sub-tina",
            )
            .await?;
        repository
            .add_rates(
                scope,
                &[row(RateKind::Ptkp, "TK/0", "2027-01-01", 60_000_000)],
                "sub-tina",
            )
            .await?;
        assert!(
            repository
                .rate_exists(scope, RateKind::Ptkp, "TK/0", "2027-01-01".parse()?)
                .await?
        );
        assert!(
            !repository
                .rate_exists(scope, RateKind::Ptkp, "TK/1", "2027-01-01".parse()?)
                .await?
        );
        assert!(
            !repository
                .rate_exists(other, RateKind::Ptkp, "TK/0", "2027-01-01".parse()?)
                .await?
        );
        let kept = repository.rates(scope).await?;
        assert_eq!(
            kept.iter().map(|rate| rate.value).collect::<Vec<_>>(),
            [54_000_000, 60_000_000]
        );
        assert!(repository.rates(other).await?.is_empty());

        // What is kept of an employee is replaced as a whole.
        let profile = Profile {
            employee_id: 7,
            tax_borne: true,
            gross_up: true,
            foreign_national: true,
            residency: crate::domains::statutory::Residency::Foreign,
            domestic_from: Some("2026-09-01".parse()?),
            domestic_until: Some("2026-12-31".parse()?),
        };
        repository
            .save_employee(
                scope,
                profile,
                &[
                    (ContributionKind::Jp, "Usia".to_owned()),
                    (ContributionKind::Health, "Asuransi lain".to_owned()),
                ],
                "sub-tina",
            )
            .await?;
        repository
            .save_employee(scope, profile, &[(ContributionKind::Jp, "Usia".to_owned())], "sub-tina")
            .await?;
        assert_eq!(repository.profiles(scope).await?, vec![profile]);
        let left_out = repository.exclusions(scope).await?;
        assert_eq!(left_out.len(), 1);
        assert_eq!((left_out[0].employee_id, left_out[0].kind), (7, ContributionKind::Jp));
        assert!(repository.exclusions(other).await?.is_empty());

        // Holidays by the period they are paid in.
        let event = |name: &str, period: &str| ThrEvent {
            id: 0,
            name: name.to_owned(),
            holiday_on: "2027-03-10".parse().unwrap(),
            period: period.to_owned(),
            created_by_sub: "sub-tina".to_owned(),
        };
        let first = repository.add_event(scope, &event("Idul Fitri", "2027-03")).await?;
        repository.add_event(scope, &event("Natal", "2027-12")).await?;
        assert_eq!(repository.events_in(scope, "2027-03").await?, vec![first.clone()]);
        assert_eq!(repository.events(scope).await?.len(), 2);
        assert!(repository.events(other).await?.is_empty());
        assert!(repository.remove_event(scope, first.id).await?);
        assert!(!repository.remove_event(scope, first.id).await?);

        Ok(())
    })
    .await
}
