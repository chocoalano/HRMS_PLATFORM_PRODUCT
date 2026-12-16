//! The repository against a tenant database.

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

use crate::domains::earned_wage::EarnedWageRepository as _;
use crate::domains::earned_wage::domain::repositories::{NewWithdrawal, PolicySave, Settlement};
use crate::domains::earned_wage::infrastructure::postgres_earned_wage_repository::PostgresEarnedWageRepository;
use crate::domains::earned_wage::{FeeBearer, FeeKind, Policy, ProviderKind, Repayment, Sandbox, WithdrawalStatus};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::employee;
use crate::testing::fixtures::{create, in_tenant, tenant_id};

const NOW: &str = "2026-12-14T02:00:00Z";

fn new(employee_id: u64, key: &str, amount: i64) -> NewWithdrawal {
    NewWithdrawal {
        employee_id,
        period: "2026-12".to_owned(),
        requested_on: "2026-12-14".parse().unwrap(),
        amount,
        fee: 0,
        fee_bearer: FeeBearer::Employee,
        reference: format!("ref-{key}"),
        client_key: key.to_owned(),
        provider: ProviderKind::Sandbox,
        terms_version: 1,
        requested_by_sub: "sub-budi".to_owned(),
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

fn paid() -> Settlement {
    Settlement {
        status: WithdrawalStatus::Paid,
        provider_reference: Some("PRV-1".to_owned()),
        error: None,
        at: NOW.parse::<Timestamp>().unwrap(),
    }
}

#[laravel::test(app = create)]
async fn the_terms_are_off_until_saved_the_secret_is_sealed_and_each_tenant_has_its_own(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to(NOW.parse::<Timestamp>().unwrap());
    let (scope, other) = scopes().await?;

    in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresEarnedWageRepository;
        let fresh = repository.policy(scope).await?;
        assert!(!fresh.enabled);
        assert_eq!((fresh.percent_cap, fresh.terms_version), (50, 1));
        assert!(repository.target(scope).await?.is_none());

        let policy = Policy {
            enabled: true,
            provider: ProviderKind::HttpV1,
            provider_url: Some("https://penyedia.example.test/ewa".to_owned()),
            sandbox: Sandbox::Paid,
            fee_kind: FeeKind::Fixed,
            fee_value: 2_500,
            ..Policy::default()
        };
        repository
            .save_policy(
                scope,
                &PolicySave {
                    policy: policy.clone(),
                    secret: Some("rahasia-penyedia-sangat-rahasia-01".to_owned()),
                },
            )
            .await?;
        let saved = repository.policy(scope).await?;
        assert!(saved.enabled && saved.has_secret);
        assert_eq!((saved.fee_kind, saved.fee_value), (FeeKind::Fixed, 2_500));
        let target = repository.target(scope).await?.expect("a target when on");
        assert_eq!(target.secret.as_deref(), Some("rahasia-penyedia-sangat-rahasia-01"));

        // Saved again without a secret, the one kept stays.
        repository
            .save_policy(scope, &PolicySave { policy, secret: None })
            .await?;
        assert!(repository.policy(scope).await?.has_secret);

        // Another tenant has its own, and finds none of this.
        assert!(!repository.policy(other).await?.enabled);
        assert!(repository.target(other).await?.is_none());

        // Sealed at rest: the column holds no readable secret.
        let stored: Vec<String> = laravel::db::query!("SELECT provider_secret FROM earned_wage_settings")
            .select()
            .await?
            .into_iter()
            .map(|row| row.try_get("provider_secret").unwrap())
            .collect();
        assert_eq!(stored.len(), 1);
        assert!(!stored[0].contains("rahasia-penyedia"), "sealed");

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn a_person_agrees_to_a_version_once_and_each_version_needs_its_own_agreement(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to(NOW.parse::<Timestamp>().unwrap());
    let (scope, other) = scopes().await?;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", None).await;

    in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresEarnedWageRepository;
        let at = laravel::now().timestamp();

        assert!(!repository.consented(scope, budi, 1).await?);
        assert!(repository.consent(scope, budi, 1, "sub-budi", at).await?);
        assert!(
            !repository.consent(scope, budi, 1, "sub-budi", at).await?,
            "once is enough"
        );
        assert!(repository.consented(scope, budi, 1).await?);
        assert!(
            !repository.consented(scope, budi, 2).await?,
            "a new version needs a new one"
        );
        assert!(!repository.consented(other, budi, 1).await?);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn a_withdrawal_is_one_for_a_key_has_one_first_try_and_settles_once(app: Application) -> laravel::Result<()> {
    app.travel_to(NOW.parse::<Timestamp>().unwrap());
    let (scope, other) = scopes().await?;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", None).await;

    in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresEarnedWageRepository;
        let made = repository.add(scope, &new(budi, "k-1", 500_000)).await?;
        assert_eq!((made.status, made.attempts), (WithdrawalStatus::Requested, 0));

        // The same person with the same key cannot make another row; another person may.
        assert!(repository.add(scope, &new(budi, "k-1", 500_000)).await.is_err());
        assert_eq!(
            repository.by_client_key(scope, budi, "k-1").await?.map(|one| one.id),
            Some(made.id)
        );
        assert!(repository.by_client_key(scope, budi + 1, "k-1").await?.is_none());
        assert!(repository.by_client_key(other, budi, "k-1").await?.is_none());

        // One taker of the first try.
        let (first, second) = (
            repository.claim_first_try(scope, made.id).await?,
            repository.claim_first_try(scope, made.id).await?,
        );
        assert_eq!(first.map(|taken| taken.attempts), Some(1));
        assert!(second.is_none(), "taken twice");

        // A retry is taken by whoever saw the count it has now, and only one of them.
        assert!(repository.claim_retry(scope, made.id, 1).await?);
        assert!(!repository.claim_retry(scope, made.id, 1).await?);

        // Settled once: the second settlement finds it ended.
        assert!(repository.settle(scope, made.id, &paid()).await?);
        let failed = Settlement {
            status: WithdrawalStatus::Failed,
            provider_reference: None,
            error: Some("Penyedia menolak penarikan ini"),
            at: laravel::now().timestamp(),
        };
        assert!(!repository.settle(scope, made.id, &failed).await?);
        let after = repository.find(scope, made.id).await?.unwrap();
        assert_eq!(after.status, WithdrawalStatus::Paid);
        assert_eq!(after.provider_reference.as_deref(), Some("PRV-1"));
        assert!(
            repository.find(other, made.id).await?.is_none(),
            "another tenant's id finds nothing"
        );

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn what_failed_holds_no_room_and_what_is_paid_is_taken_back_by_one_period_at_a_time(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to(NOW.parse::<Timestamp>().unwrap());
    let (scope, _) = scopes().await?;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", None).await;

    in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresEarnedWageRepository;
        let one = repository.add(scope, &new(budi, "k-1", 500_000)).await?;
        let two = repository.add(scope, &new(budi, "k-2", 300_000)).await?;
        let three = repository.add(scope, &new(budi, "k-3", 200_000)).await?;
        repository.settle(scope, one.id, &paid()).await?;
        repository.settle(scope, two.id, &paid()).await?;
        let refused = Settlement {
            status: WithdrawalStatus::Failed,
            provider_reference: None,
            error: Some("Penyedia menolak penarikan ini"),
            at: laravel::now().timestamp(),
        };
        repository.settle(scope, three.id, &refused).await?;

        // Only what was paid is repayable; what failed never was, and holds no room.
        let held = repository.held_in(scope, budi, "2026-12").await?;
        assert_eq!(held.iter().map(|one| one.amount).sum::<i64>(), 800_000);
        let due = repository.repayable(scope, "2026-12").await?;
        assert_eq!(due.iter().map(|one| one.id).collect::<Vec<_>>(), vec![one.id, two.id]);
        assert!(
            repository.repayable(scope, "2026-11").await?.is_empty(),
            "drawn in a later period"
        );

        // Tied to a period, then not due again; one cannot be tied twice.
        assert_eq!(repository.attach(scope, &[one.id], 7).await?, 1);
        assert_eq!(repository.attach(scope, &[one.id], 8).await?, 0);
        assert_eq!(repository.fail(scope, &[two.id], 7).await?, 1);
        assert!(repository.repayable(scope, "2026-12").await?.is_empty());

        // Taken when the period is acknowledged: only what it carried, not what it failed.
        let taken = repository.deduct(scope, 7).await?;
        assert_eq!(taken.iter().map(|one| one.id).collect::<Vec<_>>(), vec![one.id]);
        async fn state(scope: TenantScope, id: u64) -> laravel::Result<Repayment> {
            Ok(PostgresEarnedWageRepository.find(scope, id).await?.unwrap().repayment)
        }
        assert_eq!(state(scope, one.id).await?, Repayment::Deducted);
        assert_eq!(state(scope, two.id).await?, Repayment::Failed);

        // Opened again: put back, then let go, and both are due again.
        assert_eq!(repository.reverse(scope, 7).await?.len(), 1);
        assert_eq!(repository.detach(scope, 7).await?, 2);
        assert_eq!(repository.repayable(scope, "2026-12").await?.len(), 2);

        // A failed repayment is moved to a later period or forgiven, and only a failed one.
        repository.fail(scope, &[two.id], 9).await?;
        assert!(!repository.postpone(scope, one.id, "2027-01").await?);
        assert!(repository.postpone(scope, two.id, "2027-01").await?);
        assert!(
            repository
                .repayable(scope, "2026-12")
                .await?
                .iter()
                .all(|one| one.id != two.id)
        );
        assert_eq!(repository.repayable(scope, "2027-01").await?.len(), 2);
        repository.fail(scope, &[two.id], 10).await?;
        assert!(repository.waive(scope, two.id, "Karyawan berhenti, diputihkan").await?);
        assert!(!repository.waive(scope, two.id, "lagi").await?);
        assert_eq!(state(scope, two.id).await?, Repayment::Waived);
        assert!(
            repository
                .held_in(scope, budi, "2027-01")
                .await?
                .iter()
                .all(|one| one.id != two.id)
        );

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn what_waited_too_long_for_an_answer_is_found_and_a_note_closes_it_once(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to(NOW.parse::<Timestamp>().unwrap());
    let (scope, _) = scopes().await?;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", None).await;

    in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresEarnedWageRepository;
        let waiting = repository.add(scope, &new(budi, "k-1", 500_000)).await?;
        let done = repository.add(scope, &new(budi, "k-2", 300_000)).await?;
        repository.settle(scope, done.id, &paid()).await?;
        let later = laravel::now().timestamp() + laravel::time::ToSpan::minutes(10);

        let found = repository.unsettled(scope, later).await?;
        assert_eq!(found.iter().map(|one| one.id).collect::<Vec<_>>(), vec![waiting.id]);
        assert!(
            repository
                .unsettled(scope, laravel::now().timestamp() - laravel::time::ToSpan::minutes(10))
                .await?
                .is_empty()
        );

        assert!(
            repository
                .close(
                    scope,
                    waiting.id,
                    "Dicek ke penyedia",
                    laravel::now().timestamp(),
                    "sub-fina"
                )
                .await?
        );
        assert!(
            !repository
                .close(scope, waiting.id, "lagi", laravel::now().timestamp(), "sub-fina")
                .await?
        );

        Ok(())
    })
    .await
}
