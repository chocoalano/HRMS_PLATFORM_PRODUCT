//! The repository against a tenant database.

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

use crate::domains::leave::infrastructure::postgres_leave_repository::PostgresLeaveRepository;
use crate::domains::leave::{
    Accrual, Days, EntryKind, LeaveRepository as _, LeaveRequest, LeaveStatus, LedgerEntry, TypeDetails,
};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::employee;
use crate::testing::fixtures::{self, create, tenant_id};

#[laravel::test(app = create)]
async fn keeps_requests_and_balances_within_their_tenant(_app: Application) -> laravel::Result<()> {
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
        let repository = PostgresLeaveRepository;
        let details = TypeDetails {
            name: "Cuti tahunan".to_owned(),
            paid: true,
            has_balance: true,
            half_day: true,
            max_days: None,
            default_days: 12,
            accrual: Accrual::Monthly,
            accrues_from: Some("2027-01-01".parse()?),
            carry_max: Some(6),
            carry_expiry_month: Some(3),
            carry_since: Some("2026-12-14".parse()?),
            min_service_months: 12,
            needs_attachment: false,
            employment_types: vec!["permanent".to_owned(), "contract".to_owned()],
        };
        let kind = repository.add_type(scope, &details).await?;
        assert_eq!(repository.types(scope).await?[0].details, details);
        repository.archive_type(other, kind.id).await?;
        assert!(!repository.types(scope).await?[0].archived);

        let asked = repository
            .add_request(
                scope,
                LeaveRequest {
                    id: 0,
                    employee_id: budi,
                    leave_type_id: kind.id,
                    starts_on: "2026-12-21".parse()?,
                    ends_on: "2026-12-23".parse()?,
                    days: Days::whole(3),
                    portion: None,
                    paid: true,
                    has_balance: true,
                    reason: "Keluarga".to_owned(),
                    attachment_name: None,
                    attachment_path: None,
                    status: LeaveStatus::Pending,
                    requested_by_sub: "sub-budi".to_owned(),
                    created_at: "2026-12-14T02:00:00Z".parse::<Timestamp>()?,
                },
            )
            .await?;
        // A request touches a span when either end of it falls inside.
        let touching = |from: &str, to: &str| (from.parse().unwrap(), to.parse().unwrap());
        for (span, found) in [
            (touching("2026-12-23", "2026-12-31"), 1),
            (touching("2026-12-01", "2026-12-21"), 1),
            (touching("2026-12-24", "2026-12-31"), 0),
        ] {
            assert_eq!(repository.requests_between(scope, span.0, span.1).await?.len(), found);
        }
        assert!(repository.request(other, asked.id).await?.is_none());
        assert!(repository.pending(other).await?.is_empty());

        let (pending, approved) = (LeaveStatus::Pending, LeaveStatus::Approved);
        assert!(!repository.set_status(other, asked.id, pending, approved).await?);
        assert!(repository.set_status(scope, asked.id, pending, approved).await?);
        assert!(!repository.set_status(scope, asked.id, pending, approved).await?);

        repository
            .record(
                scope,
                &LedgerEntry {
                    employee_id: budi,
                    leave_type_id: kind.id,
                    kind: EntryKind::Grant,
                    days: Days::whole(12),
                    effective_on: "2026-12-14".parse()?,
                    period: None,
                    request_id: None,
                    note: None,
                    recorded_by_sub: "sub-sari".to_owned(),
                },
            )
            .await?;
        assert_eq!(repository.ledger(scope, Some(budi)).await?[0].days, Days::whole(12));
        assert!(repository.ledger(other, None).await?.is_empty());

        Ok(())
    })
    .await
}
