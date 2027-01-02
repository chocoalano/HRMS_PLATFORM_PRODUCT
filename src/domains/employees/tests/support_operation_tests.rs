//! What the platform's support staff may have done in a tenant, through the named operations: each
//! changes what the ordinary screens would change, with the same rules, and says in the trail that
//! it came through the platform. Each operation has two tests named after it, which
//! `support_contract_tests` insists on.

use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::employees::records::Employee;
use crate::domains::employees::{RevokeAccess, manage_permissions, ports};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::auth::support::{CallStatus, SupportCallLog};
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::support::{APPROVER, SUB, call, claims, local_tenant, order};
use crate::testing::fixtures::{self, create, in_tenant, sign_in, sso_tenant, tenant_id};

/// Budi works in Maju Jaya and Dewi in Sentosa.
fn platform() -> FakePlatform {
    let platform = FakePlatform::new();
    platform
        .person("sub-budi", "Budi Santoso", "budi@example.test")
        .grant("sub-budi", vec![sso_tenant("maju-jaya", "user")])
        .person("sub-dewi", "Dewi Lestari", "dewi@example.test")
        .grant("sub-dewi", vec![sso_tenant("sentosa", "user")]);

    platform
}

pub(super) struct World {
    pub(super) app: Application,
    pub(super) platform: FakePlatform,
}

/// Budi and Dewi have signed in, so they are members, and each has an employee record: Budi's E-001
/// in Maju Jaya, Dewi's E-201 in Sentosa. E-002 has no account.
pub(super) async fn world(app: Application) -> (World, laravel::http::client::HttpFake) {
    let platform = platform();
    let fake = platform.serve();
    for (sub, slug, number, name) in [
        ("sub-budi", "maju-jaya", "E-001", "Budi S."),
        ("sub-dewi", "sentosa", "E-201", "Dewi L."),
    ] {
        let cookies = sign_in(&app, &platform, sub).await;
        app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
        let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
        in_tenant(slug, async || {
            let tenant = local_tenant(slug).await;
            create!(Employee {
                tenant_id: tenant.id,
                employee_number: number,
                full_name: name,
                email: Some(format!("{sub}@example.test")),
                user_id: Some(user.id),
            })
            .await
            .unwrap();
        })
        .await;
    }
    in_tenant("maju-jaya", async || {
        create!(Employee {
            tenant_id: local_tenant("maju-jaya").await.id,
            employee_number: "E-002",
            full_name: "Tanpa Akun",
        })
        .await
        .unwrap();
    })
    .await;

    (World { app, platform }, fake)
}

impl World {
    /// The operation ordered for `slug`, with an approval of its own and its approver in the order when
    /// `approved`, and neither when not.
    pub(super) async fn order(&self, slug: &str, operation: &str, params: &Value, approved: bool) -> TestResponse {
        let mut claims = claims(slug, operation, params);
        if !approved {
            claims["approval"] = Value::Null;
            claims["approver"] = Value::Null;
        }
        let token = order(&self.platform, &claims);

        call(&self.app, &token, operation, tenant_id(slug), params).await
    }

    async fn order_with_claims(&self, slug: &str, operation: &str, params: &Value, claims: &Value) -> TestResponse {
        let token = order(&self.platform, claims);

        call(&self.app, &token, operation, tenant_id(slug), params).await
    }
}

async fn tenant_of(slug: &str) -> Tenant {
    local_tenant(slug).await
}

async fn user(sub: &str) -> User {
    User::first_where(User::sub.eq(sub)).await.unwrap().unwrap()
}

async fn held(slug: &str, sub: &str) -> (Vec<String>, Vec<String>) {
    let person = user(sub).await;
    in_tenant(slug, async || {
        let tenant = tenant_of(slug).await;

        (
            access::roles(&person, &tenant).await.unwrap(),
            access::direct_permissions(&person, &tenant).await.unwrap(),
        )
    })
    .await
}

async fn set(slug: &str, sub: &str, roles: &[&str], permissions: &[&str]) {
    let person = user(sub).await;
    in_tenant(slug, async || {
        let tenant = tenant_of(slug).await;
        let roles: Vec<String> = roles.iter().map(|name| (*name).to_owned()).collect();
        let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
        access::sync_access(&person, &tenant, &roles, &permissions)
            .await
            .unwrap();
    })
    .await;
}

async fn trail(slug: &str, action: &str) -> Vec<AuditEvent> {
    in_tenant(slug, async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq(action))
            .order_by(AuditEvent::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

fn code(response: &TestResponse) -> String {
    let body: Value = serde_json::from_str(&response.text()).unwrap_or_default();

    body["error"]["code"].as_str().unwrap_or_default().to_owned()
}

/// The entry says it came through the platform, with the order's own words.
fn assert_marked(entry: &AuditEvent, operation: &str, claims: &Value) {
    let support = &entry.meta.0["support"];
    assert_eq!(support["via"], "dukungan platform");
    assert_eq!(support["operation"], operation);
    assert_eq!(support["ticket"], claims["ticket"]);
    assert_eq!(support["reason"], claims["reason"]);
    assert_eq!(support["run"], claims["run"]);
    assert_eq!(support["jti"], claims["jti"]);
    assert_eq!(support["approval"], claims["approval"]);
    assert_eq!(support["approver"], claims["approver"]);
    assert_eq!(entry.actor_sub.as_deref(), Some(SUB));
    assert_eq!(
        entry.correlation_id.as_deref(),
        Some(format!("sup-{}", claims["run"]).as_str())
    );
}

fn of_employee(number: &str) -> Value {
    json!({ "employee_number": number })
}

fn with(number: &str, key: &str, value: &str) -> Value {
    json!({ "employee_number": number, key: value })
}

// --- employees.role.add ------------------------------------------------------------------------

#[laravel::test(app = create)]
async fn employees_role_add_is_audited_as_support(app: Application) {
    let (world, _fake) = world(app).await;
    let params = with("E-001", "role", "hr_officer");
    let mut claims = claims("maju-jaya", "employees.role.add", &params);
    claims["approval"] = json!(77);

    let response = world
        .order_with_claims("maju-jaya", "employees.role.add", &params, &claims)
        .await;

    response.assert_ok();
    response.assert_json_path("data.operation", "employees.role.add");
    response.assert_json_path("data.changed", true);
    let (roles, _) = held("maju-jaya", "sub-budi").await;
    assert_eq!(roles, ["employee", "hr_officer"]);
    let entries = trail("maju-jaya", "access.updated").await;
    assert_eq!(entries.len(), 1);
    assert_marked(&entries[0], "employees.role.add", &claims);
}

#[laravel::test(app = create)]
async fn employees_role_add_refuses_another_tenants_employee(app: Application) {
    let (world, _fake) = world(app).await;

    let response = world
        .order(
            "maju-jaya",
            "employees.role.add",
            &with("E-201", "role", "hr_officer"),
            true,
        )
        .await;

    response.assert_status(404);
    assert_eq!(code(&response), "employee_not_found");
    assert_eq!(held("sentosa", "sub-dewi").await.0, ["employee"]);
    assert!(trail("sentosa", "access.updated").await.is_empty());
}

#[laravel::test(app = create)]
async fn employees_role_add_twice_is_a_no_op_and_not_an_error(app: Application) {
    let (world, _fake) = world(app).await;
    let params = with("E-001", "role", "hr_officer");

    world
        .order("maju-jaya", "employees.role.add", &params, true)
        .await
        .assert_ok();
    let again = world.order("maju-jaya", "employees.role.add", &params, true).await;

    again.assert_ok();
    again.assert_json_path("data.changed", false);
    assert_eq!(
        trail("maju-jaya", "access.updated").await.len(),
        1,
        "nothing more was written"
    );
}

// --- employees.role.remove ---------------------------------------------------------------------

#[laravel::test(app = create)]
async fn employees_role_remove_is_audited_as_support(app: Application) {
    let (world, _fake) = world(app).await;
    set("maju-jaya", "sub-budi", &["employee", "hr_officer"], &[]).await;
    let params = with("E-001", "role", "hr_officer");
    let claims = claims("maju-jaya", "employees.role.remove", &params);

    let response = world
        .order_with_claims("maju-jaya", "employees.role.remove", &params, &claims)
        .await;

    response.assert_ok();
    response.assert_json_path("data.changed", true);
    assert_eq!(held("maju-jaya", "sub-budi").await.0, ["employee"]);
    let entries = trail("maju-jaya", "access.updated").await;
    assert_eq!(entries.len(), 1);
    assert_marked(&entries[0], "employees.role.remove", &claims);
}

#[laravel::test(app = create)]
async fn employees_role_remove_refuses_another_tenants_employee(app: Application) {
    let (world, _fake) = world(app).await;
    set("sentosa", "sub-dewi", &["employee", "hr_officer"], &[]).await;

    let response = world
        .order(
            "maju-jaya",
            "employees.role.remove",
            &with("E-201", "role", "hr_officer"),
            false,
        )
        .await;

    response.assert_status(404);
    assert_eq!(code(&response), "employee_not_found");
    assert_eq!(held("sentosa", "sub-dewi").await.0, ["employee", "hr_officer"]);
}

#[laravel::test(app = create)]
async fn employees_role_remove_twice_is_a_no_op_and_not_an_error(app: Application) {
    let (world, _fake) = world(app).await;
    set("maju-jaya", "sub-budi", &["employee", "hr_officer"], &[]).await;
    let params = with("E-001", "role", "hr_officer");

    world
        .order("maju-jaya", "employees.role.remove", &params, false)
        .await
        .assert_ok();
    let again = world.order("maju-jaya", "employees.role.remove", &params, false).await;

    again.assert_ok();
    again.assert_json_path("data.changed", false);
    assert_eq!(trail("maju-jaya", "access.updated").await.len(), 1);
}

// --- employees.permission.grant ----------------------------------------------------------------

#[laravel::test(app = create)]
async fn employees_permission_grant_is_audited_as_support(app: Application) {
    let (world, _fake) = world(app).await;
    let params = with("E-001", "permission", permission::EMPLOYEES_VIEW);
    let mut claims = claims("maju-jaya", "employees.permission.grant", &params);
    claims["approval"] = json!(78);

    let response = world
        .order_with_claims("maju-jaya", "employees.permission.grant", &params, &claims)
        .await;

    response.assert_ok();
    response.assert_json_path("data.changed", true);
    assert_eq!(held("maju-jaya", "sub-budi").await.1, [permission::EMPLOYEES_VIEW]);
    let entries = trail("maju-jaya", "access.updated").await;
    assert_eq!(entries.len(), 1);
    assert_marked(&entries[0], "employees.permission.grant", &claims);
}

#[laravel::test(app = create)]
async fn employees_permission_grant_refuses_another_tenants_employee(app: Application) {
    let (world, _fake) = world(app).await;

    let response = world
        .order(
            "maju-jaya",
            "employees.permission.grant",
            &with("E-201", "permission", permission::EMPLOYEES_VIEW),
            true,
        )
        .await;

    response.assert_status(404);
    assert_eq!(code(&response), "employee_not_found");
    assert!(held("sentosa", "sub-dewi").await.1.is_empty());
}

#[laravel::test(app = create)]
async fn employees_permission_grant_twice_is_a_no_op_and_not_an_error(app: Application) {
    let (world, _fake) = world(app).await;
    let params = with("E-001", "permission", permission::EMPLOYEES_VIEW);

    world
        .order("maju-jaya", "employees.permission.grant", &params, true)
        .await
        .assert_ok();
    let again = world
        .order("maju-jaya", "employees.permission.grant", &params, true)
        .await;

    again.assert_ok();
    again.assert_json_path("data.changed", false);
    assert_eq!(trail("maju-jaya", "access.updated").await.len(), 1);
}

// --- employees.permission.revoke ---------------------------------------------------------------

#[laravel::test(app = create)]
async fn employees_permission_revoke_is_audited_as_support(app: Application) {
    let (world, _fake) = world(app).await;
    set(
        "maju-jaya",
        "sub-budi",
        &["employee"],
        &[permission::EMPLOYEES_VIEW, permission::LEAVE_MANAGE],
    )
    .await;
    let params = with("E-001", "permission", permission::EMPLOYEES_VIEW);
    let claims = claims("maju-jaya", "employees.permission.revoke", &params);

    let response = world
        .order_with_claims("maju-jaya", "employees.permission.revoke", &params, &claims)
        .await;

    response.assert_ok();
    response.assert_json_path("data.changed", true);
    assert_eq!(held("maju-jaya", "sub-budi").await.1, [permission::LEAVE_MANAGE]);
    let entries = trail("maju-jaya", "access.updated").await;
    assert_eq!(entries.len(), 1);
    assert_marked(&entries[0], "employees.permission.revoke", &claims);
}

#[laravel::test(app = create)]
async fn employees_permission_revoke_refuses_another_tenants_employee(app: Application) {
    let (world, _fake) = world(app).await;
    set("sentosa", "sub-dewi", &["employee"], &[permission::EMPLOYEES_VIEW]).await;

    let response = world
        .order(
            "maju-jaya",
            "employees.permission.revoke",
            &with("E-201", "permission", permission::EMPLOYEES_VIEW),
            false,
        )
        .await;

    response.assert_status(404);
    assert_eq!(code(&response), "employee_not_found");
    assert_eq!(held("sentosa", "sub-dewi").await.1, [permission::EMPLOYEES_VIEW]);
}

#[laravel::test(app = create)]
async fn employees_permission_revoke_twice_is_a_no_op_and_not_an_error(app: Application) {
    let (world, _fake) = world(app).await;
    set("maju-jaya", "sub-budi", &["employee"], &[permission::EMPLOYEES_VIEW]).await;
    let params = with("E-001", "permission", permission::EMPLOYEES_VIEW);

    world
        .order("maju-jaya", "employees.permission.revoke", &params, false)
        .await
        .assert_ok();
    let again = world
        .order("maju-jaya", "employees.permission.revoke", &params, false)
        .await;

    again.assert_ok();
    again.assert_json_path("data.changed", false);
    assert_eq!(trail("maju-jaya", "access.updated").await.len(), 1);
}

// --- employees.access.revoke -------------------------------------------------------------------

#[laravel::test(app = create)]
async fn employees_access_revoke_is_audited_as_support(app: Application) {
    let (world, _fake) = world(app).await;
    let queued = queue::fake();
    let params = of_employee("E-001");
    let claims = claims("maju-jaya", "employees.access.revoke", &params);

    let response = world
        .order_with_claims("maju-jaya", "employees.access.revoke", &params, &claims)
        .await;

    response.assert_ok();
    response.assert_json_path("data.changed", true);
    let entries = trail("maju-jaya", "employee.access_revocation_requested").await;
    assert_eq!(entries.len(), 1);
    assert_marked(&entries[0], "employees.access.revoke", &claims);
    assert_eq!(entries[0].subject.as_deref(), Some("E-001"));
    queued.assert_pushed::<RevokeAccess>();
}

#[laravel::test(app = create)]
async fn employees_access_revoke_refuses_another_tenants_employee(app: Application) {
    let (world, _fake) = world(app).await;
    let queued = queue::fake();

    let response = world
        .order("maju-jaya", "employees.access.revoke", &of_employee("E-201"), false)
        .await;

    response.assert_status(404);
    assert_eq!(code(&response), "employee_not_found");
    queued.assert_not_pushed::<RevokeAccess>();
    assert!(
        trail("sentosa", "employee.access_revocation_requested")
            .await
            .is_empty()
    );
}

#[laravel::test(app = create)]
async fn a_revocation_is_queued_with_the_support_sub_as_actor(app: Application) {
    use std::sync::{Arc, Mutex};

    let (world, _fake) = world(app).await;
    let queued = queue::fake();
    let claims = claims("maju-jaya", "employees.access.revoke", &of_employee("E-001"));

    world
        .order_with_claims("maju-jaya", "employees.access.revoke", &of_employee("E-001"), &claims)
        .await
        .assert_ok();

    let carried: Arc<Mutex<Option<RevokeAccess>>> = Arc::default();
    let seen = carried.clone();
    queued.assert_pushed_where::<RevokeAccess>(move |job| {
        *seen.lock().unwrap() = Some((**job).clone());
        true
    });
    let job = carried.lock().unwrap().clone().expect("the job");
    assert_eq!(job.actor, SUB);
    assert_eq!(job.tenant_public_id.as_deref(), Some(tenant_id("maju-jaya")));
    assert_eq!(
        job.correlation_id.as_deref(),
        Some(format!("sup-{}", claims["run"]).as_str())
    );
    assert_eq!(job.sub.as_deref(), Some("sub-budi"));
}

#[laravel::test(app = create)]
async fn an_access_held_by_another_employee_is_not_revoked(app: Application) {
    let (world, _fake) = world(app).await;
    // A second live employee holds the address of Budi's account, which is his own too.
    in_tenant("maju-jaya", async || {
        update!(Employee::query().filter(Employee::employee_number.eq("E-001")) {
            email: Some("budi@example.test".to_owned())
        })
        .await
        .unwrap();
        create!(Employee {
            tenant_id: local_tenant("maju-jaya").await.id,
            employee_number: "E-003",
            full_name: "Budi Lagi",
            email: Some("budi@example.test".to_owned()),
        })
        .await
        .unwrap();
    })
    .await;
    let queued = queue::fake();

    let response = world
        .order("maju-jaya", "employees.access.revoke", &of_employee("E-001"), false)
        .await;

    response.assert_status(422);
    assert_eq!(code(&response), "access_not_revocable");
    queued.assert_not_pushed::<RevokeAccess>();
    assert!(
        trail("maju-jaya", "employee.access_revocation_requested")
            .await
            .is_empty()
    );
}

#[laravel::test(app = create)]
async fn an_employee_with_neither_email_nor_account_cannot_have_access_revoked(app: Application) {
    let (world, _fake) = world(app).await;
    let queued = queue::fake();

    let response = world
        .order("maju-jaya", "employees.access.revoke", &of_employee("E-002"), false)
        .await;

    response.assert_status(422);
    assert_eq!(code(&response), "access_not_revocable");
    queued.assert_not_pushed::<RevokeAccess>();
}

// --- all of them -------------------------------------------------------------------------------

#[laravel::test(app = create)]
async fn a_role_or_permission_that_does_not_exist_is_refused(app: Application) {
    let (world, _fake) = world(app).await;

    for (operation, params, refused) in [
        ("employees.role.add", with("E-001", "role", "owner"), "unknown_role"),
        ("employees.role.remove", with("E-001", "role", "owner"), "unknown_role"),
        (
            "employees.permission.grant",
            with("E-001", "permission", "payroll.nuke"),
            "unknown_permission",
        ),
        (
            "employees.permission.revoke",
            with("E-001", "permission", "payroll.nuke"),
            "unknown_permission",
        ),
    ] {
        let response = world.order("maju-jaya", operation, &params, true).await;

        response.assert_status(422);
        assert_eq!(code(&response), refused, "{operation}");
    }
    assert_eq!(
        held("maju-jaya", "sub-budi").await,
        (vec!["employee".to_owned()], Vec::<String>::new())
    );
    assert!(trail("maju-jaya", "access.updated").await.is_empty());
}

#[laravel::test(app = create)]
async fn permissions_manage_and_audit_manage_cannot_be_given_or_taken_by_support(app: Application) {
    let (world, _fake) = world(app).await;
    set(
        "maju-jaya",
        "sub-budi",
        &["employee"],
        &[permission::PERMISSIONS_MANAGE, permission::AUDIT_MANAGE],
    )
    .await;

    for name in [permission::PERMISSIONS_MANAGE, permission::AUDIT_MANAGE] {
        for operation in ["employees.permission.grant", "employees.permission.revoke"] {
            let response = world
                .order("maju-jaya", operation, &with("E-001", "permission", name), true)
                .await;

            response.assert_status(422);
            assert_eq!(code(&response), "not_for_support", "{operation} {name}");
        }
    }
    assert_eq!(
        held("maju-jaya", "sub-budi").await.1,
        [permission::AUDIT_MANAGE, permission::PERMISSIONS_MANAGE]
    );
    assert!(trail("maju-jaya", "access.updated").await.is_empty());
}

#[laravel::test(app = create)]
async fn an_employee_without_an_account_is_refused(app: Application) {
    let (world, _fake) = world(app).await;
    // An account that never signed in to the tenant is no member of it either.
    in_tenant("maju-jaya", async || {
        let stranger = create!(User {
            sub: "sub-asing",
            name: "Asing",
            email: "asing@example.test",
        })
        .await
        .unwrap();
        create!(Employee {
            tenant_id: local_tenant("maju-jaya").await.id,
            employee_number: "E-004",
            full_name: "Belum Masuk",
            user_id: Some(stranger.id),
        })
        .await
        .unwrap();
    })
    .await;

    for number in ["E-002", "E-004"] {
        let response = world
            .order(
                "maju-jaya",
                "employees.role.remove",
                &with(number, "role", "employee"),
                false,
            )
            .await;

        response.assert_status(422);
        assert_eq!(code(&response), "no_account", "{number}");
    }
    // Nor does someone who was removed exist for it.
    in_tenant("maju-jaya", async || {
        let left = create!(User {
            sub: "sub-lama",
            name: "Lama",
            email: "lama@example.test",
        })
        .await
        .unwrap();
        create!(Employee {
            tenant_id: local_tenant("maju-jaya").await.id,
            employee_number: "E-005",
            full_name: "Sudah Dihapus",
            user_id: Some(left.id),
            deleted_at: Some(laravel::now().timestamp()),
        })
        .await
        .unwrap();
    })
    .await;
    let gone = world
        .order(
            "maju-jaya",
            "employees.role.remove",
            &with("E-005", "role", "employee"),
            false,
        )
        .await;
    gone.assert_status(404);
    assert_eq!(code(&gone), "employee_not_found");
}

#[laravel::test(app = create)]
async fn an_unknown_operation_is_404(app: Application) {
    let (world, _fake) = world(app).await;

    let response = world
        .order(
            "maju-jaya",
            "employees.role.promote",
            &with("E-001", "role", "employee"),
            true,
        )
        .await;

    response.assert_status(404);
    assert_eq!(code(&response), "operation_unknown");
    assert!(trail("maju-jaya", "access.updated").await.is_empty());
}

#[laravel::test(app = create)]
async fn unknown_params_are_422_and_change_nothing(app: Application) {
    let (world, _fake) = world(app).await;

    // The platform signed for exactly these parameters, so the hash matches and the shape is what fails.
    for (operation, params) in [
        (
            "employees.role.remove",
            json!({ "employee_number": "E-001", "role": "employee", "tenant": "sentosa" }),
        ),
        ("employees.role.remove", json!({ "employee_number": "E-001" })),
        (
            "employees.role.remove",
            json!({ "employee_number": 1, "role": "employee" }),
        ),
        (
            "employees.access.revoke",
            json!({ "employee_number": "E-001", "force": true }),
        ),
        ("employees.access.revoke", json!([])),
    ] {
        let response = world.order("maju-jaya", operation, &params, true).await;

        response.assert_status(422);
        assert_eq!(code(&response), "params_invalid", "{operation} {params}");
    }
    assert_eq!(held("maju-jaya", "sub-budi").await.0, ["employee"]);
    assert!(trail("maju-jaya", "access.updated").await.is_empty());

    // Fields the body has besides `tenant` and `params` are not taken either.
    let params = with("E-001", "role", "hr_officer");
    let mut claims = claims("maju-jaya", "employees.role.remove", &params);
    claims["jti"] = json!("jti-extra-field");
    let token = order(&world.platform, &claims);
    let extra = world
        .app
        .post(format!("{}/employees.role.remove", fixtures::support::ROUTE))
        .token(&token)
        .header("accept", "application/json")
        .json(json!({ "tenant": tenant_id("maju-jaya"), "params": params, "actor": "sub-sari" }))
        .await;
    extra.assert_status(422);
    assert_eq!(code(&extra), "params_invalid");
}

#[laravel::test(app = create)]
async fn an_operation_that_needs_approval_without_the_claim_is_refused_403(app: Application) {
    let (world, _fake) = world(app).await;

    for (operation, params) in [
        ("employees.role.add", with("E-001", "role", "hr_officer")),
        (
            "employees.permission.grant",
            with("E-001", "permission", permission::EMPLOYEES_VIEW),
        ),
    ] {
        let response = world.order("maju-jaya", operation, &params, false).await;

        response.assert_status(403);
        assert_eq!(code(&response), "approval_required", "{operation}");
    }
    assert_eq!(
        held("maju-jaya", "sub-budi").await,
        (vec!["employee".to_owned()], Vec::<String>::new())
    );
}

#[laravel::test(app = create)]
async fn a_risky_operation_without_the_approval_claim_is_still_refused_403_approval_required_and_spends_nothing_else(
    app: Application,
) {
    let (world, _fake) = world(app).await;

    for (operation, params) in [
        ("employees.role.add", with("E-001", "role", "hr_officer")),
        (
            "employees.permission.grant",
            with("E-001", "permission", permission::EMPLOYEES_VIEW),
        ),
    ] {
        let response = world.order("maju-jaya", operation, &params, false).await;

        response.assert_status(403);
        assert_eq!(code(&response), "approval_required", "{operation}");
    }

    assert_eq!(
        held("maju-jaya", "sub-budi").await,
        (vec!["employee".to_owned()], Vec::<String>::new()),
        "the person is as they were"
    );
    assert!(
        trail("maju-jaya", "access.updated").await.is_empty(),
        "no entry of a change"
    );
    let calls = in_tenant("maju-jaya", async || {
        SupportCallLog::query()
            .order_by(SupportCallLog::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await;
    assert_eq!(calls.len(), 2, "each order was spent");
    for call in calls {
        assert_eq!(call.status, CallStatus::Refused);
        assert_eq!(call.http_status, Some(403));
    }
}

#[laravel::test(app = create)]
async fn role_add_and_permission_grant_with_an_approval_are_audited_with_approval_and_approver(app: Application) {
    let (world, _fake) = world(app).await;

    for (operation, params, approval) in [
        ("employees.role.add", with("E-001", "role", "hr_officer"), 91),
        (
            "employees.permission.grant",
            with("E-001", "permission", permission::EMPLOYEES_VIEW),
            92,
        ),
    ] {
        let mut claims = claims("maju-jaya", operation, &params);
        claims["approval"] = json!(approval);
        claims["approver"] = json!(APPROVER);

        world
            .order_with_claims("maju-jaya", operation, &params, &claims)
            .await
            .assert_ok();

        let entries = trail("maju-jaya", "access.updated").await;
        let entry = entries.last().expect("an entry for the operation");
        assert_marked(entry, operation, &claims);
        assert_eq!(entry.meta.0["support"]["approval"], json!(approval));
        assert_eq!(entry.meta.0["support"]["approver"], json!(APPROVER));
    }
    assert_eq!(trail("maju-jaya", "access.updated").await.len(), 2);
}

#[laravel::test(app = create)]
async fn operations_that_take_rights_away_run_with_no_approval_claim(app: Application) {
    let (world, _fake) = world(app).await;
    let _queued = queue::fake();
    set(
        "maju-jaya",
        "sub-budi",
        &["employee", "hr_officer"],
        &[permission::EMPLOYEES_VIEW],
    )
    .await;

    for (operation, params) in [
        ("employees.role.remove", with("E-001", "role", "hr_officer")),
        (
            "employees.permission.revoke",
            with("E-001", "permission", permission::EMPLOYEES_VIEW),
        ),
        ("employees.access.revoke", of_employee("E-001")),
    ] {
        let mut claims = claims("maju-jaya", operation, &params);
        claims["approval"] = Value::Null;
        claims["approver"] = Value::Null;

        let response = world.order_with_claims("maju-jaya", operation, &params, &claims).await;

        response.assert_ok();
        assert_eq!(code(&response), "", "{operation}");
    }
    let (roles, permissions) = held("maju-jaya", "sub-budi").await;
    assert_eq!(roles, ["employee"]);
    assert!(permissions.is_empty());
    let calls = in_tenant("maju-jaya", async || {
        SupportCallLog::query()
            .order_by(SupportCallLog::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await;
    assert_eq!(calls.len(), 3);
    for call in calls {
        assert_eq!((call.approval_id, call.approver_sub), (None, None));
    }
}

/// The operation reads the person as they are stored when its turn comes, so a save made in between
/// is kept and not written over.
#[laravel::test(app = create)]
async fn a_concurrent_ordinary_save_is_not_overwritten(app: Application) {
    let (world, _fake) = world(app).await;
    let budi = user("sub-budi").await;
    let sari = create!(User {
        sub: "sub-sari",
        name: "Sari",
        email: "sari@example.test",
    })
    .await
    .unwrap();
    in_tenant("maju-jaya", async || {
        let tenant = tenant_of("maju-jaya").await;
        let changed = manage_permissions::update(
            &ports(),
            &tenant,
            &sari,
            true,
            budi.id,
            vec!["employee".to_owned(), "hr_officer".to_owned()],
            vec![permission::LEAVE_MANAGE.to_owned()],
        )
        .await
        .unwrap();
        assert_eq!(changed, Ok(true));
    })
    .await;

    world
        .order(
            "maju-jaya",
            "employees.permission.grant",
            &with("E-001", "permission", permission::EMPLOYEES_VIEW),
            true,
        )
        .await
        .assert_ok();

    let (roles, permissions) = held("maju-jaya", "sub-budi").await;
    assert_eq!(roles, ["employee", "hr_officer"], "the ordinary save stays");
    assert_eq!(permissions, [permission::EMPLOYEES_VIEW, permission::LEAVE_MANAGE]);
}
