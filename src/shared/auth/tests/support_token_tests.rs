//! The order the platform's support staff call with: what it must be to be taken, that it is taken
//! once, and who it makes of the caller.

use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::employees::{EmployeeRepository, PermissionRepository, Ports as _, ports};
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission, role};
use crate::shared::auth::support::{self, CallStatus, OPERATE, SupportCallLog, params_sha256};
use crate::shared::tenancy::{Tenant, TenantContext, TenantUser};
use crate::testing::fixtures::support::{SUB, call, claims, header, local_tenant, order, params, seed_member};
use crate::testing::fixtures::{self, create, in_tenant, platform, renamed, tenant_id};

const OPERATION: &str = "employees.role.add";
/// The same object and hash as the platform's `support_operation_catalog` test.
const SHARED_PARAMS: &str = r#"{"employee_number":"E-001","role":"hr_manager"}"#;
const SHARED_HASH: &str = "2386c86ccd1fb3ade7f9a0c2ac72937a35bea5ad10b375f380d1840c9374671d";

fn code(response: &laravel::testing::TestResponse) -> String {
    let body: Value = serde_json::from_str(&response.text()).unwrap_or_default();

    body["error"]["code"].as_str().unwrap_or_default().to_owned()
}

async fn ledger() -> Vec<SupportCallLog> {
    in_tenant("maju-jaya", async || {
        SupportCallLog::query()
            .order_by(SupportCallLog::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

fn as_administrator(slug: &str, script: &str) {
    let mut url = crate::testing::server();
    url.set_path(TenantContext::of(tenant_id(slug)).unwrap().database());

    crate::testing::psql(&url, script).expect("the script runs");
}

/// Sends `claims` signed as the platform signs, to the route of `OPERATION`, for Maju Jaya.
async fn send(app: &Application, platform: &FakePlatform, claims: &Value) -> laravel::testing::TestResponse {
    seed_member("maju-jaya").await;
    let token = order(platform, claims);

    call(app, &token, OPERATION, tenant_id("maju-jaya"), &params()).await
}

/// The same without setting a member up first, for the test that breaks the tenant's database.
async fn raw(app: &Application, platform: &FakePlatform, claims: &Value) -> laravel::testing::TestResponse {
    local_tenant("maju-jaya").await;
    let token = order(platform, claims);

    call(app, &token, OPERATION, tenant_id("maju-jaya"), &params()).await
}

#[laravel::test(app = create)]
async fn a_valid_token_reaches_the_handler_and_spends_its_jti(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let claims = claims("maju-jaya", OPERATION, &params());

    let response = send(&app, &platform, &claims).await;

    response.assert_ok();
    response.assert_json_path("data.operation", OPERATION);
    let kept = ledger().await;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].jti, claims["jti"].as_str().unwrap());
    assert_eq!(kept[0].operation, OPERATION);
    assert_eq!(kept[0].actor_sub, SUB);
    assert_eq!(kept[0].ticket, "TKT-500");
    assert_eq!(kept[0].run_id, claims["run"].as_u64().unwrap());
    assert_eq!(kept[0].status, CallStatus::Done);
    assert_eq!(kept[0].http_status, Some(200));
}

#[laravel::test(app = create)]
async fn an_expired_token_is_refused_401(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let mut claims = claims("maju-jaya", OPERATION, &params());
    let now = laravel::now().timestamp().as_second();
    claims["iat"] = json!(now - 600);
    claims["exp"] = json!(now - 300);

    let response = send(&app, &platform, &claims).await;

    response.assert_status(401);
    assert_eq!(code(&response), "support_token_invalid");
    assert!(ledger().await.is_empty());
}

#[laravel::test(app = create)]
async fn a_token_at_its_expiry_second_is_refused(app: Application) {
    app.freeze_second();
    let platform = platform();
    let _fake = platform.serve();
    let mut claims = claims("maju-jaya", OPERATION, &params());
    let now = laravel::now().timestamp().as_second();
    claims["iat"] = json!(now - 100);
    claims["exp"] = json!(now);

    let response = send(&app, &platform, &claims).await;

    response.assert_status(401);
    assert!(ledger().await.is_empty());
}

#[laravel::test(app = create)]
async fn a_token_signed_by_another_key_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let claims = claims("maju-jaya", OPERATION, &params());
    local_tenant("maju-jaya").await;

    // A key the platform does not publish.
    let unknown = json!({ "alg": "RS256", "typ": "support+jwt", "kid": "another-key" });
    let token = platform.sign_with(&unknown, &claims);
    let response = call(&app, &token, OPERATION, tenant_id("maju-jaya"), &params()).await;
    response.assert_status(401);
    assert_eq!(code(&response), "support_token_invalid");

    // The published key, but a payload that is not what was signed.
    let good = order(&platform, &claims);
    let other = order(&platform, &json!({ "sub": "someone-else" }));
    let mut parts: Vec<&str> = good.split('.').collect();
    parts[1] = other.split('.').nth(1).unwrap();
    let forged = parts.join(".");
    call(&app, &forged, OPERATION, tenant_id("maju-jaya"), &params())
        .await
        .assert_status(401);

    assert!(ledger().await.is_empty());
}

#[laravel::test(app = create)]
async fn alg_none_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let claims = claims("maju-jaya", OPERATION, &params());
    local_tenant("maju-jaya").await;

    for alg in ["none", "HS256", "RS512"] {
        let header = json!({ "alg": alg, "typ": "support+jwt", "kid": "test-key" });
        let token = platform.sign_with(&header, &claims);

        call(&app, &token, OPERATION, tenant_id("maju-jaya"), &params())
            .await
            .assert_status(401);
    }
    let unsigned = format!(
        "{}.{}.",
        order(&platform, &claims).split('.').next().unwrap(),
        order(&platform, &claims).split('.').nth(1).unwrap()
    );
    call(&app, &unsigned, OPERATION, tenant_id("maju-jaya"), &params())
        .await
        .assert_status(401);
    assert!(ledger().await.is_empty());
}

#[laravel::test(app = create)]
async fn a_token_for_another_application_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    for audience in [FakePlatform::CANDIDATE_CLIENT_ID, "another-application"] {
        let mut claims = claims("maju-jaya", OPERATION, &params());
        claims["aud"] = json!(audience);

        send(&app, &platform, &claims).await.assert_status(401);
    }
    let mut elsewhere = claims("maju-jaya", OPERATION, &params());
    elsewhere["iss"] = json!("https://evil.example.test");
    send(&app, &platform, &elsewhere).await.assert_status(401);

    assert!(ledger().await.is_empty());
}

#[laravel::test(app = create)]
async fn an_id_token_or_a_logout_token_is_not_a_support_token(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    local_tenant("maju-jaya").await;

    for typ in ["JWT", "logout+jwt", "secevent+jwt", "at+jwt"] {
        let token = platform.sign_with(&header(typ), &claims("maju-jaya", OPERATION, &params()));

        call(&app, &token, OPERATION, tenant_id("maju-jaya"), &params())
            .await
            .assert_status(401);
    }
    assert!(ledger().await.is_empty());
}

#[laravel::test(app = create)]
async fn a_token_living_more_than_five_minutes_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let mut claims = claims("maju-jaya", OPERATION, &params());
    claims["exp"] = json!(claims["iat"].as_i64().unwrap() + 301);

    send(&app, &platform, &claims).await.assert_status(401);

    let mut never = claims.clone();
    never.as_object_mut().unwrap().remove("exp");
    send(&app, &platform, &never).await.assert_status(401);
    assert!(ledger().await.is_empty());
}

#[laravel::test(app = create)]
async fn a_token_without_jti_ticket_reason_or_params_hash_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    for missing in [
        "jti",
        "ticket",
        "reason",
        "params_sha256",
        "sub",
        "name",
        "tenant",
        "operation",
        "run",
    ] {
        let mut claims = claims("maju-jaya", OPERATION, &params());
        claims.as_object_mut().unwrap().remove(missing);

        let response = send(&app, &platform, &claims).await;

        response.assert_status(401);
        assert_eq!(code(&response), "support_token_invalid", "without {missing}");
    }
    // Empty or misshapen is as good as missing.
    for (name, value) in [
        ("jti", json!("")),
        ("jti", json!("j".repeat(65))),
        ("ticket", json!("  ")),
        ("reason", json!("")),
        ("params_sha256", json!("bukan-hash")),
        ("params_sha256", json!("F".repeat(64))),
        ("run", json!("12")),
        ("run", json!(0)),
        ("approval", json!("1")),
        ("sub", json!(7)),
    ] {
        let mut claims = claims("maju-jaya", OPERATION, &params());
        claims[name] = value.clone();

        send(&app, &platform, &claims).await.assert_status(401);
    }
    assert!(ledger().await.is_empty());
}

#[laravel::test(app = create)]
async fn the_same_token_twice_is_refused_409_and_runs_once(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let claims = claims("maju-jaya", OPERATION, &params());

    send(&app, &platform, &claims).await.assert_ok();
    let again = send(&app, &platform, &claims).await;

    again.assert_status(409);
    assert_eq!(code(&again), "token_used");
    assert_eq!(ledger().await.len(), 1, "the operation ran once");
}

#[laravel::test(app = create)]
async fn an_order_with_an_approval_must_name_its_approver_else_401(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    for approver in [
        Value::Null,
        json!(""),
        json!("   "),
        json!(7),
        json!(["sub-penyetuju"]),
        json!("p".repeat(101)),
        json!("penyetuju dengan spasi"),
        json!("penyetuju/../x"),
    ] {
        let mut claims = claims("maju-jaya", OPERATION, &params());
        claims["approver"] = approver.clone();

        let response = send(&app, &platform, &claims).await;

        response.assert_status(401);
        assert_eq!(code(&response), "support_token_invalid", "{approver}");
    }
    let mut unnamed = claims("maju-jaya", OPERATION, &params());
    unnamed.as_object_mut().unwrap().remove("approver");
    send(&app, &platform, &unnamed).await.assert_status(401);

    assert!(ledger().await.is_empty(), "none of them was spent");
}

#[laravel::test(app = create)]
async fn an_order_approved_by_the_one_who_runs_it_is_refused_401(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    for approver in [SUB.to_owned(), SUB.to_ascii_uppercase()] {
        let mut claims = claims("maju-jaya", OPERATION, &params());
        claims["approver"] = json!(approver);

        let response = send(&app, &platform, &claims).await;

        response.assert_status(401);
        assert_eq!(code(&response), "support_token_invalid", "{approver}");
    }
    assert!(ledger().await.is_empty(), "neither was spent");
}

#[laravel::test(app = create)]
async fn an_order_without_an_approval_must_not_name_an_approver(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    for approver in [json!("sub-penyetuju"), json!(""), json!(0), json!(false)] {
        let mut claims = claims("maju-jaya", OPERATION, &params());
        claims["approval"] = Value::Null;
        claims["approver"] = approver.clone();

        let response = send(&app, &platform, &claims).await;

        response.assert_status(401);
        assert_eq!(code(&response), "support_token_invalid", "{approver}");
    }
    // An approval that is no whole number above zero is no approval, and so names nobody either.
    for approval in [json!(0), json!(-3), json!(1.5), json!("9"), json!(true)] {
        let mut claims = claims("maju-jaya", OPERATION, &params());
        claims["approval"] = approval.clone();

        send(&app, &platform, &claims).await.assert_status(401);
    }
    assert!(ledger().await.is_empty(), "none of them was spent");
}

#[laravel::test(app = create)]
async fn an_order_with_neither_an_approval_nor_an_approver_is_taken_and_reaches_the_rule_of_the_operation(
    app: Application,
) {
    let platform = platform();
    let _fake = platform.serve();

    for approver in [Some(Value::Null), None] {
        let mut claims = claims("maju-jaya", "employees.role.remove", &params());
        claims["approval"] = Value::Null;
        match approver {
            Some(value) => claims["approver"] = value,
            None => {
                claims.as_object_mut().unwrap().remove("approver");
            }
        }
        seed_member("maju-jaya").await;
        let token = order(&platform, &claims);

        let response = call(&app, &token, "employees.role.remove", tenant_id("maju-jaya"), &params()).await;

        response.assert_ok();
    }
}

#[laravel::test(app = create)]
async fn an_approval_that_is_no_positive_whole_number_is_refused_even_when_no_approver_is_named(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    // An order that names an approval names it rightly, or is not taken. One that needs none must not
    // slip through as if it had never named one (and the mistake is the same whoever is named).
    let cases = [
        ("employees.role.remove", json!(0), Some(Value::Null)),
        ("employees.role.remove", json!(-1), Some(Value::Null)),
        ("employees.role.remove", json!("9"), None),
        ("employees.role.remove", json!(1.5), None),
        ("employees.role.remove", json!(true), Some(Value::Null)),
        ("employees.role.remove", json!(0), Some(json!("sub-penyetuju"))),
        (OPERATION, json!(0), Some(Value::Null)),
        (OPERATION, json!(-1), None),
        (OPERATION, json!(-1), Some(json!("sub-penyetuju"))),
    ];
    for (operation, approval, approver) in cases {
        let mut claims = claims("maju-jaya", operation, &params());
        claims["approval"] = approval.clone();
        match approver.clone() {
            Some(value) => claims["approver"] = value,
            None => {
                claims.as_object_mut().unwrap().remove("approver");
            }
        }
        seed_member("maju-jaya").await;
        let token = order(&platform, &claims);

        let response = call(&app, &token, operation, tenant_id("maju-jaya"), &params()).await;

        response.assert_status(401);
        assert_eq!(
            code(&response),
            "support_token_invalid",
            "{operation} with approval {approval} and approver {approver:?}"
        );
    }
    assert!(ledger().await.is_empty(), "none of them was spent");
}

#[laravel::test(app = create)]
async fn the_approval_and_its_approver_are_written_in_the_ledger(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let mut claims = claims("maju-jaya", OPERATION, &params());
    claims["approval"] = json!(515);

    send(&app, &platform, &claims).await.assert_ok();

    let kept = ledger().await;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].approval_id, Some(515));
    assert_eq!(kept[0].approver_sub.as_deref(), Some("sub-penyetuju"));
}

#[laravel::test(app = create)]
async fn an_order_without_an_approval_leaves_neither_in_the_ledger(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    seed_member("maju-jaya").await;
    let mut claims = claims("maju-jaya", "employees.role.remove", &params());
    claims["approval"] = Value::Null;
    claims["approver"] = Value::Null;
    let token = order(&platform, &claims);

    call(&app, &token, "employees.role.remove", tenant_id("maju-jaya"), &params())
        .await
        .assert_ok();

    let kept = ledger().await;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].approval_id, None);
    assert_eq!(kept[0].approver_sub, None);
}

#[laravel::test(app = create)]
async fn the_ledger_itself_holds_an_approval_with_its_approver_and_once_per_tenant(_app: Application) {
    use laravel::model::create;

    let tenant = local_tenant("maju-jaya").await;
    let other = local_tenant("sentosa").await;
    let spent = async |tenant: &Tenant, jti: &str, approval: Option<u64>, approver: Option<&str>| {
        create!(SupportCallLog {
            tenant_id: tenant.id,
            jti: jti,
            operation: OPERATION,
            actor_sub: SUB,
            ticket: "TKT-1",
            run_id: 1,
            status: CallStatus::Started,
            approval_id: approval,
            approver_sub: approver.map(str::to_owned),
        })
        .await
    };

    in_tenant("maju-jaya", async || {
        assert!(
            spent(&tenant, "j-1", Some(5), None).await.is_err(),
            "an approval without its approver"
        );
        assert!(
            spent(&tenant, "j-2", None, Some("sub-penyetuju")).await.is_err(),
            "an approver without approval"
        );
        spent(&tenant, "j-3", Some(5), Some("sub-penyetuju")).await.unwrap();
        let again = spent(&tenant, "j-4", Some(5), Some("sub-lain")).await;
        assert!(
            laravel::db::is_unique_violation(&again.unwrap_err()),
            "one approval, one order"
        );
        // Any number of orders carry no approval.
        spent(&tenant, "j-5", None, None).await.unwrap();
        spent(&tenant, "j-6", None, None).await.unwrap();
    })
    .await;
    // Another tenant's ledger is another book.
    in_tenant("sentosa", async || {
        spent(&other, "j-1", Some(5), Some("sub-penyetuju")).await.unwrap();
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_same_approval_on_a_second_order_is_refused_409_approval_used_and_runs_once(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    seed_member("maju-jaya").await;
    let first = json!({ "employee_number": "E-001", "role": "hr_officer" });
    let second = json!({ "employee_number": "E-001", "role": "hr_manager" });
    let mut one = claims("maju-jaya", OPERATION, &first);
    one["approval"] = json!(4242);
    let mut two = claims("maju-jaya", OPERATION, &second);
    two["approval"] = json!(4242);
    assert_ne!(one["jti"], two["jti"], "two orders of their own");

    let taken = call(&app, &order(&platform, &one), OPERATION, tenant_id("maju-jaya"), &first).await;
    taken.assert_ok();
    let again = call(
        &app,
        &order(&platform, &two),
        OPERATION,
        tenant_id("maju-jaya"),
        &second,
    )
    .await;

    again.assert_status(409);
    assert_eq!(code(&again), "approval_used");
    assert_eq!(ledger().await.len(), 1, "the second order was not even written");
    let person = User::first_where(User::sub.eq("sub-seed")).await.unwrap().unwrap();
    let roles = in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        access::roles(&person, &tenant).await.unwrap()
    })
    .await;
    assert!(roles.contains(&"hr_officer".to_owned()));
    assert!(
        !roles.contains(&"hr_manager".to_owned()),
        "the change happened once: {roles:?}"
    );

    // Sent again it is refused for the same reason: it was never written.
    let retried = call(
        &app,
        &order(&platform, &two),
        OPERATION,
        tenant_id("maju-jaya"),
        &second,
    )
    .await;
    retried.assert_status(409);
    assert_eq!(code(&retried), "approval_used");
}

#[laravel::test(app = create)]
async fn the_same_token_twice_is_still_token_used_not_approval_used(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let claims = claims("maju-jaya", OPERATION, &params());

    send(&app, &platform, &claims).await.assert_ok();
    let again = send(&app, &platform, &claims).await;

    again.assert_status(409);
    assert_eq!(code(&again), "token_used");
    assert_eq!(ledger().await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_refused_operation_still_spends_the_token(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let claims = claims("maju-jaya", OPERATION, &params());
    let token = order(&platform, &claims);
    seed_member("maju-jaya").await;
    let other = json!({ "employee_number": "E-999", "role": "hr_manager" });

    let refused = call(&app, &token, OPERATION, tenant_id("maju-jaya"), &other).await;

    refused.assert_status(403);
    assert_eq!(code(&refused), "params_mismatch");
    let kept = ledger().await;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].status, CallStatus::Refused);
    assert_eq!(kept[0].http_status, Some(403));

    // The right body is too late: the order was read.
    let retried = call(&app, &token, OPERATION, tenant_id("maju-jaya"), &params()).await;
    retried.assert_status(409);
    assert_eq!(ledger().await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_token_for_another_operation_than_the_route_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    local_tenant("maju-jaya").await;
    let claims = claims("maju-jaya", "employees.role.remove", &params());
    let token = order(&platform, &claims);

    let response = call(&app, &token, OPERATION, tenant_id("maju-jaya"), &params()).await;

    response.assert_status(403);
    assert_eq!(code(&response), "operation_mismatch");
    assert!(ledger().await.is_empty(), "the order stays unspent");
}

#[laravel::test(app = create)]
async fn a_token_for_another_tenant_than_the_body_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    local_tenant("maju-jaya").await;
    local_tenant("sentosa").await;
    let token = order(&platform, &claims("maju-jaya", OPERATION, &params()));

    let response = call(&app, &token, OPERATION, tenant_id("sentosa"), &params()).await;

    response.assert_status(403);
    assert_eq!(code(&response), "tenant_mismatch");
    assert!(ledger().await.is_empty());
    let in_sentosa = in_tenant("sentosa", async || SupportCallLog::query().count().await.unwrap()).await;
    assert_eq!(in_sentosa, 0, "nothing was written in the tenant of the body");

    // A body that names no tenant is no tenant.
    let token = order(&platform, &claims("maju-jaya", OPERATION, &params()));
    let bare = app
        .post(format!("{}/{OPERATION}", fixtures::support::ROUTE))
        .token(&token)
        .header("accept", "application/json")
        .json(json!({ "params": params() }))
        .await;
    bare.assert_status(403);
    assert_eq!(code(&bare), "tenant_mismatch");
}

#[laravel::test(app = create)]
async fn a_token_of_an_unknown_tenant_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let unknown = "11111111-2222-4333-8444-555555555555";
    let mut claims = claims("maju-jaya", OPERATION, &params());
    claims["tenant"] = json!(unknown);
    let token = order(&platform, &claims);

    let response = call(&app, &token, OPERATION, unknown, &params()).await;

    response.assert_status(404);
    assert_eq!(code(&response), "tenant_unknown");
}

#[laravel::test(app = renamed)]
async fn the_refusal_of_an_unknown_tenant_names_the_application_as_configured(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let unknown = "11111111-2222-4333-8444-555555555555";
    let mut claims = claims("maju-jaya", OPERATION, &params());
    claims["tenant"] = json!(unknown);
    let token = order(&platform, &claims);

    let response = call(&app, &token, OPERATION, unknown, &params()).await;

    response.assert_status(404);
    let body: Value = serde_json::from_str(&response.text()).unwrap_or_default();
    let said = body["error"]["message"].as_str().unwrap_or_default();
    assert!(said.contains("Acme") && !said.contains("HRMS"), "{said}");
}

#[laravel::test(app = create)]
async fn a_tenant_that_is_not_ready_is_503_and_the_token_stays_unspent(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let claims = claims("maju-jaya", OPERATION, &params());
    let newest = crate::shared::tenancy::NEWEST_MIGRATION;
    as_administrator(
        "maju-jaya",
        &format!("DELETE FROM hrms.migrations WHERE migration = '{newest}';"),
    );

    let response = raw(&app, &platform, &claims).await;

    response.assert_status(503);
    assert_eq!(code(&response), "tenant_not_ready");

    as_administrator(
        "maju-jaya",
        &format!("INSERT INTO hrms.migrations (migration, batch) VALUES ('{newest}', 1);"),
    );
    // Whatever the operation makes of it, it was not spent by the 503: there is an employee to find or not.
    let taken = raw(&app, &platform, &claims).await;
    assert_ne!(taken.status().as_u16(), 503);
    assert_ne!(taken.status().as_u16(), 409, "it was not spent by the 503");
    assert_eq!(ledger().await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_body_that_differs_from_the_params_hash_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    local_tenant("maju-jaya").await;

    for body in [
        json!({ "employee_number": "E-002", "role": "hr_manager" }),
        json!({ "employee_number": "E-001", "role": "hr_manager", "extra": true }),
        json!({}),
    ] {
        let token = order(&platform, &claims("maju-jaya", OPERATION, &params()));
        let response = call(&app, &token, OPERATION, tenant_id("maju-jaya"), &body).await;

        response.assert_status(403);
        assert_eq!(code(&response), "params_mismatch");
    }
    // Key order in the body does not matter.
    seed_member("maju-jaya").await;
    let token = order(&platform, &claims("maju-jaya", OPERATION, &params()));
    let reordered: Value = serde_json::from_str(r#"{"role":"hr_manager","employee_number":"E-001"}"#).unwrap();
    call(&app, &token, OPERATION, tenant_id("maju-jaya"), &reordered)
        .await
        .assert_ok();
}

#[laravel::test(app = create)]
async fn an_ordinary_access_token_is_not_taken_here_and_a_support_token_is_not_taken_elsewhere(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    local_tenant("maju-jaya").await;

    // An access token the platform would vouch for.
    let userinfo = fixtures::bearer("sub-sari");
    let response = call(&app, fixtures::TOKEN, OPERATION, tenant_id("maju-jaya"), &params()).await;
    response.assert_status(401);
    assert_eq!(code(&response), "support_token_invalid");
    drop(userinfo);

    // A support order at an ordinary route: the platform has never heard of it as an access token.
    let token = order(&platform, &claims("maju-jaya", OPERATION, &params()));
    for path in ["/api/v1/hrms/employees", "/api/v1/hrms/context"] {
        app.get(path)
            .token(&token)
            .header("accept", "application/json")
            .await
            .assert_status(401);
    }
    assert!(ledger().await.is_empty());
}

#[laravel::test(app = create)]
async fn the_support_actor_is_not_a_member_of_the_tenant_nor_linked_to_an_employee_nor_a_permission_holder(
    app: Application,
) {
    let platform = platform();
    let _fake = platform.serve();

    send(&app, &platform, &claims("maju-jaya", OPERATION, &params()))
        .await
        .assert_ok();

    let actor = User::first_where(User::sub.eq(SUB)).await.unwrap().expect("the actor");
    assert_eq!(actor.email, format!("support-{SUB}@dukungan.invalid"));
    assert_eq!(actor.name, "Dewi Dukungan");
    assert!(!actor.email_verified);
    assert!(actor.password.is_none(), "nothing to sign in with");
    assert!(!actor.suspended && actor.deleted_at.is_none());

    assert_eq!(
        TenantUser::query()
            .filter(TenantUser::user_id.eq(actor.id))
            .count()
            .await
            .unwrap(),
        0
    );
    let tenant = Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")))
        .await
        .unwrap()
        .unwrap();
    in_tenant("maju-jaya", async || {
        let ports = ports();
        assert!(ports.permissions().member(&tenant, actor.id).await.unwrap().is_none());
        assert!(access::roles(&actor, &tenant).await.unwrap().is_empty());
        assert!(access::direct_permissions(&actor, &tenant).await.unwrap().is_empty());
        for name in permission::ALL {
            let holders = ports.permissions().holding(&tenant, name).await.unwrap();
            assert!(holders.iter().all(|holder| holder.id != actor.id), "{name}");
        }
        let linked = ports
            .employees()
            .by_accounts(crate::shared::tenancy::TenantScope::of(&tenant), vec![actor.id])
            .await
            .unwrap();
        assert!(linked.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_existing_account_of_the_same_sub_is_reused_unchanged(app: Application) {
    use laravel::model::create;

    let platform = platform();
    let _fake = platform.serve();
    let existing = create!(User {
        sub: SUB,
        name: "Nama Asli",
        email: "asli@example.test",
        email_verified: true,
    })
    .await
    .unwrap();

    send(&app, &platform, &claims("maju-jaya", OPERATION, &params()))
        .await
        .assert_ok();

    let users = User::query().filter(User::sub.eq(SUB)).get().await.unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].id, existing.id);
    assert_eq!(users[0].name, "Nama Asli");
    assert_eq!(users[0].email, "asli@example.test");
    assert!(users[0].email_verified);
}

#[laravel::test(app = create)]
async fn a_suspended_or_deleted_actor_is_refused(app: Application) {
    use laravel::model::create;

    let platform = platform();
    let _fake = platform.serve();
    create!(User {
        sub: SUB,
        name: "Nama Asli",
        email: "asli@example.test",
        suspended: true,
    })
    .await
    .unwrap();

    let response = send(&app, &platform, &claims("maju-jaya", OPERATION, &params())).await;

    response.assert_status(403);
    assert_eq!(code(&response), "actor_forbidden");
}

#[laravel::test(app = create)]
async fn support_operate_is_not_among_the_permissions_and_no_default_role_holds_it(_app: Application) {
    assert_eq!(OPERATE, "support.operate");
    for name in permission::ALL {
        assert!(!name.starts_with("support"), "{name}");
    }
    for one in role::ALL {
        for name in access::role_permissions(one) {
            assert!(!name.starts_with("support"), "{one} holds {name}");
        }
    }
    assert!(!permission::ALL.contains(&format!("{OPERATE}:{OPERATION}").as_str()));
}

#[test]
fn params_sha256_matches_the_shared_vector() {
    let shared: Value = serde_json::from_str(SHARED_PARAMS).unwrap();
    assert_eq!(params_sha256(&shared), SHARED_HASH);

    let reordered: Value = serde_json::from_str(r#"{ "role": "hr_manager", "employee_number": "E-001" }"#).unwrap();
    assert_eq!(params_sha256(&reordered), SHARED_HASH);
    assert_ne!(
        params_sha256(&json!({ "employee_number": "E-002", "role": "hr_manager" })),
        SHARED_HASH
    );

    let nested_a: Value = serde_json::from_str(r#"{"b":{"y":1,"x":"é"},"a":[1,2]}"#).unwrap();
    let nested_b: Value = serde_json::from_str(r#"{"a":[1,2],"b":{"x":"é","y":1}}"#).unwrap();
    assert_eq!(params_sha256(&nested_a), params_sha256(&nested_b));
}

#[laravel::test(app = create)]
async fn a_call_knows_its_permission_permits_only_its_operation_and_hides_its_token(_app: Application) {
    use laravel::model::create;

    let tenant = local_tenant("maju-jaya").await;
    let actor = create!(User {
        sub: SUB,
        name: "Dewi Dukungan",
        email: "support@dukungan.invalid",
    })
    .await
    .unwrap();
    let call = support::SupportCall {
        tenant,
        actor,
        operation: OPERATION.to_owned(),
        ticket: "TKT-500".to_owned(),
        reason: "Karyawan pindah divisi dan tidak lagi mengelola cuti".to_owned(),
        approval: None,
        approver: None,
        run: 9,
        jti: "jti-9".to_owned(),
        params_sha256: SHARED_HASH.to_owned(),
        token: "the-secret-token-text".to_owned(),
    };

    assert_eq!(call.permission(), "support.operate:employees.role.add");
    assert!(call.permits("employees.role.add"));
    for other in ["employees.role.remove", "", "employees.role.add ", "EMPLOYEES.ROLE.ADD"] {
        assert!(!call.permits(other), "{other:?}");
    }
    assert!(call.params_match(&params()));
    assert!(!call.params_match(&json!({ "employee_number": "E-002", "role": "hr_manager" })));
    let shown = format!("{call:?}");
    assert!(!shown.contains("the-secret-token-text"), "{shown}");
    assert!(shown.contains("jti-9"));
}
