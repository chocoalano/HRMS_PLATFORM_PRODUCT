//! The repository against a tenant database.

use laravel::model::create;
use laravel::testing::prelude::*;

use crate::domains::ats::infrastructure::postgres_requisition_repository::PostgresRequisitionRepository;
use crate::domains::ats::{
    Details, HiringReason, NewRequisition, Reach, Requisition, RequisitionRepository as _, RequisitionStatus, Stamp,
    numbered,
};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::{self, create, tenant_id};

fn details(title: &str) -> Details {
    Details {
        title: title.to_owned(),
        department_id: None,
        position_title: "Kasir".to_owned(),
        headcount: 2,
        reason: HiringReason::Expansion,
        reason_note: String::new(),
        salary_min: 5_000_000,
        salary_max: 6_000_000,
        target_date: "2027-02-01".parse().unwrap(),
    }
}

fn new(sub: &str, number: String, key: Option<&str>) -> NewRequisition {
    NewRequisition {
        number,
        details: details("Tambahan kasir"),
        client_key: key.map(str::to_owned),
        requested_by_sub: sub.to_owned(),
        requested_by_employee_id: 1,
    }
}

async fn scopes() -> laravel::Result<(TenantScope, TenantScope)> {
    let mut scopes = Vec::new();
    for slug in ["maju-jaya", "sentosa"] {
        let tenant = create!(Tenant {
            sso_tenant_id: tenant_id(slug),
            name: slug,
        })
        .await?;
        scopes.push(TenantScope::of(&tenant));
    }

    Ok((scopes[0], scopes[1]))
}

/// Numbers and keeps one more requisition, as the use case does.
async fn keep(scope: TenantScope, sub: &str, key: Option<&str>) -> laravel::Result<Requisition> {
    laravel::db::transaction(async |_| {
        let repository = PostgresRequisitionRepository;
        repository.lock_numbering(scope, 2026).await?;
        let sequence = repository.next_sequence(scope, 2026).await?;
        repository.add(scope, new(sub, numbered(2026, sequence), key)).await
    })
    .await
}

#[laravel::test(app = create)]
async fn one_tenants_requisitions_are_not_seen_by_another_even_with_the_same_id(
    _app: Application,
) -> laravel::Result<()> {
    let (scope, other) = scopes().await?;
    let mine = fixtures::in_tenant("maju-jaya", async || keep(scope, "sub-budi", Some("k-1")).await).await?;
    let theirs = fixtures::in_tenant("sentosa", async || keep(other, "sub-budi", Some("k-1")).await).await?;
    // Each database numbers its own rows.
    assert_eq!(mine.id, theirs.id);
    assert_eq!(
        (mine.number.as_str(), theirs.number.as_str()),
        ("REQ-2026-0001", "REQ-2026-0001")
    );

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresRequisitionRepository;
        // Another tenant's scope reads nothing here, and moves nothing.
        assert!(repository.find(other, mine.id).await?.is_none());
        assert!(repository.by_client_key(other, "sub-budi", "k-1").await?.is_none());
        assert!(repository.list(other, &Reach::Everything, None).await?.is_empty());
        assert!(!repository.update_draft(other, mine.id, &details("Milik orang")).await?);
        assert!(
            !repository
                .transition(
                    other,
                    mine.id,
                    RequisitionStatus::Draft,
                    RequisitionStatus::Cancelled,
                    Stamp::None
                )
                .await?
        );
        assert!(
            !repository
                .set_counts(other, mine.id, RequisitionStatus::Draft, 9, 0, RequisitionStatus::Draft)
                .await?
        );
        let kept = repository.find(scope, mine.id).await?.expect("kept");
        assert_eq!(
            (kept.status, kept.details.title.as_str(), kept.details.headcount),
            (RequisitionStatus::Draft, "Tambahan kasir", 2)
        );

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn requisitions_made_at_the_same_moment_are_numbered_in_order_without_gaps(
    _app: Application,
) -> laravel::Result<()> {
    let (scope, _) = scopes().await?;

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let (a, b, c, d, e) = tokio::join!(
            keep(scope, "sub-1", None),
            keep(scope, "sub-2", None),
            keep(scope, "sub-3", None),
            keep(scope, "sub-4", None),
            keep(scope, "sub-5", None),
        );
        let mut numbers = [a?.number, b?.number, c?.number, d?.number, e?.number];
        numbers.sort();
        assert_eq!(
            numbers,
            [
                "REQ-2026-0001",
                "REQ-2026-0002",
                "REQ-2026-0003",
                "REQ-2026-0004",
                "REQ-2026-0005"
            ]
        );
        let repository = PostgresRequisitionRepository;
        assert_eq!(repository.next_sequence(scope, 2026).await?, 6);
        // Another year starts again.
        assert_eq!(repository.next_sequence(scope, 2027).await?, 1);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn a_list_is_narrowed_by_who_asked_and_by_status_and_moves_happen_once(_app: Application) -> laravel::Result<()> {
    let (scope, _) = scopes().await?;

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresRequisitionRepository;
        let budi = keep(scope, "sub-budi", None).await?;
        let andi = keep(scope, "sub-andi", None).await?;
        let own = Reach::Own("sub-budi".to_owned());
        assert_eq!(
            repository
                .list(scope, &own, None)
                .await?
                .iter()
                .map(|one| one.id)
                .collect::<Vec<_>>(),
            [budi.id]
        );
        assert_eq!(repository.list(scope, &Reach::Everything, None).await?.len(), 2);

        let submit = Stamp::Submitted { approval_request_id: 7 };
        let from = RequisitionStatus::Draft;
        assert!(
            repository
                .transition(scope, budi.id, from, RequisitionStatus::Pending, submit)
                .await?
        );
        assert!(
            !repository
                .transition(scope, budi.id, from, RequisitionStatus::Pending, Stamp::None)
                .await?
        );
        // Only a draft may be rewritten.
        assert!(!repository.update_draft(scope, budi.id, &details("Lain")).await?);
        assert!(repository.update_draft(scope, andi.id, &details("Lain")).await?);

        let waiting = repository
            .list(scope, &Reach::Everything, Some(RequisitionStatus::Pending))
            .await?;
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].approval_request_id, Some(7));

        Ok(())
    })
    .await
}
