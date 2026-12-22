//! The repository against a tenant database.

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

use crate::domains::cash_advance::infrastructure::postgres_cash_advance_repository::PostgresCashAdvanceRepository;
use crate::domains::cash_advance::{
    Advance, AdvanceStatus, CashAdvanceRepository as _, InstallmentStatus, Payout, Policy, schedule,
};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::employee;
use crate::testing::fixtures::{self, create, tenant_id};

fn advance(employee_id: u64, principal: i64, tenor: u8) -> Advance {
    Advance {
        id: 0,
        employee_id,
        principal,
        tenor,
        interest_bps: 0,
        interest_total: 0,
        reason: "Biaya sekolah".to_owned(),
        status: AdvanceStatus::Pending,
        requested_by_sub: "sub-budi".to_owned(),
        disbursed_on: None,
        disbursed_ref: None,
        settled_on: None,
        created_at: "2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap(),
    }
}

fn payout(reference: &str, interest_bps: u16, interest_total: i64) -> Payout {
    Payout {
        on: "2026-12-14".parse().unwrap(),
        reference: reference.to_owned(),
        by_sub: "sub-sari".to_owned(),
        interest_bps,
        interest_total,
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

/// An advance paid out, with its three installments from January.
async fn active(
    repository: &PostgresCashAdvanceRepository,
    scope: TenantScope,
    employee_id: u64,
) -> laravel::Result<u64> {
    let made = repository.add(scope, advance(employee_id, 900_000, 3)).await?;
    repository
        .set_status(scope, made.id, AdvanceStatus::Pending, AdvanceStatus::Approved)
        .await?;
    assert!(repository.disburse(scope, made.id, &payout("TRF-1", 0, 0)).await?);
    repository
        .add_installments(scope, made.id, &schedule(900_000, 0, 3, "2027-01"))
        .await?;

    Ok(made.id)
}

#[laravel::test(app = create)]
async fn the_terms_are_the_defaults_until_saved_and_belong_to_one_tenant(_app: Application) -> laravel::Result<()> {
    let (scope, other) = scopes().await?;

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresCashAdvanceRepository;
        assert_eq!(repository.policy(scope).await?, Policy::default());

        let own = Policy {
            ceiling_months: 2,
            ..Policy::default()
        };
        repository.save_policy(scope, own).await?;
        repository.save_policy(scope, own).await?;

        assert_eq!(repository.policy(scope).await?, own);
        assert_eq!(repository.policy(other).await?, Policy::default());

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn an_advance_is_paid_out_only_once_and_only_when_agreed(_app: Application) -> laravel::Result<()> {
    let (scope, other) = scopes().await?;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", None).await;

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresCashAdvanceRepository;
        let made = repository.add(scope, advance(budi, 900_000, 3)).await?;
        assert!(!repository.disburse(scope, made.id, &payout("TRF-1", 0, 0)).await?);
        repository
            .set_status(scope, made.id, AdvanceStatus::Pending, AdvanceStatus::Approved)
            .await?;
        assert!(!repository.disburse(other, made.id, &payout("TRF-1", 0, 0)).await?);
        assert!(
            repository
                .disburse(scope, made.id, &payout("TRF-1", 1200, 27_000))
                .await?
        );
        assert!(!repository.disburse(scope, made.id, &payout("TRF-2", 0, 0)).await?);

        let kept = repository.find(scope, made.id).await?.expect("kept");
        assert_eq!(
            (kept.status, kept.disbursed_ref.as_deref()),
            (AdvanceStatus::Active, Some("TRF-1"))
        );
        assert_eq!((kept.interest_bps, kept.interest_total), (1200, 27_000));
        assert!(repository.find(other, made.id).await?.is_none());

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn a_period_carries_what_falls_due_once_and_takes_it_when_acknowledged(_app: Application) -> laravel::Result<()> {
    let (scope, other) = scopes().await?;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", None).await;

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresCashAdvanceRepository;
        let id = active(&repository, scope, budi).await?;

        let due = repository.due(scope, "2027-02").await?;
        assert_eq!(due.iter().map(|one| one.number).collect::<Vec<_>>(), [1, 2]);
        assert!(repository.due(other, "2027-02").await?.is_empty());

        let ids: Vec<u64> = due.iter().map(|one| one.id).collect();
        assert_eq!(repository.attach(scope, &ids, 7).await?, 2);
        assert_eq!(repository.attach(scope, &ids, 8).await?, 0);
        assert!(repository.due(scope, "2027-02").await?.is_empty());

        assert_eq!(repository.deduct(scope, 7).await?, vec![id]);
        let rows = repository.installments_of(scope, &[id]).await?;
        let states: Vec<_> = rows.iter().map(|one| one.status).collect();
        assert_eq!(
            states,
            [
                InstallmentStatus::Deducted,
                InstallmentStatus::Deducted,
                InstallmentStatus::Scheduled
            ]
        );
        assert!(!repository.all_done(scope, id).await?);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn opening_a_period_again_lets_go_of_what_it_carried_and_what_it_failed(
    _app: Application,
) -> laravel::Result<()> {
    let (scope, _) = scopes().await?;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", None).await;

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresCashAdvanceRepository;
        let id = active(&repository, scope, budi).await?;
        let rows = repository.installments_of(scope, &[id]).await?;
        repository.attach(scope, &[rows[0].id], 7).await?;
        repository.fail(scope, &[rows[1].id], 7).await?;

        let held = repository.installments_of(scope, &[id]).await?;
        assert_eq!(held[0].cutoff_id, Some(7));
        assert_eq!(
            (held[1].status, held[1].cutoff_id),
            (InstallmentStatus::Failed, Some(7))
        );

        assert_eq!(repository.detach(scope, 7).await?, 2);
        let freed = repository.installments_of(scope, &[id]).await?;
        assert!(
            freed
                .iter()
                .all(|one| one.status == InstallmentStatus::Scheduled && one.cutoff_id.is_none())
        );

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn an_advance_is_done_when_every_installment_is_taken_waived_or_settled(
    _app: Application,
) -> laravel::Result<()> {
    let (scope, _) = scopes().await?;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", None).await;

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresCashAdvanceRepository;
        let id = active(&repository, scope, budi).await?;
        let rows = repository.installments_of(scope, &[id]).await?;
        let ids: Vec<u64> = rows.iter().map(|one| one.id).collect();
        repository.attach(scope, &ids, 9).await?;
        repository.deduct(scope, 9).await?;
        assert!(repository.all_done(scope, id).await?);

        assert!(repository.settle(scope, id, "2027-03-31".parse()?).await?);
        assert!(!repository.settle(scope, id, "2027-04-01".parse()?).await?);
        assert_eq!(repository.next_number(scope, id).await?, 4);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn installments_keep_their_shares_of_the_principal_and_the_interest(_app: Application) -> laravel::Result<()> {
    let (scope, _) = scopes().await?;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", None).await;

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresCashAdvanceRepository;
        let made = repository.add(scope, advance(budi, 1_000_000, 3)).await?;
        repository
            .add_installments(scope, made.id, &schedule(1_000_000, 30_000, 3, "2027-01"))
            .await?;

        let rows = repository.installments_of(scope, &[made.id]).await?;
        let shares: Vec<(i64, i64, i64)> = rows
            .iter()
            .map(|one| (one.amount, one.principal, one.interest))
            .collect();
        assert_eq!(
            shares,
            [
                (343_333, 333_333, 10_000),
                (343_333, 333_333, 10_000),
                (343_334, 333_334, 10_000)
            ]
        );

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn the_rate_is_kept_with_the_terms_and_without_it_there_is_none(_app: Application) -> laravel::Result<()> {
    let (scope, other) = scopes().await?;

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresCashAdvanceRepository;
        assert_eq!(repository.policy(scope).await?.interest_bps_per_year, 0);

        let own = Policy {
            interest_bps_per_year: 1200,
            max_interest_bps: 1800,
            ..Policy::default()
        };
        repository.save_policy(scope, own).await?;

        assert_eq!(repository.policy(scope).await?, own);
        assert_eq!(repository.policy(other).await?, Policy::default());

        Ok(())
    })
    .await
}

/// Paying off early read the installment as free; a payroll lock tied it before the write.
#[laravel::test(app = create)]
async fn an_installment_a_period_has_taken_is_not_settled_beside_it(_app: Application) -> laravel::Result<()> {
    let (scope, _) = scopes().await?;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", None).await;

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresCashAdvanceRepository;
        let id = active(&repository, scope, budi).await?;
        let rows = repository.installments_of(scope, &[id]).await?;
        assert_eq!(repository.attach(scope, &[rows[0].id], 7).await?, 1);

        assert!(
            !repository
                .set_installment(
                    scope,
                    rows[0].id,
                    InstallmentStatus::Scheduled,
                    InstallmentStatus::Settled,
                    None
                )
                .await?
        );
        assert!(
            repository
                .set_installment(
                    scope,
                    rows[1].id,
                    InstallmentStatus::Scheduled,
                    InstallmentStatus::Settled,
                    None
                )
                .await?
        );

        Ok(())
    })
    .await
}
