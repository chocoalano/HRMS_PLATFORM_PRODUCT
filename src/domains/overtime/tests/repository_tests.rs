//! The repository against a tenant database.

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

use crate::domains::overtime::infrastructure::postgres_overtime_repository::PostgresOvertimeRepository;
use crate::domains::overtime::{OvertimeRepository as _, OvertimeRequest, OvertimeRules, OvertimeStatus};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::employee;
use crate::testing::fixtures::{self, create, tenant_id};

#[laravel::test(app = create)]
async fn keeps_requests_and_the_rule_within_their_tenant(_app: Application) -> laravel::Result<()> {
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
        let repository = PostgresOvertimeRepository;
        for level in [Some(4), Some(5)] {
            repository
                .save_rules(
                    scope,
                    OvertimeRules {
                        exempt_from_level: level,
                    },
                )
                .await?;
        }
        assert_eq!(repository.rules(scope).await?.exempt_from_level, Some(5));
        assert_eq!(repository.rules(other).await?.exempt_from_level, None);

        let asked = repository
            .add(
                scope,
                OvertimeRequest {
                    id: 0,
                    employee_id: budi,
                    work_date: "2026-12-14".parse()?,
                    start_minute: 22 * 60,
                    end_minute: 60,
                    reason: "Tutup buku".to_owned(),
                    status: OvertimeStatus::Pending,
                    requested_by_sub: "sub-budi".to_owned(),
                    created_at: "2026-12-14T02:00:00Z".parse::<Timestamp>()?,
                },
            )
            .await?;
        let found = repository.find(scope, asked.id).await?.expect("kept");
        assert_eq!((found.start_minute, found.end_minute), (1320, 60));
        assert!(repository.find(other, asked.id).await?.is_none());
        let day = "2026-12-14".parse()?;
        assert_eq!(repository.between(scope, day, day).await?.len(), 1);
        assert!(repository.between(other, day, day).await?.is_empty());

        let (pending, approved) = (OvertimeStatus::Pending, OvertimeStatus::Approved);
        assert!(!repository.set_status(other, asked.id, pending, approved).await?);
        assert!(repository.set_status(scope, asked.id, pending, approved).await?);
        assert!(!repository.set_status(scope, asked.id, pending, approved).await?);
        assert!(repository.pending(scope).await?.is_empty());

        Ok(())
    })
    .await
}
