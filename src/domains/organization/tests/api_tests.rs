//! Another system proposing who reports to whom, which waits for a second person like any other.

use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::common::employee;
use crate::domains::employees::EmployeeStatus;
use crate::domains::organization::Approval;
use crate::domains::organization::records::ReportingLine;
use crate::shared::auth::access::permission;
use crate::testing::fixtures::{TOKEN, allow_bearer, bearer, create, in_tenant};

const LINES: &str = "/api/v1/hrms/organization/reporting-lines";
const SUB: &str = "sub-api";

async fn lines() -> Vec<ReportingLine> {
    in_tenant("maju-jaya", async || ReportingLine::query().get().await.unwrap()).await
}

fn line(employee: u64, manager: u64) -> Value {
    json!({
        "employee_id": employee,
        "manager_id": manager,
        "kind": "primary",
        "effective_from": crate::shared::tenancy::today().to_string(),
        "reason": "Susunan tim baru",
    })
}

async fn send(app: &Application, key: &str, body: &Value) -> TestResponse {
    app.post(LINES)
        .token(TOKEN)
        .header("idempotency-key", key)
        .json(body)
        .await
}

#[laravel::test(app = create)]
async fn a_line_proposed_by_token_waits_and_is_answered_again(app: Application) {
    let _fake = bearer(SUB);
    allow_bearer(&app, SUB, &[permission::EMPLOYEES_UPDATE]).await;
    let andi = employee("E-1", "Andi", EmployeeStatus::Active).await;
    let bela = employee("E-2", "Bela", EmployeeStatus::Active).await;

    let first = send(&app, "line-key-00000001", &line(andi.id, bela.id)).await;

    first.assert_status(201).assert_json(json!({
        "data": { "employee_id": andi.id, "manager_id": bela.id, "kind": "primary", "status": "pending" }
    }));
    let kept = lines().await;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].approval, Approval::Pending);

    send(&app, "line-key-00000001", &line(andi.id, bela.id))
        .await
        .assert_status(201)
        .assert_header_contains("idempotent-replayed", "true");
    assert_eq!(lines().await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_line_that_cannot_stand_is_refused_on_its_field(app: Application) {
    let _fake = bearer(SUB);
    allow_bearer(&app, SUB, &[permission::EMPLOYEES_UPDATE]).await;
    let andi = employee("E-1", "Andi", EmployeeStatus::Active).await;

    let refused = send(&app, "line-key-00000002", &line(andi.id, andi.id)).await;

    refused
        .assert_status(422)
        .assert_json(json!({ "error": { "code": "validation_failed" } }));
    assert!(!refused.json()["error"]["fields"]["manager_id"].is_null());
    assert!(lines().await.is_empty());
}

#[laravel::test(app = create)]
async fn proposing_by_token_takes_the_permission_to_change_records(app: Application) {
    let _fake = bearer(SUB);
    allow_bearer(&app, SUB, &[permission::EMPLOYEES_VIEW]).await;
    let andi = employee("E-1", "Andi", EmployeeStatus::Active).await;
    let bela = employee("E-2", "Bela", EmployeeStatus::Active).await;

    send(&app, "line-key-00000003", &line(andi.id, bela.id))
        .await
        .assert_status(403);
    assert!(lines().await.is_empty());
}
