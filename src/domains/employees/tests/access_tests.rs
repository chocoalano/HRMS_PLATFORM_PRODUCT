//! Login access for employees, asked of the platform's app-access API.

use crate::testing::fixtures as common;

use std::sync::{Arc, Mutex};

use crate::domains::employees::AccessStatus;
use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::RevokeAccess;
use crate::domains::employees::records::Employee;
use crate::domains::employees::records::EmployeeAccess;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::Tenant;
use common::{create, platform, sign_in, tenant_id};
use laravel::http::client::{self, HttpFake, Request};
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

const VIEW: &str = permission::EMPLOYEES_VIEW;
const INVITE: &str = permission::EMPLOYEES_INVITE;
const UPDATE: &str = permission::EMPLOYEES_UPDATE;
const DELETE: &str = permission::EMPLOYEES_DELETE;
const SLUG: &str = "maju-jaya";

#[derive(Debug, Clone)]
struct Call {
    url: String,
    authorization: String,
    correlation_id: Option<String>,
    idempotency_key: Option<String>,
    body: Value,
}

/// The platform's app-access API, answering `invited` to everyone unless told otherwise.
#[derive(Clone, Default)]
struct Api {
    grants: Arc<Mutex<Vec<Call>>>,
    revocations: Arc<Mutex<Vec<Call>>>,
    refusal: Arc<Mutex<Option<(u16, &'static str)>>>,
    /// Grant requests answered before the rest are turned away with `429`.
    grants_allowed: Arc<Mutex<Option<usize>>>,
}

impl Api {
    fn serve(&self, platform: &FakePlatform) -> HttpFake {
        let (grants, revocations) = (self.clone(), self.clone());

        platform
            .serve()
            .with("api/tenants/*/app-access/revocations", move |request: &Request| {
                record(&revocations.revocations, request);
                revocations.answer(json!({ "revoked": true }))
            })
            .with("api/tenants/*/app-access", move |request: &Request| {
                record(&grants.grants, request);
                let allowed = *grants.grants_allowed.lock().unwrap();
                if allowed.is_some_and(|allowed| grants.grants().len() > allowed) {
                    return client::response()
                        .status(429)
                        .json(json!({ "error": "too_many_requests", "message": "Terlalu sering." }));
                }
                let results: Vec<Value> = request.data()["people"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|person| {
                        let email = person["email"].as_str().unwrap();
                        match email.split('@').next().unwrap() {
                            "refused" => json!({ "email": email, "status": "refused", "message": "Ditangguhkan." }),
                            "limited" => json!({ "email": email, "status": "limited", "message": "Batas harian." }),
                            _ => json!({ "email": email, "status": "invited" }),
                        }
                    })
                    .collect();
                grants.answer(json!({ "results": results }))
            })
    }

    fn refuse(&self, status: u16, code: &'static str) {
        *self.refusal.lock().unwrap() = Some((status, code));
    }

    fn accept(&self) {
        *self.refusal.lock().unwrap() = None;
    }

    fn answer(&self, body: Value) -> client::FakeResponse {
        match *self.refusal.lock().unwrap() {
            Some((status, code)) => client::response()
                .status(status)
                .json(json!({ "error": code, "message": "Ditolak platform." })),
            None => client::response().json(body),
        }
    }

    fn grants(&self) -> Vec<Call> {
        self.grants.lock().unwrap().clone()
    }

    fn revocations(&self) -> Vec<Call> {
        self.revocations.lock().unwrap().clone()
    }

    /// The emails of every grant request, in order.
    fn invited(&self) -> Vec<String> {
        self.grants()
            .iter()
            .flat_map(|call| call.body["people"].as_array().unwrap().clone())
            .map(|person| person["email"].as_str().unwrap().to_owned())
            .collect()
    }
}

fn record(calls: &Arc<Mutex<Vec<Call>>>, request: &Request) {
    calls.lock().unwrap().push(Call {
        url: request.url().to_string(),
        authorization: request.header("authorization").unwrap_or_default().to_owned(),
        correlation_id: request.header("x-correlation-id").map(str::to_owned),
        idempotency_key: request.header("idempotency-key").map(str::to_owned),
        body: request.data().clone(),
    });
}

/// Sari, working in Maju Jaya with exactly these permissions.
async fn hr(app: &Application, platform: &FakePlatform, permissions: &[&str]) -> TestResponse {
    let cookies = sign_in(app, platform, "sub-sari").await;
    app.post("/workspace")
        .with_cookies_from(&cookies)
        .form([("tenant", tenant_id(SLUG))])
        .await
        .assert_redirect();
    app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
    grant(permissions).await;

    cookies
}

/// The same for someone the platform lists in Maju Jaya alone.
async fn hr_single(app: &Application, platform: &FakePlatform, permissions: &[&str]) -> TestResponse {
    let cookies = sign_in(app, platform, "sub-sari").await;
    app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
    grant(permissions).await;

    cookies
}

async fn grant(permissions: &[&str]) {
    common::in_tenant(SLUG, async || {
        let user = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
        access::sync_access(&user, &tenant().await, &[], &permissions)
            .await
            .unwrap();
    })
    .await;
}

async fn tenant() -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id(SLUG)),
        create!(Tenant { name: SLUG, .. }),
    )
    .await
    .unwrap()
}

async fn employee(number: &str, email: Option<&str>) -> Employee {
    employee_with(number, email, EmployeeStatus::Active).await
}

async fn employee_with(number: &str, email: Option<&str>, status: EmployeeStatus) -> Employee {
    common::in_tenant(SLUG, async || {
        create!(Employee {
            tenant_id: tenant().await.id,
            employee_number: number,
            full_name: format!("Karyawan {number}"),
            email: email.map(str::to_owned),
            status: status,
        })
        .await
        .unwrap()
    })
    .await
}

async fn access_of(employee: &Employee) -> Option<(AccessStatus, Option<String>)> {
    common::in_tenant(SLUG, async || {
        EmployeeAccess::first_where(EmployeeAccess::employee_id.eq(employee.id))
            .await
            .unwrap()
            .map(|row| (row.status, row.message))
    })
    .await
}

async fn status_of(employee: &Employee) -> Option<AccessStatus> {
    access_of(employee).await.map(|(status, _)| status)
}

async fn mark(employee: &Employee, status: AccessStatus) {
    common::in_tenant(SLUG, async || {
        create!(EmployeeAccess {
            tenant_id: employee.tenant_id,
            employee_id: employee.id,
            email: employee.email.clone().unwrap_or_default(),
            status: status,
        })
        .await
        .unwrap();
    })
    .await
}

fn invite(app: &Application, cookies: &TestResponse, ids: &[u64]) -> TestRequest {
    app.post("/employee-access")
        .with_cookies_from(cookies)
        .from("/employees")
        .json(json!({ "tenant": tenant_id(SLUG), "employees": ids }))
}

fn invite_all(app: &Application, cookies: &TestResponse) -> TestRequest {
    app.post("/employee-access")
        .with_cookies_from(cookies)
        .from("/employees")
        .json(json!({ "tenant": tenant_id(SLUG), "all": true }))
}

fn revoke(app: &Application, cookies: &TestResponse, employee: &Employee) -> TestRequest {
    app.delete(format!("/employees/{}/access", employee.id))
        .with_cookies_from(cookies)
        .from("/employees")
        .json(json!({ "tenant": tenant_id(SLUG) }))
}

fn change(app: &Application, cookies: &TestResponse, employee: &Employee, email: &str, status: &str) -> TestRequest {
    app.put(format!("/employees/{}", employee.id))
        .with_cookies_from(cookies)
        .from(&format!("/employees/{}", employee.id))
        .form([
            ("tenant", tenant_id(SLUG)),
            ("employee_number", &employee.employee_number),
            ("full_name", &employee.full_name),
            ("email", email),
            ("status", status),
            ("reason", "Perbaikan data"),
        ])
}

/// What the list says about each employee, by number: access state and email problem.
async fn listed(app: &Application, cookies: &TestResponse) -> Vec<(String, String, Value)> {
    let response = app.get("/employees").with_cookies_from(cookies).await;
    response.assert_ok();
    let mut seen = Vec::new();
    response
        .assert_inertia()
        .satisfies("employees.data", |rows: Vec<Value>| {
            seen = rows
                .iter()
                .map(|row| {
                    (
                        row["employee_number"].as_str().unwrap().to_owned(),
                        row["access"]["state"].as_str().unwrap().to_owned(),
                        row["email_problem"].clone(),
                    )
                })
                .collect();
            true
        });

    seen
}

#[laravel::test(app = create)]
async fn inviting_asks_the_platform_as_the_person_and_as_the_client(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[VIEW, INVITE]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;
    let budi = employee("K-2", Some("budi.k@example.test")).await;
    employee("K-3", Some("cici@example.test")).await;

    invite(&app, &cookies, &[ani.id, budi.id]).await.assert_redirect();

    let calls = api.grants();
    assert_eq!(calls.len(), 1);
    assert!(
        calls[0]
            .url
            .ends_with(&format!("/api/tenants/{}/app-access", tenant_id(SLUG)))
    );
    assert!(calls[0].authorization.starts_with("Basic "));
    assert!(calls[0].body["actor_token"].as_str().unwrap().starts_with("access-"));
    assert_eq!(
        calls[0].body["people"],
        json!([
            { "email": "ani@example.test", "name": "Karyawan K-1" },
            { "email": "budi.k@example.test", "name": "Karyawan K-2" },
        ])
    );
    assert_eq!(status_of(&ani).await, Some(AccessStatus::Invited));
    assert_eq!(
        listed(&app, &cookies).await,
        [
            ("K-1".to_owned(), "invited".to_owned(), Value::Null),
            ("K-2".to_owned(), "invited".to_owned(), Value::Null),
            ("K-3".to_owned(), "none".to_owned(), Value::Null),
        ]
    );
}

#[laravel::test(app = create)]
async fn whoever_the_platform_turns_down_is_marked_failed_with_the_reason(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[VIEW, INVITE]).await;
    let refused = employee("K-1", Some("refused@example.test")).await;
    let limited = employee("K-2", Some("limited@example.test")).await;

    invite(&app, &cookies, &[refused.id, limited.id])
        .await
        .assert_redirect();

    assert_eq!(
        access_of(&refused).await,
        Some((AccessStatus::Failed, Some("Ditangguhkan.".to_owned())))
    );
    assert_eq!(
        access_of(&limited).await,
        Some((AccessStatus::Failed, Some("Batas harian.".to_owned())))
    );
}

#[laravel::test(app = create)]
async fn inviting_needs_its_own_permission(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    // Sari administers HRMS; Budi is a plain user of it.
    let cookies = sign_in(&app, &platform, "sub-budi").await;
    app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
    let ani = employee("K-1", Some("ani@example.test")).await;

    invite(&app, &cookies, &[ani.id]).await.assert_forbidden();

    assert_eq!(api.grants().len(), 0);
}

#[laravel::test(app = create)]
async fn an_administrator_of_the_application_may_invite_without_being_granted_it(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;

    invite(&app, &cookies, &[ani.id]).await.assert_redirect();

    assert_eq!(api.invited(), ["ani@example.test"]);
}

#[laravel::test(app = create)]
async fn nobody_who_left_lacks_an_email_or_shares_one_is_sent(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[VIEW, INVITE]).await;
    let left = employee_with("K-1", Some("left@example.test"), EmployeeStatus::Terminated).await;
    let without = employee("K-2", None).await;
    let twin = employee("K-3", Some("twin@example.test")).await;
    let other = employee("K-4", Some("twin@example.test")).await;

    invite(&app, &cookies, &[left.id, without.id, twin.id, other.id])
        .await
        .assert_redirect();

    assert_eq!(api.grants().len(), 0);
    let problems: Vec<Value> = listed(&app, &cookies).await.into_iter().map(|row| row.2).collect();
    assert_eq!(
        problems,
        [Value::Null, json!("missing"), json!("duplicate"), json!("duplicate")]
    );
}

#[laravel::test(app = create)]
async fn inviting_everyone_left_skips_those_already_asked_for_and_retries_failures(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[INVITE]).await;
    employee("K-1", Some("new@example.test")).await;
    let failed = employee("K-2", Some("again@example.test")).await;
    mark(&failed, AccessStatus::Failed).await;
    let invited = employee("K-3", Some("invited@example.test")).await;
    mark(&invited, AccessStatus::Invited).await;
    let revoked = employee("K-4", Some("revoked@example.test")).await;
    mark(&revoked, AccessStatus::Revoked).await;
    employee_with("K-5", Some("gone@example.test"), EmployeeStatus::Terminated).await;

    invite_all(&app, &cookies).await.assert_redirect();

    assert_eq!(api.invited(), ["new@example.test", "again@example.test"]);
    assert_eq!(status_of(&failed).await, Some(AccessStatus::Invited));
}

#[laravel::test(app = create)]
async fn a_large_selection_goes_a_hundred_at_a_time(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[INVITE]).await;
    for number in 0..101 {
        employee(&format!("K-{number:03}"), Some(&format!("k{number}@example.test"))).await;
    }

    invite_all(&app, &cookies).await.assert_redirect();

    let sizes: Vec<usize> = api
        .grants()
        .iter()
        .map(|call| call.body["people"].as_array().unwrap().len())
        .collect();
    assert_eq!(sizes, [100, 1]);
}

#[laravel::test(app = create)]
async fn a_tenant_that_has_not_switched_it_on_is_told_how_and_nothing_is_recorded(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[INVITE]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;
    api.refuse(403, "not_enabled");

    invite(&app, &cookies, &[ani.id]).await.assert_invalid(&["access"]);

    assert_eq!(status_of(&ani).await, None);
}

#[laravel::test(app = create)]
async fn a_request_that_does_not_get_through_leaves_them_marked_failed(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[INVITE]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;
    api.refuse(502, "bad_gateway");

    invite(&app, &cookies, &[ani.id]).await.assert_invalid(&["access"]);

    assert_eq!(status_of(&ani).await, Some(AccessStatus::Failed));
}

#[laravel::test(app = create)]
async fn a_linked_employee_reads_as_active(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[VIEW]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;
    mark(&ani, AccessStatus::Invited).await;
    link_to_sari(&ani).await;

    assert_eq!(listed(&app, &cookies).await[0].1, "active");
}

async fn link_to_sari_record(employee: &Employee) {
    common::in_tenant(SLUG, async || {
        let user = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        let mut employee = employee.clone();
        update!(employee { user_id: Some(user.id) }).await.unwrap();
    })
    .await
}

async fn link_to_sari(employee: &Employee) {
    common::in_tenant(SLUG, async || {
        let user = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        let mut employee = employee.clone();
        assert!(common::linking::link(&mut employee, &user).await.unwrap());
    })
    .await
}

#[laravel::test(app = create)]
async fn marking_someone_as_left_revokes_their_access(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[UPDATE]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;
    mark(&ani, AccessStatus::Invited).await;

    change(&app, &cookies, &ani, "ani@example.test", "terminated")
        .await
        .assert_redirect();

    let calls = api.revocations();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].body,
        json!({ "email": "ani@example.test", "actor": "sub-sari" })
    );
    assert_eq!(status_of(&ani).await, Some(AccessStatus::Revoked));
}

#[laravel::test(app = create)]
async fn deleting_a_linked_employee_revokes_by_the_account(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[DELETE]).await;
    // Access given in the console, so HRMS has no row for it.
    let ani = employee("K-1", Some("ani@example.test")).await;
    link_to_sari(&ani).await;

    app.delete(format!("/employees/{}", ani.id))
        .with_cookies_from(&cookies)
        .json(json!({ "tenant": tenant_id(SLUG), "reason": "Data ganda" }))
        .await
        .assert_redirect();

    let bodies: Vec<Value> = api.revocations().into_iter().map(|call| call.body).collect();
    assert_eq!(
        bodies,
        [
            json!({ "sub": "sub-sari", "actor": "sub-sari" }),
            json!({ "email": "ani@example.test", "actor": "sub-sari" }),
        ]
    );
    assert_eq!(status_of(&ani).await, Some(AccessStatus::Revoked));
}

#[laravel::test(app = create)]
async fn an_address_handed_to_someone_still_here_is_not_revoked(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[UPDATE]).await;
    let old = employee("K-1", Some("desk@example.test")).await;
    employee("K-2", Some("desk@example.test")).await;

    change(&app, &cookies, &old, "desk@example.test", "terminated")
        .await
        .assert_redirect();

    assert_eq!(api.revocations().len(), 0);
}

#[laravel::test(app = create)]
async fn access_can_be_revoked_by_hand(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[INVITE]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;
    mark(&ani, AccessStatus::Invited).await;

    revoke(&app, &cookies, &ani).await.assert_redirect();

    assert_eq!(api.revocations().len(), 1);
    assert_eq!(status_of(&ani).await, Some(AccessStatus::Revoked));
}

#[laravel::test(app = create)]
async fn an_owner_or_admin_has_to_be_removed_in_the_console(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[INVITE]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;
    mark(&ani, AccessStatus::Invited).await;
    api.refuse(422, "protected");

    revoke(&app, &cookies, &ani).await.assert_redirect();

    let (status, message) = access_of(&ani).await.unwrap();
    assert_eq!(status, AccessStatus::RevokeFailed);
    assert!(message.unwrap().contains("console"));
}

#[laravel::test(app = create)]
async fn a_revocation_that_does_not_get_through_stays_pending_to_be_retried(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[INVITE]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;
    mark(&ani, AccessStatus::Invited).await;
    let queued = queue::fake();
    revoke(&app, &cookies, &ani).await.assert_redirect();
    queued.assert_pushed::<RevokeAccess>();
    assert_eq!(status_of(&ani).await, Some(AccessStatus::Revoking));
    api.refuse(503, "unavailable");

    let job = RevokeAccess {
        tenant_id: ani.tenant_id,
        employee_id: ani.id,
        sub: None,
        email: Some("ani@example.test".to_owned()),
        actor: "sub-sari".to_owned(),
        tracked: true,
        tenant_public_id: None,
        correlation_id: None,
        idempotency_key: None,
    };
    assert!(job.clone().handle().await.is_err());
    assert_eq!(status_of(&ani).await, Some(AccessStatus::Revoking));

    // Out of tries: someone has to press the button again.
    job.failed(&laravel::abort_with(503, "down")).await.unwrap();
    assert_eq!(status_of(&ani).await, Some(AccessStatus::RevokeFailed));
}

#[laravel::test(app = create)]
async fn a_revocation_overtaken_by_a_new_invitation_does_nothing(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    hr(&app, &platform, &[INVITE]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;
    mark(&ani, AccessStatus::Invited).await;

    RevokeAccess {
        tenant_id: ani.tenant_id,
        employee_id: ani.id,
        sub: None,
        email: Some("ani@example.test".to_owned()),
        actor: "sub-sari".to_owned(),
        tracked: true,
        tenant_public_id: None,
        correlation_id: None,
        idempotency_key: None,
    }
    .handle()
    .await
    .unwrap();

    assert_eq!(api.revocations().len(), 0);
    assert_eq!(status_of(&ani).await, Some(AccessStatus::Invited));
}

#[laravel::test(app = create)]
async fn changing_the_email_before_they_join_withdraws_the_old_invitation(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[UPDATE]).await;
    let ani = employee("K-1", Some("typo@example.test")).await;
    mark(&ani, AccessStatus::Invited).await;

    change(&app, &cookies, &ani, "ani@example.test", "active")
        .await
        .assert_redirect();

    assert_eq!(api.revocations()[0].body["email"], "typo@example.test");
    assert_eq!(status_of(&ani).await, None);
}

#[laravel::test(app = create)]
async fn every_employee_needs_an_email_of_their_own(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let cookies = hr(&app, &platform, &[UPDATE]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;
    let budi = employee("K-2", Some("budi.k@example.test")).await;
    employee_with("K-3", Some("left@example.test"), EmployeeStatus::Terminated).await;

    change(&app, &cookies, &ani, "", "active")
        .await
        .assert_redirect_back_with_errors(&["email"]);
    change(&app, &cookies, &budi, "ANI@example.test", "active")
        .await
        .assert_redirect_back_with_errors(&["email"]);
    change(&app, &cookies, &budi, "left@example.test", "active")
        .await
        .assert_redirect_back_without_errors();
}

// --- Revocations that must not be lost ---

/// The employee's status as the database holds it.
async fn employment(employee: &Employee) -> (EmployeeStatus, bool) {
    common::in_tenant(SLUG, async || {
        let saved = Employee::find_or_fail(employee.id).await.unwrap();
        (saved.status, saved.deleted_at.is_some())
    })
    .await
}

fn remove(app: &Application, cookies: &TestResponse, employee: &Employee) -> TestRequest {
    app.delete(format!("/employees/{}", employee.id))
        .with_cookies_from(cookies)
        .from("/employees")
        .json(json!({ "tenant": tenant_id(SLUG), "reason": "Data ganda" }))
}

#[laravel::test(app = create)]
async fn a_change_that_cannot_record_the_revocation_is_not_made(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[UPDATE, DELETE]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;
    let budi = employee("K-2", Some("budi.k@example.test")).await;
    common::break_access(SLUG, true);

    change(&app, &cookies, &ani, "ani@example.test", "terminated")
        .await
        .assert_status(500);
    remove(&app, &cookies, &budi).await.assert_status(500);

    common::break_access(SLUG, false);
    assert_eq!(employment(&ani).await, (EmployeeStatus::Active, false));
    assert_eq!(employment(&budi).await, (EmployeeStatus::Active, false));
}

#[laravel::test(app = create)]
async fn a_revocation_that_cannot_be_sent_is_kept_and_offered_again(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[UPDATE]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;
    api.refuse(503, "unavailable");

    // The queue runs jobs at once here, so the failing job is a failing dispatch.
    change(&app, &cookies, &ani, "ani@example.test", "terminated")
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(status_of(&ani).await, Some(AccessStatus::RevokeFailed));
}

#[laravel::test(app = create)]
async fn a_deleted_employee_with_access_left_is_listed_until_it_is_taken_away(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[VIEW, DELETE, INVITE]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;
    link_to_sari_record(&ani).await;
    api.refuse(503, "unavailable");
    remove(&app, &cookies, &ani).await.assert_redirect();

    let unrevoked = async || {
        let response = app.get("/employees").with_cookies_from(&cookies).await;
        let mut emails = Vec::new();
        response.assert_inertia().satisfies("unrevoked", |rows: Vec<Value>| {
            emails = rows
                .iter()
                .map(|row| row["email"].as_str().unwrap().to_owned())
                .collect();
            true
        });
        emails
    };
    assert_eq!(unrevoked().await, ["ani@example.test"]);

    api.accept();
    let before = api.revocations().len();
    app.post("/employee-revocations")
        .with_cookies_from(&cookies)
        .from("/employees")
        .json(json!({ "tenant": tenant_id(SLUG) }))
        .await
        .assert_redirect();

    let again: Vec<Value> = api.revocations()[before..]
        .iter()
        .map(|call| call.body.clone())
        .collect();
    assert_eq!(
        again,
        [
            json!({ "sub": "sub-sari", "actor": "sub-sari" }),
            json!({ "email": "ani@example.test", "actor": "sub-sari" }),
        ]
    );
    assert_eq!(status_of(&ani).await, Some(AccessStatus::Revoked));
    assert!(unrevoked().await.is_empty());
}

#[laravel::test(app = create)]
async fn a_withdrawn_invitation_that_cannot_be_sent_is_kept(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[UPDATE]).await;
    let ani = employee("K-1", Some("typo@example.test")).await;
    mark(&ani, AccessStatus::Invited).await;
    api.refuse(503, "unavailable");

    change(&app, &cookies, &ani, "ani@example.test", "active")
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(status_of(&ani).await, Some(AccessStatus::RevokeFailed));
    assert_eq!(api.revocations()[0].body["email"], "typo@example.test");

    // Once it goes through, the employee reads as never asked for again.
    api.accept();
    let cookies = hr(&app, &platform, &[INVITE]).await;
    revoke(&app, &cookies, &ani).await.assert_redirect();
    assert_eq!(status_of(&ani).await, None);
}

// --- Asking again ---

#[laravel::test(app = create)]
async fn a_failed_attempt_to_invite_again_does_not_undo_what_was_known(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[INVITE]).await;
    let waiting = employee("K-1", Some("ani@example.test")).await;
    mark(&waiting, AccessStatus::Invited).await;
    let revoked = employee("K-2", Some("budi.k@example.test")).await;
    mark(&revoked, AccessStatus::Revoked).await;
    let limited = employee("K-3", Some("limited@example.test")).await;
    mark(&limited, AccessStatus::Invited).await;

    invite(&app, &cookies, &[limited.id]).await.assert_redirect();
    api.refuse(502, "bad_gateway");
    invite(&app, &cookies, &[waiting.id, revoked.id])
        .await
        .assert_invalid(&["access"]);

    assert_eq!(
        access_of(&limited).await,
        Some((AccessStatus::Invited, Some("Batas harian.".to_owned())))
    );
    assert_eq!(status_of(&waiting).await, Some(AccessStatus::Invited));
    assert!(access_of(&waiting).await.unwrap().1.is_some());
    assert_eq!(status_of(&revoked).await, Some(AccessStatus::Revoked));
}

#[laravel::test(app = create)]
async fn a_bulk_invitation_that_stops_half_way_says_what_was_sent(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[INVITE]).await;
    for number in 0..101 {
        employee(&format!("K-{number:03}"), Some(&format!("k{number}@example.test"))).await;
    }
    *api.grants_allowed.lock().unwrap() = Some(1);

    invite_all(&app, &cookies)
        .await
        .assert_invalid_messages(&[("access", "Terlalu sering. Sebelum itu: 100 undangan dikirim.")]);
}

// --- Who may invite ---

#[laravel::test(app = create)]
async fn someone_the_platform_counts_as_an_employee_cannot_invite_whatever_they_hold(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let mut as_employee = common::sso_tenant(SLUG, "admin");
    as_employee.role = "employee".to_owned();
    platform.grant("sub-sari", vec![as_employee]);
    let _fake = api.serve(&platform);
    let cookies = hr_single(&app, &platform, &[VIEW, INVITE]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;

    invite(&app, &cookies, &[ani.id]).await.assert_forbidden();
    app.get("/employees")
        .with_cookies_from(&cookies)
        .await
        .assert_inertia()
        .equals("can.invite", false)
        .satisfies("auth.can", |can: Value| can["employees.invite"] == false);
}

// --- A person who came back ---

#[laravel::test(app = create)]
async fn removing_a_rehired_persons_old_record_leaves_their_login(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[DELETE, INVITE]).await;
    let old = employee_with("K-1", Some("sari@example.test"), EmployeeStatus::Terminated).await;
    link_to_sari_record(&old).await;
    employee("K-2", Some("sari@example.test")).await;

    revoke(&app, &cookies, &old).await.assert_invalid(&["access"]);
    remove(&app, &cookies, &old).await.assert_redirect();

    assert_eq!(api.revocations().len(), 0);
    assert_eq!(status_of(&old).await, None);
}

#[laravel::test(app = create)]
async fn a_handed_over_address_does_not_keep_the_old_holders_account_in(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[DELETE]).await;
    let old = employee("K-1", Some("desk@example.test")).await;
    link_to_sari_record(&old).await;
    employee("K-2", Some("desk@example.test")).await;

    remove(&app, &cookies, &old).await.assert_redirect();

    let bodies: Vec<Value> = api.revocations().into_iter().map(|call| call.body).collect();
    assert_eq!(bodies, [json!({ "sub": "sub-sari", "actor": "sub-sari" })]);
}

/// What the trail of the tenant says about logins: the action and the employee's number.
async fn access_trail() -> Vec<(String, Option<String>)> {
    common::audit_trails()
        .await
        .into_iter()
        .filter(|entry| entry.action.starts_with("employee.access_"))
        .map(|entry| (entry.action, entry.subject))
        .collect()
}

fn trail(action: &str, number: &str) -> (String, Option<String>) {
    (format!("employee.access_{action}"), Some(number.to_owned()))
}

#[laravel::test(app = create)]
async fn an_invitation_that_goes_out_is_kept_in_the_trail(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[INVITE]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;
    let other = employee("K-2", Some("refused@example.test")).await;

    invite(&app, &cookies, &[ani.id, other.id]).await.assert_redirect();

    assert_eq!(access_trail().await, [trail("invited", "K-1")]);
}

#[laravel::test(app = create)]
async fn taking_access_away_by_hand_is_kept_in_the_trail(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[INVITE]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;
    mark(&ani, AccessStatus::Invited).await;

    revoke(&app, &cookies, &ani).await.assert_redirect();

    assert_eq!(access_trail().await, [trail("revocation_requested", "K-1")]);
}

/// A job runs long after its request, so it says itself whose it is and which intent it carries.
#[laravel::test(app = create)]
async fn a_queued_revocation_names_its_tenant_its_request_and_its_intent(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    let cookies = hr(&app, &platform, &[INVITE]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;
    mark(&ani, AccessStatus::Invited).await;
    let queued = queue::fake();

    revoke(&app, &cookies, &ani)
        .header("x-correlation-id", "req-77")
        .await
        .assert_redirect();

    let carried: Arc<Mutex<Option<RevokeAccess>>> = Arc::default();
    let seen = carried.clone();
    queued.assert_pushed_where::<RevokeAccess>(move |job| {
        *seen.lock().unwrap() = Some((**job).clone());
        true
    });
    let job = carried.lock().unwrap().clone().expect("the job");
    assert_eq!(job.tenant_public_id.as_deref(), Some(tenant_id(SLUG)));
    assert_eq!(job.correlation_id.as_deref(), Some("req-77"));
    let key = job.idempotency_key.clone().expect("a key");

    // A retry sends the same key, so the platform can tell it is the same intent.
    api.refuse(503, "unavailable");
    assert!(job.clone().handle().await.is_err());
    api.accept();
    job.handle().await.unwrap();

    let calls = api.revocations();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].correlation_id.as_deref(), Some("req-77"));
    assert_eq!(calls[0].idempotency_key, calls[1].idempotency_key);
    assert!(
        calls[0]
            .idempotency_key
            .as_deref()
            .is_some_and(|sent| sent.starts_with(&key))
    );
    assert_eq!(status_of(&ani).await, Some(AccessStatus::Revoked));
}

/// Jobs queued before these fields were added are still in the table after a deploy.
#[laravel::test(app = create)]
async fn a_revocation_queued_without_them_still_runs(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    hr(&app, &platform, &[INVITE]).await;
    let ani = employee("K-1", Some("ani@example.test")).await;
    mark(&ani, AccessStatus::Revoking).await;

    let queued: RevokeAccess = serde_json::from_value(json!({
        "tenant_id": ani.tenant_id,
        "employee_id": ani.id,
        "sub": null,
        "email": "ani@example.test",
        "actor": "sub-sari",
        "tracked": true,
    }))
    .unwrap();
    queued.handle().await.unwrap();

    assert_eq!(api.revocations().len(), 1);
    assert_eq!(status_of(&ani).await, Some(AccessStatus::Revoked));
}

/// Two tenants number their own rows, so the same ids exist in both. The job's tenant decides.
#[laravel::test(app = create)]
async fn a_revocation_changes_only_the_tenant_it_names(app: Application) {
    let (platform, api) = (platform(), Api::default());
    let _fake = api.serve(&platform);
    hr(&app, &platform, &[INVITE]).await;
    let other = Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id("sentosa")),
        create!(Tenant { name: "sentosa", .. }),
    )
    .await
    .unwrap();
    let ani = employee("K-1", Some("ani@example.test")).await;
    mark(&ani, AccessStatus::Revoking).await;
    let theirs = common::in_tenant("sentosa", async || {
        let row = create!(Employee {
            tenant_id: other.id,
            employee_number: "K-1",
            full_name: "Ani di Sentosa",
            email: "ani@example.test",
        })
        .await
        .unwrap();
        create!(EmployeeAccess {
            tenant_id: other.id,
            employee_id: row.id,
            email: "ani@example.test",
            status: AccessStatus::Revoking,
        })
        .await
        .unwrap()
    })
    .await;

    RevokeAccess::new(
        &tenant().await,
        ani.id,
        None,
        Some("ani@example.test".to_owned()),
        "sub-sari",
        true,
    )
    .handle()
    .await
    .unwrap();

    assert_eq!(status_of(&ani).await, Some(AccessStatus::Revoked));
    let untouched = common::in_tenant("sentosa", async || {
        EmployeeAccess::find_or_fail(theirs.id).await.unwrap()
    })
    .await;
    assert_eq!(untouched.status, AccessStatus::Revoking);
    let calls = api.revocations();
    assert_eq!(calls.len(), 1);
    assert!(calls[0].url.contains(tenant_id(SLUG)));
}
