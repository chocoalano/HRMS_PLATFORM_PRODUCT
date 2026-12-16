//! The repository against a tenant database.

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::domains::reimbursement::infrastructure::postgres_reimbursement_repository::PostgresReimbursementRepository;
use crate::domains::reimbursement::{CategoryDetails, Claim, ClaimStatus, ReimbursementRepository as _};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::employee;
use crate::testing::fixtures::{self, create, tenant_id};

fn claim(employee_id: u64, category_id: u64, day: &str, amount: i64, receipt: Option<&str>) -> Claim {
    Claim {
        id: 0,
        employee_id,
        category_id,
        amount,
        expense_date: day.parse().unwrap(),
        description: "Taksi".to_owned(),
        receipt_name: None,
        receipt_path: None,
        receipt_sha256: receipt.map(str::to_owned),
        status: ClaimStatus::Pending,
        requested_by_sub: "sub-budi".to_owned(),
        cutoff_id: None,
        paid_at: None,
        paid_ref: None,
        approved_amount: None,
        approval_note: None,
        created_at: "2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap(),
    }
}

fn details(name: &str) -> CategoryDetails {
    CategoryDetails {
        name: name.to_owned(),
        per_claim: Some(500_000),
        per_month: None,
        per_year: None,
        needs_receipt: true,
        taxable: false,
        min_service_months: 0,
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

#[laravel::test(app = create)]
async fn limits_count_what_asked_agreed_and_paid_but_not_what_was_turned_down(
    _app: Application,
) -> laravel::Result<()> {
    let (scope, other) = scopes().await?;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", None).await;

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresReimbursementRepository;
        let kind = repository
            .save_category(scope, None, &details("Transport"))
            .await?
            .expect("kept");
        let mut ids = Vec::new();
        for amount in [100_000, 200_000, 300_000, 400_000] {
            ids.push(
                repository
                    .add(scope, claim(budi, kind.id, "2026-12-10", amount, None))
                    .await?
                    .id,
            );
        }
        let (from, to): (Date, Date) = ("2026-12-01".parse()?, "2026-12-31".parse()?);
        assert_eq!(repository.held(scope, budi, kind.id, from, to).await?, 1_000_000);

        let (pending, rejected) = (ClaimStatus::Pending, ClaimStatus::Rejected);
        assert!(repository.set_status(scope, ids[3], pending, rejected).await?);
        assert!(
            repository
                .set_status(scope, ids[2], pending, ClaimStatus::Cancelled)
                .await?
        );
        assert_eq!(repository.held(scope, budi, kind.id, from, to).await?, 300_000);
        assert_eq!(repository.held(other, budi, kind.id, from, to).await?, 0);
        assert!(
            repository
                .same_claim(scope, budi, kind.id, "2026-12-10".parse()?, 100_000)
                .await?
        );
        assert!(
            !repository
                .same_claim(scope, budi, kind.id, "2026-12-10".parse()?, 300_000)
                .await?
        );

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn a_receipt_is_taken_until_its_claim_is_turned_down(_app: Application) -> laravel::Result<()> {
    let (scope, other) = scopes().await?;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", None).await;

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresReimbursementRepository;
        let kind = repository
            .save_category(scope, None, &details("Transport"))
            .await?
            .expect("kept");
        let made = repository
            .add(scope, claim(budi, kind.id, "2026-12-10", 100_000, Some("abc")))
            .await?;

        assert!(repository.receipt_taken(scope, "abc").await?);
        assert!(!repository.receipt_taken(other, "abc").await?);
        assert!(!repository.receipt_taken(scope, "def").await?);
        repository
            .set_status(scope, made.id, ClaimStatus::Pending, ClaimStatus::Rejected)
            .await?;
        assert!(!repository.receipt_taken(scope, "abc").await?);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn a_period_carries_each_approved_claim_once_and_pays_what_it_carries(_app: Application) -> laravel::Result<()> {
    let (scope, other) = scopes().await?;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", None).await;

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresReimbursementRepository;
        let kind = repository
            .save_category(scope, None, &details("Transport"))
            .await?
            .expect("kept");
        let approved = repository
            .add(scope, claim(budi, kind.id, "2026-12-10", 100_000, None))
            .await?;
        let waiting = repository
            .add(scope, claim(budi, kind.id, "2026-12-11", 200_000, None))
            .await?;
        let later = repository
            .add(scope, claim(budi, kind.id, "2027-01-05", 300_000, None))
            .await?;
        for id in [approved.id, later.id] {
            repository
                .set_status(scope, id, ClaimStatus::Pending, ClaimStatus::Approved)
                .await?;
        }
        let through: Date = "2026-12-31".parse()?;

        let payable: Vec<u64> = repository
            .payable(scope, through)
            .await?
            .iter()
            .map(|one| one.id)
            .collect();
        assert_eq!(payable, [approved.id]);
        assert!(repository.payable(other, through).await?.is_empty());
        assert_eq!(repository.attach(scope, &[approved.id, waiting.id], 7).await?, 1);
        assert_eq!(
            repository.attach(scope, &[approved.id], 8).await?,
            0,
            "carried by one period only"
        );
        assert!(repository.payable(scope, through).await?.is_empty());
        assert!(
            !repository.mark_paid(scope, approved.id, "REF", "sub-sari").await?,
            "paid by its period"
        );

        assert_eq!(repository.detach(scope, 7).await?, 1);
        assert_eq!(repository.payable(scope, through).await?.len(), 1);
        assert_eq!(repository.attach(scope, &[approved.id], 9).await?, 1);
        assert_eq!(repository.settle(other, 9, "X", "sub-sari").await?, 0);
        assert_eq!(repository.settle(scope, 9, "PAY-1", "sub-sari").await?, 1);
        let paid = repository.find(scope, approved.id).await?.expect("kept");
        assert_eq!(
            (paid.status, paid.paid_ref.as_deref()),
            (ClaimStatus::Paid, Some("PAY-1"))
        );
        assert_eq!(repository.detach(scope, 9).await?, 0, "what is paid stays paid");

        Ok(())
    })
    .await
}
