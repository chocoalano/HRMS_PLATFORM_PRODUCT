//! Another system asking for a change to someone's employment, which waits like any other.

use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::{Employee, EmploymentChange};
use crate::domains::organization::Approval;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{TOKEN, allow_bearer, bearer, create, in_tenant, tenant_id};

const SUB: &str = "sub-api";

async fn andi() -> Employee {
    in_tenant("maju-jaya", async || {
        let tenant = Tenant::first_or_create(
            Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")),
            create!(Tenant { name: "maju-jaya", .. }),
        )
        .await
        .unwrap();
        create!(Employee {
            tenant_id: tenant.id,
            employee_number: "E-1",
            full_name: "Andi",
            position: "Staf",
            status: EmployeeStatus::Active,
        })
        .await
        .unwrap()
    })
    .await
}

async fn changes() -> Vec<EmploymentChange> {
    in_tenant("maju-jaya", async || EmploymentChange::query().get().await.unwrap()).await
}

fn promotion() -> Value {
    json!({
        "movement": "promotion",
        "employment_type": "permanent",
        "position": "Manajer",
        "effective_date": crate::shared::tenancy::today().to_string(),
        "reason": "Promosi tahunan",
    })
}

async fn ask(app: &Application, employee: u64, key: &str, body: &Value) -> TestResponse {
    app.post(format!("/api/v1/hrms/employees/{employee}/employment-changes"))
        .token(TOKEN)
        .header("idempotency-key", key)
        .json(body)
        .await
}

#[laravel::test(app = create)]
async fn a_change_asked_for_by_token_waits_and_is_answered_again(app: Application) {
    let _fake = bearer(SUB);
    allow_bearer(&app, SUB, &[permission::EMPLOYEES_UPDATE]).await;
    let andi = andi().await;

    let first = ask(&app, andi.id, "movement-key-000001", &promotion()).await;

    first.assert_status(201).assert_json(json!({
        "data": { "employee_id": andi.id, "movement": "promotion", "position": "Manajer", "status": "pending" }
    }));
    assert!(first.json()["correlation_id"].is_string());
    let kept = changes().await;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].approval, Approval::Pending);
    assert_eq!(first.json()["data"]["id"], kept[0].id);

    let again = ask(&app, andi.id, "movement-key-000001", &promotion()).await;
    again
        .assert_status(201)
        .assert_header_contains("idempotent-replayed", "true");
    assert_eq!(changes().await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_change_the_company_cannot_take_says_why_and_writes_nothing(app: Application) {
    let _fake = bearer(SUB);
    allow_bearer(&app, SUB, &[permission::EMPLOYEES_UPDATE]).await;
    let andi = andi().await;

    let mut unknown = promotion();
    unknown["manager_id"] = json!(9999);
    ask(&app, andi.id, "movement-key-000002", &unknown)
        .await
        .assert_status(422)
        .assert_json(json!({ "error": { "code": "validation_failed" } }));

    let mut endless = promotion();
    endless["employment_type"] = json!("contract");
    let refused = ask(&app, andi.id, "movement-key-000003", &endless).await;
    refused.assert_status(422);
    assert!(
        refused.json()["error"]["fields"]["contract_end"].is_array()
            || refused.json()["error"]["fields"]["contract_end"].is_string()
    );

    let mut paper = promotion();
    paper["document_id"] = json!(9999);
    ask(&app, andi.id, "movement-key-000004", &paper)
        .await
        .assert_status(422);

    ask(&app, andi.id + 1000, "movement-key-000005", &promotion())
        .await
        .assert_status(404);
    app.post(format!("/api/v1/hrms/employees/{}/employment-changes", andi.id))
        .token(TOKEN)
        .json(promotion())
        .await
        .assert_status(422)
        .assert_json(json!({ "error": { "code": "idempotency_key_required" } }));
    assert!(changes().await.is_empty());
}

#[laravel::test(app = create)]
async fn asking_by_token_takes_the_permission_to_change_records(app: Application) {
    let _fake = bearer(SUB);
    allow_bearer(&app, SUB, &[permission::EMPLOYEES_VIEW]).await;
    let andi = andi().await;

    ask(&app, andi.id, "movement-key-000006", &promotion())
        .await
        .assert_status(403);
    assert!(changes().await.is_empty());
}

#[laravel::test(app = create)]
async fn the_mark_of_someone_who_never_came_is_kept_for_an_ending_and_ignored_for_the_rest(app: Application) {
    let _fake = bearer(SUB);
    allow_bearer(&app, SUB, &[permission::EMPLOYEES_UPDATE]).await;
    let andi = andi().await;

    let mut leaving = promotion();
    leaving["movement"] = json!("termination");
    leaving["never_started"] = json!(true);
    ask(&app, andi.id, "movement-key-000007", &leaving)
        .await
        .assert_status(201)
        .assert_json(json!({ "data": { "movement": "termination", "never_started": true } }));

    let mut staying = promotion();
    staying["never_started"] = json!(true);
    ask(&app, andi.id, "movement-key-000008", &staying)
        .await
        .assert_status(201)
        .assert_json(json!({ "data": { "movement": "promotion", "never_started": false } }));
    let kept = changes().await;
    assert_eq!(kept.iter().filter(|change| change.never_started).count(), 1);
}
