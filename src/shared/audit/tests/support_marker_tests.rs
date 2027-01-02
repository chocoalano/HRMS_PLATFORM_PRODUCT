//! What an entry written while the platform's support staff are at work says about it, and that only
//! such a call can make it say so.

use laravel::context;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use crate::shared::audit::{self, AuditEvent, SUPPORT_CONTEXT, VIA};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::support::{APPROVER, SUB, call, claims, local_tenant, order, params, seed_member};
use crate::testing::fixtures::{self, allow_bearer, create, in_tenant, platform, tenant_id};

fn marker(reason: &str) -> Value {
    json!({
        "via": VIA,
        "operation": "employees.role.add",
        "ticket": "TKT-500",
        "reason": reason,
        "approval": null,
        "approver": null,
        "run": 12,
        "jti": "jti-12",
    })
}

async fn trail() -> Vec<AuditEvent> {
    AuditEvent::query().order_by(AuditEvent::id.asc()).get().await.unwrap()
}

async fn tenant() -> Tenant {
    local_tenant("maju-jaya").await
}

#[laravel::test(app = create)]
async fn an_entry_written_during_a_support_call_carries_the_marker(_app: Application) {
    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        context::add_hidden(
            SUPPORT_CONTEXT,
            marker("Karyawan pindah divisi dan tidak lagi mengelola cuti"),
        );

        audit::record(
            &tenant,
            None,
            "access.updated",
            "7",
            json!({ "roles_after": ["employee"] }),
        )
        .await
        .unwrap();
        audit::record_change(
            &tenant,
            None,
            "access.updated",
            "7",
            json!({}),
            Some(&json!({"a": 1})),
            Some(&json!({"a": 2})),
        )
        .await
        .unwrap();
        audit::record_access(
            &tenant,
            None,
            "employee.identity_viewed",
            "E-1",
            Some("audit"),
            json!({}),
        )
        .await
        .unwrap();

        let kept = trail().await;
        assert_eq!(kept.len(), 3, "every way of writing is marked");
        for entry in &kept {
            assert_eq!(
                entry.meta.0["support"],
                marker("Karyawan pindah divisi dan tidak lagi mengelola cuti")
            );
        }
        assert_eq!(
            kept[0].meta.0["roles_after"],
            json!(["employee"]),
            "what the entry said stays"
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_marker_is_added_to_an_empty_meta_and_to_one_with_keys(_app: Application) {
    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        context::add_hidden(SUPPORT_CONTEXT, marker("Alasan yang cukup panjang untuk dicatat"));

        audit::record(&tenant, None, "a.b", "1", json!({})).await.unwrap();
        audit::record(&tenant, None, "a.b", "2", Value::Null).await.unwrap();
        audit::record(&tenant, None, "a.b", "3", json!({ "fields": ["x"] }))
            .await
            .unwrap();

        let kept = trail().await;
        for entry in &kept {
            assert_eq!(entry.meta.0["support"]["via"], VIA);
        }
        assert_eq!(kept[2].meta.0["fields"], json!(["x"]));
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_entry_outside_a_support_call_has_no_marker(_app: Application) {
    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;

        audit::record(&tenant, None, "a.b", "1", json!({ "fields": ["x"] }))
            .await
            .unwrap();

        assert_eq!(trail().await[0].meta.0, json!({ "fields": ["x"] }));
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_reason_is_cut_at_500_characters(_app: Application) {
    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        context::add_hidden(SUPPORT_CONTEXT, marker(&"é".repeat(900)));

        audit::record(&tenant, None, "a.b", "1", json!({})).await.unwrap();

        let reason = trail().await[0].meta.0["support"]["reason"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(reason.chars().count(), 500);
    })
    .await;
}

/// The marker comes from the context only the support middleware sets, so nothing a caller sends
/// reaches it: not a header, not a field of the body, not the correlation id.
#[laravel::test(app = create)]
async fn a_request_cannot_set_the_marker_by_any_header_or_body_field(app: Application) {
    let _fake = fixtures::bearer("sub-ayu");
    allow_bearer(&app, "sub-ayu", &[permission::EMPLOYEES_CREATE]).await;
    let forged = marker("Dipalsukan oleh pemanggil yang bukan dukungan");

    let response = app
        .post("/api/v1/hrms/employees")
        .token(fixtures::TOKEN)
        .header("accept", "application/json")
        .header("idempotency-key", "0123456789abcdef")
        .header("x-support-call", forged.to_string())
        .header("x-correlation-id", "sup-12")
        .json(json!({
            "employee_code": "E-010",
            "full_name": "Rina Permata",
            "email": "rina@example.test",
            "join_date": "2026-01-05",
            "employment_status": "PKWTT",
            "support_call": forged,
            "meta": { "support": forged },
            "support": forged,
        }))
        .await;

    response.assert_status(201);
    let entries = in_tenant("maju-jaya", async || trail().await).await;
    assert!(!entries.is_empty());
    for entry in entries {
        assert!(entry.meta.0.get("support").is_none(), "{:?}", entry.meta.0);
    }
}

#[laravel::test(app = create)]
async fn the_context_is_gone_after_the_request(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    seed_member("maju-jaya").await;
    let token = order(&platform, &claims("maju-jaya", "employees.role.add", &params()));

    call(&app, &token, "employees.role.add", tenant_id("maju-jaya"), &params())
        .await
        .assert_ok();

    assert!(context::get_hidden::<Value>(SUPPORT_CONTEXT).is_none());
    assert!(!context::has(SUPPORT_CONTEXT));
    let _ = SUB;
}

#[laravel::test(app = create)]
async fn the_marker_carries_the_approval_and_its_approver(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    seed_member("maju-jaya").await;
    let mut claims = claims("maju-jaya", "employees.role.add", &params());
    claims["approval"] = json!(31);
    let token = order(&platform, &claims);

    call(&app, &token, "employees.role.add", tenant_id("maju-jaya"), &params())
        .await
        .assert_ok();

    let entries = in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq("access.updated"))
            .get()
            .await
            .unwrap()
    })
    .await;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].meta.0["support"]["approval"], json!(31));
    assert_eq!(entries[0].meta.0["support"]["approver"], json!(APPROVER));
}

#[laravel::test(app = create)]
async fn the_marker_of_an_order_without_an_approval_says_neither(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    seed_member("maju-jaya").await;
    let params = json!({ "employee_number": "E-001", "role": "hr_officer" });
    let mut claims = claims("maju-jaya", "employees.role.remove", &params);
    claims["approval"] = Value::Null;
    claims["approver"] = Value::Null;
    let token = order(&platform, &claims);
    // The member must hold the role for there to be an entry.
    let person = crate::shared::auth::User::first_where(crate::shared::auth::User::sub.eq("sub-seed"))
        .await
        .unwrap()
        .unwrap();
    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        crate::shared::auth::access::sync_access(
            &person,
            &tenant,
            &["employee".to_owned(), "hr_officer".to_owned()],
            &[],
        )
        .await
        .unwrap();
    })
    .await;

    call(&app, &token, "employees.role.remove", tenant_id("maju-jaya"), &params)
        .await
        .assert_ok();

    let entries = in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq("access.updated"))
            .order_by(AuditEvent::id.desc())
            .get()
            .await
            .unwrap()
    })
    .await;
    let support = entries[0].meta.0["support"].as_object().expect("a marker");
    assert_eq!(support.get("approval"), Some(&Value::Null));
    assert_eq!(support.get("approver"), Some(&Value::Null));
    assert_eq!(support["operation"], "employees.role.remove");
}
