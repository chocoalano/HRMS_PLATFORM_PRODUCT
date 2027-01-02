//! What every named support operation must declare and have tested, and that the platform and HRMS
//! agree on which operations there are.

use laravel::testing::prelude::*;
use serde_json::{Value, json};

use crate::domains::employees::delivery::http::requests::support_command;
use crate::domains::employees::{EventDecision, Operation};
use crate::shared::events::OutboxEvent;
use laravel::queue;

use super::support_operation_tests::world;
use crate::testing::fixtures::support::SUB;
use crate::testing::fixtures::{create, in_tenant};

const TESTS: &str = include_str!("support_operation_tests.rs");
const CONTRACT: &str = include_str!("../../../../docs/03_API_Specifications/openapi_hrms_core.yaml");

/// The names the platform's catalog lists; the same literal list is in its `support_operation_catalog` test.
const PLATFORM_CATALOG: [&str; 5] = [
    "employees.role.add",
    "employees.role.remove",
    "employees.permission.grant",
    "employees.permission.revoke",
    "employees.access.revoke",
];

/// Which of them need a second person's agreement, as the platform's catalog says; the same literal list
/// is in its `support_operation_catalog` test.
const PLATFORM_APPROVALS: [(&str, bool); 5] = [
    ("employees.role.add", true),
    ("employees.role.remove", false),
    ("employees.permission.grant", true),
    ("employees.permission.revoke", false),
    ("employees.access.revoke", false),
];

/// Parameters each operation takes, for checking what it declares.
fn sample(operation: Operation) -> Value {
    match operation {
        Operation::AddRole | Operation::RemoveRole => json!({ "employee_number": "E-001", "role": "employee" }),
        Operation::GrantPermission | Operation::RevokePermission => {
            json!({ "employee_number": "E-001", "permission": "employees.view" })
        }
        Operation::RevokeAccess => json!({ "employee_number": "E-001" }),
    }
}

#[test]
fn every_operation_declares_typed_params_a_permission_an_audit_action_and_an_event_decision() {
    assert_eq!(Operation::ALL.len(), PLATFORM_CATALOG.len());

    for operation in Operation::ALL {
        let name = operation.name();
        assert_eq!(Operation::from_name(name), Some(operation));
        assert_eq!(operation.permission(), format!("support.operate:{name}"));

        let spec = operation.spec();
        assert!(!spec.audit.is_empty(), "{name} names no audit action");
        match spec.event {
            EventDecision::NoneBecause(why) => assert!(!why.trim().is_empty(), "{name} gives no reason"),
            EventDecision::Publishes(_) => {}
        }

        // Typed: what it takes is read, and anything else is not.
        assert!(support_command(operation, sample(operation)).is_ok(), "{name}");
        let mut extra = sample(operation);
        extra["unknown"] = json!(true);
        assert!(
            support_command(operation, extra).is_err(),
            "{name} took a key it does not have"
        );
        assert!(support_command(operation, json!({})).is_err(), "{name} took nothing");
        assert!(support_command(operation, json!(null)).is_err());
        // A number that is not a plain one is no number, whatever the platform signed.
        for number in ["", " E-001", "E-001 ", "E\n001", &"A".repeat(65)] {
            let mut bad = sample(operation);
            bad["employee_number"] = json!(number);
            assert!(support_command(operation, bad).is_err(), "{name} took {number:?}");
        }
    }

    let approval: Vec<&str> = Operation::ALL
        .into_iter()
        .filter(|operation| operation.spec().approval)
        .map(Operation::name)
        .collect();
    assert_eq!(approval, ["employees.role.add", "employees.permission.grant"]);
    assert_eq!(Operation::from_name("employees.role.promote"), None);
    assert_eq!(Operation::from_name(""), None);
}

#[test]
fn every_operation_has_the_two_required_tests() {
    for operation in Operation::ALL {
        let snake = operation.name().replace('.', "_");
        for suffix in ["is_audited_as_support", "refuses_another_tenants_employee"] {
            let wanted = format!("async fn {snake}_{suffix}(");

            assert!(
                TESTS.contains(&wanted),
                "{} has no test `{snake}_{suffix}`",
                operation.name()
            );
        }
    }
}

#[test]
fn the_names_are_exactly_the_ones_the_platform_catalog_lists() {
    let mut ours: Vec<&str> = Operation::ALL.into_iter().map(Operation::name).collect();
    let mut theirs = PLATFORM_CATALOG.to_vec();
    ours.sort_unstable();
    theirs.sort_unstable();

    assert_eq!(ours, theirs);
}

#[test]
fn the_approval_flags_are_exactly_the_ones_the_platform_catalog_lists() {
    assert_eq!(Operation::ALL.len(), PLATFORM_APPROVALS.len());

    for (name, platform_asks) in PLATFORM_APPROVALS {
        let operation = Operation::from_name(name).unwrap_or_else(|| panic!("{name} is not an operation of ours"));

        assert_eq!(operation.spec().approval, platform_asks, "{name}");
    }
}

#[test]
fn every_operation_name_is_in_the_openapi_contract() {
    for operation in Operation::ALL {
        assert!(
            CONTRACT.contains(&format!("- {}\n", operation.name())),
            "{} is not listed for /support/operations/{{operation}}",
            operation.name()
        );
    }
}

/// An operation that says it publishes an event leaves it, and one that says it publishes none leaves
/// nothing behind.
#[laravel::test(app = create)]
async fn an_operation_that_declares_an_event_publishes_it_with_the_support_actor_and_one_that_declares_none_publishes_nothing(
    app: Application,
) {
    let (world, _fake) = world(app).await;
    let _queued = queue::fake();
    let outbox = async || in_tenant("maju-jaya", async || OutboxEvent::query().get().await.unwrap()).await;

    for (operation, params) in [
        (
            Operation::AddRole,
            json!({ "employee_number": "E-001", "role": "hr_officer" }),
        ),
        (
            Operation::RemoveRole,
            json!({ "employee_number": "E-001", "role": "hr_officer" }),
        ),
        (
            Operation::GrantPermission,
            json!({ "employee_number": "E-001", "permission": "employees.view" }),
        ),
        (
            Operation::RevokePermission,
            json!({ "employee_number": "E-001", "permission": "employees.view" }),
        ),
        (Operation::RevokeAccess, json!({ "employee_number": "E-001" })),
    ] {
        let before = outbox().await.len();

        world
            .order("maju-jaya", operation.name(), &params, operation.spec().approval)
            .await
            .assert_ok();

        let after = outbox().await;
        match operation.spec().event {
            EventDecision::NoneBecause(_) => {
                assert_eq!(
                    after.len(),
                    before,
                    "{} declares no event and left one",
                    operation.name()
                );
            }
            EventDecision::Publishes(name) => {
                let left = after.iter().skip(before).find(|event| event.name == name.as_str());
                let left =
                    left.unwrap_or_else(|| panic!("{} declares {} and left none", operation.name(), name.as_str()));
                assert_eq!(left.actor_sub.as_deref(), Some(SUB));
            }
        }
    }
}
