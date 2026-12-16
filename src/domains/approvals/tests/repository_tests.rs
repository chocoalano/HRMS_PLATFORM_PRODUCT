//! The repository against a tenant database.

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

use crate::domains::approvals::infrastructure::postgres_approval_repository::PostgresApprovalRepository;
use crate::domains::approvals::{
    ApprovalRepository as _, Extra, OnOverdue, Pool, Rule, State, Subject, Submission, Terms, Turn,
};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::{self, create, tenant_id};

async fn scope_of(slug: &str) -> TenantScope {
    let tenant = create!(Tenant {
        sso_tenant_id: tenant_id(slug),
        name: slug,
    })
    .await
    .unwrap();

    TenantScope::of(&tenant)
}

fn leave(subject_id: u64) -> Submission {
    Submission {
        subject: Subject::Leave,
        subject_id,
        employee_id: 7,
        requested_by_sub: "sub-seven".into(),
        title: "Cuti tahunan Budi".into(),
        detail: "21–23 Desember 2026".into(),
        evidence_url: None,
        checks: Vec::new(),
        adjustable: None,
    }
}

fn terms() -> Terms {
    Terms {
        version: 3,
        hours: Some(24),
        on_overdue: OnOverdue::Approve,
    }
}

#[laravel::test(app = create)]
async fn keeps_a_request_with_its_turns_and_answers_each_once(_app: Application) -> laravel::Result<()> {
    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresApprovalRepository;
        let scope = scope_of("maju-jaya").await;

        let due: Timestamp = "2026-12-15T02:00:00Z".parse().unwrap();

        let added = repository
            .add(
                scope,
                &leave(1),
                &[
                    Turn {
                        approver_id: Some(3),
                        standing_in_for: Some(4),
                        pool: None,
                    },
                    Turn {
                        pool: Some(Pool::Finance),
                        ..Turn::default()
                    },
                ],
                terms(),
                Some(due),
            )
            .await?;

        assert_eq!(added.state, State::Pending);
        assert_eq!(added.terms, terms());
        // Only the turn that is running has a time to keep.
        assert_eq!((added.steps[0].due_at, added.steps[1].due_at), (Some(due), None));
        let turns: Vec<_> = added.steps.iter().map(|step| (step.level, step.approver_id)).collect();
        assert_eq!(turns, [(1, Some(3)), (2, None)]);
        assert_eq!(added.steps[0].standing_in_for, Some(4));
        assert_eq!((added.steps[0].pool, added.steps[1].pool), (None, Some(Pool::Finance)));
        assert!(repository.answer(scope, added.id, 1, true, "sub-boss", None).await?);
        assert!(
            !repository
                .answer(scope, added.id, 1, false, "sub-other", Some("late"))
                .await?
        );

        let found = repository.find(scope, added.id).await?.expect("kept");
        assert_eq!(found.steps[0].approved, Some(true));
        assert_eq!(found.steps[0].decided_by_sub.as_deref(), Some("sub-boss"));
        assert_eq!(found.current().map(|step| step.level), Some(2));

        assert!(repository.settle(scope, added.id, State::Rejected).await?);
        assert!(!repository.settle(scope, added.id, State::Approved).await?);
        assert!(repository.pending(scope).await?.is_empty());
        assert_eq!(
            repository.of(scope, Subject::Leave, &[1]).await?[0].state,
            State::Rejected
        );
        assert!(repository.of(scope, Subject::Overtime, &[1]).await?.is_empty());

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn keeps_one_rule_for_each_kind_of_request(_app: Application) -> laravel::Result<()> {
    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresApprovalRepository;
        let scope = scope_of("maju-jaya").await;

        let finance = Extra {
            finance: true,
            ..Extra::default()
        };
        let save = async |subject, levels, hours| {
            repository
                .save_rule(scope, subject, levels, finance, hours, OnOverdue::Escalate)
                .await
        };
        assert_eq!(save(Subject::Leave, 2, None).await?, 1);
        assert_eq!(save(Subject::Leave, 1, Some(8)).await?, 2);
        assert_eq!(save(Subject::Overtime, 2, None).await?, 1);

        let mut rules = repository.rules(scope).await?;
        rules.sort_by_key(|(subject, _)| subject.as_str());
        let rule = |levels, version, hours| Rule {
            levels,
            extra: finance,
            terms: Terms {
                version,
                hours,
                on_overdue: OnOverdue::Escalate,
            },
        };
        assert_eq!(
            rules,
            [
                (Subject::Leave, rule(1, 2, Some(8))),
                (Subject::Overtime, rule(2, 1, None))
            ]
        );

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn another_tenant_sees_and_answers_nothing(_app: Application) -> laravel::Result<()> {
    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let repository = PostgresApprovalRepository;
        let scope = scope_of("maju-jaya").await;
        let other = scope_of("sentosa").await;
        let added = repository
            .add(scope, &leave(1), &[Turn::default()], terms(), None)
            .await?;

        assert!(repository.find(other, added.id).await?.is_none());
        assert!(repository.pending(other).await?.is_empty());
        assert!(!repository.answer(other, added.id, 1, true, "sub-x", None).await?);
        assert!(!repository.settle(other, added.id, State::Cancelled).await?);
        assert!(repository.find(scope, added.id).await?.is_some());

        Ok(())
    })
    .await
}
