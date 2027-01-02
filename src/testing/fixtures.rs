#![allow(dead_code)]

use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::http::client::{self, HttpFake, Request};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;
use sso_sas::testing::FakePlatform;

use crate::shared::auth::User;
use crate::shared::auth::access;
use crate::shared::tenancy::Tenant;

pub fn configure(platform: &FakePlatform) -> ApplicationBuilder {
    let tenants = ["maju-jaya", "sentosa", "kencana"].map(tenant_id);

    crate::testing::configure_with_tenants(&tenants).with_envs(platform.env())
}

/// Runs `work` with a test tenant's database as the default, for tests that set up or look at its
/// rows. Requests the test sends start on the central database whatever this says.
pub async fn in_tenant<T>(slug: &str, work: impl AsyncFnOnce() -> T) -> T {
    let context = crate::shared::tenancy::TenantContext::of(tenant_id(slug)).expect("a test tenant");
    let lease = crate::shared::tenancy::connection(&context).expect("its database is configured");

    laravel::db::using_connection(
        lease.name().to_owned(),
        Box::pin(under_its_zone(Some(tenant_id(slug)), work)),
    )
    .await
}

/// Runs `work` as `tenancy::run` does: by the time zone the tenant chose, or the product's.
async fn under_its_zone<T>(sso_tenant_id: Option<&str>, work: impl AsyncFnOnce() -> T) -> T {
    use crate::shared::tenancy::{TenantScope, zone};

    let found = match sso_tenant_id {
        Some(id) => Tenant::first_where(Tenant::sso_tenant_id.eq(id)).await.ok().flatten(),
        None => None,
    };
    let chosen = match found {
        Some(tenant) => zone::current(TenantScope::of(&tenant))
            .await
            .unwrap_or_else(|_| zone::TenantZone::standard()),
        None => zone::TenantZone::standard(),
    };

    zone::within(chosen, work()).await
}

/// Runs `work` in the database of the tenant with this local id, where its rows live.
pub async fn in_tenant_of<T>(tenant_id: u64, work: impl AsyncFnOnce() -> T) -> T {
    let tenant = crate::shared::tenancy::Tenant::find_or_fail(tenant_id)
        .await
        .expect("a local tenant");
    let context = crate::shared::tenancy::TenantContext::of(&tenant.sso_tenant_id).expect("a platform tenant");
    let lease = crate::shared::tenancy::connection(&context).expect("its database is configured");

    let sso_tenant_id = tenant.sso_tenant_id.clone();

    laravel::db::using_connection(
        lease.name().to_owned(),
        Box::pin(under_its_zone(Some(&sso_tenant_id), work)),
    )
    .await
}

/// What `query` finds in each test tenant's database in turn, as one list, so that "nothing was
/// written" and "this many were written" speak of every tenant, not only the one in use.
pub async fn across_tenants<T>(query: impl AsyncFn() -> Vec<T>) -> Vec<T> {
    let mut rows = Vec::new();
    for slug in ["maju-jaya", "sentosa", "kencana"] {
        rows.extend(in_tenant(slug, async || query().await).await);
    }

    rows
}

/// The audit trail of every test tenant.
pub async fn audit_trails() -> Vec<crate::shared::audit::AuditEvent> {
    across_tenants(async || crate::shared::audit::AuditEvent::query().get().await.unwrap()).await
}

/// The application every test starts from. A test serves its own `FakePlatform` inside it.
pub fn create() -> Application {
    configure(&FakePlatform::new()).create()
}

/// An application whose `APP_NAME` is not the tests' usual one, for text that has to name the product as
/// configured.
pub fn renamed() -> Application {
    configure(&FakePlatform::new()).with_env("APP_NAME", "Acme").create()
}

/// Two people at the platform: Sari in two tenants, Budi in one.
pub fn platform() -> FakePlatform {
    let platform = FakePlatform::new();
    platform
        .person("sub-sari", "Sari Wijaya", "sari@example.test")
        .grant(
            "sub-sari",
            vec![sso_tenant("maju-jaya", "admin"), sso_tenant("sentosa", "user")],
        )
        .person("sub-budi", "Budi Santoso", "budi@example.test")
        .grant("sub-budi", vec![sso_tenant("maju-jaya", "user")]);

    platform
}

/// The access token another system calls with in the API tests.
pub const TOKEN: &str = "an-access-token";

/// The platform, answering userinfo for `TOKEN` alone: the person `sub`, in Maju Jaya.
pub fn bearer(sub: &str) -> HttpFake {
    let claims = json!({
        "sub": sub,
        "aud": FakePlatform::CLIENT_ID,
        "name": "Ayu Lestari",
        "email": "ayu@example.test",
        "email_verified": true,
        "tenants": vec![sso_tenant("maju-jaya", "user")],
    });

    client::fake().with("sso.example.test/api/oauth/userinfo", move |request: &Request| {
        if request.has_header("authorization", &format!("Bearer {TOKEN}")) {
            client::response().json(claims.clone())
        } else {
            client::response().status(401).json(json!({ "error": "invalid_token" }))
        }
    })
}

/// The token `bearers` takes for an account.
pub fn token_of(sub: &str) -> String {
    format!("token-of-{sub}")
}

/// The platform, answering userinfo for the token of whichever account is named: several people
/// can call the API in one test.
pub fn bearers() -> HttpFake {
    client::fake().with("sso.example.test/api/oauth/userinfo", |request: &Request| {
        let sub = ["sub-sari", "sub-budi", "sub-andi", "sub-citra"]
            .into_iter()
            .find(|sub| request.has_header("authorization", &format!("Bearer {}", token_of(sub))));

        match sub {
            Some(sub) => client::response().json(json!({
                "sub": sub,
                "aud": FakePlatform::CLIENT_ID,
                "name": sub,
                "email": format!("{sub}@example.test"),
                "email_verified": true,
                "tenants": vec![sso_tenant("maju-jaya", "user")],
            })),
            None => client::response().status(401).json(json!({ "error": "invalid_token" })),
        }
    })
}

/// Calls to the API as a phone makes them, `path` being what follows `/api/v1/hrms`.
pub mod api {
    use laravel::testing::prelude::*;
    use laravel::testing::{TestRequest, TestResponse};
    use serde_json::Value;

    fn address(path: &str) -> String {
        format!("/api/v1/hrms{path}")
    }

    fn keyed(request: TestRequest, sub: &str, key: &str) -> TestRequest {
        request
            .token(super::token_of(sub))
            .header("accept", "application/json")
            .header("idempotency-key", format!("{key:-<16}"))
    }

    pub fn get(app: &Application, sub: &str, path: &str) -> TestRequest {
        app.get(address(path))
            .token(super::token_of(sub))
            .header("accept", "application/json")
    }

    pub fn post(app: &Application, sub: &str, path: &str, key: &str, body: Value) -> TestRequest {
        keyed(app.post(address(path)), sub, key).json(body)
    }

    pub fn put(app: &Application, sub: &str, path: &str, key: &str, body: Value) -> TestRequest {
        keyed(app.put(address(path)), sub, key).json(body)
    }

    pub fn delete(app: &Application, sub: &str, path: &str, key: &str) -> TestRequest {
        keyed(app.delete(address(path)), sub, key)
    }

    pub fn body(response: &TestResponse) -> Value {
        serde_json::from_str(&response.text()).expect("a JSON answer")
    }
}

/// Has the caller of `TOKEN` seen in Maju Jaya, then holding exactly these permissions there.
pub async fn allow_bearer(app: &Application, sub: &str, permissions: &[&str]) {
    app.get("/api/v1/hrms/context").token(TOKEN).await.assert_ok();
    in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
        let tenant = Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")))
            .await
            .unwrap()
            .unwrap();
        let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
        access::sync_access(&user, &tenant, &[], &permissions).await.unwrap();
    })
    .await
}

/// Platform tenants have UUID ids. The tests name them by slug and keep this lookup so that code
/// which keys a tenant by its slug or name instead of its id fails.
pub fn tenant_id(slug: &str) -> &'static str {
    match slug {
        "maju-jaya" => "6f1c2a52-8d0e-4c1b-9a57-3e0d1b7a4c11",
        "sentosa" => "b2e49d7c-51f3-4a86-8c2d-70a1f5e9d322",
        "kencana" => "0d83f6a1-c4b7-4e29-b615-9f2a8d3c7e33",
        other => panic!("`{other}` is not a tenant the tests know"),
    }
}

/// The platform's tenant for a readable slug, with the name a person sees (`Maju Jaya`).
pub fn sso_tenant(slug: &str, app_role: &str) -> sso_sas::Tenant {
    let mut permissions = vec!["hrms.access".to_owned()];
    if app_role == "admin" {
        permissions.push("hrms.manage".to_owned());
    }

    let name = slug
        .split('-')
        .map(|word| word[..1].to_uppercase() + &word[1..])
        .collect::<Vec<_>>()
        .join(" ");

    sso_sas::Tenant {
        id: tenant_id(slug).to_owned(),
        slug: Some(slug.to_owned()),
        name: Some(name),
        role: "member".to_owned(),
        app_role: Some(app_role.to_owned()),
        permissions,
    }
}

/// The platform tells the application a person's access changed, so the next request asks again.
pub async fn access_changed(app: &Application, platform: &FakePlatform, sub: &str) {
    push_event(
        app,
        &platform.event_token(sub, "access-changed", serde_json::json!({ "tenants": ["changed"] })),
    )
    .await
    .assert_status(202);
}

/// Posts a security event token the way the platform does.
pub async fn push_event(app: &Application, token: &str) -> TestResponse {
    app.post("/api/sso-sas/events")
        .header("content-type", "application/secevent+jwt")
        .body(token.to_owned())
        .await
}

/// Goes to the platform and comes back with its code, the way a browser does.
pub async fn sign_in(app: &Application, platform: &FakePlatform, sub: &str) -> TestResponse {
    let start = app.get("/auth/sso-sas/redirect").await;
    let location = start.header("location").expect("the redirect goes to the platform");
    let state = url::Url::parse(location)
        .unwrap()
        .query_pairs()
        .find(|(name, _)| name == "state")
        .map(|(_, state)| state.into_owned())
        .expect("the redirect carries a state");

    let code = platform.authorize(sub);

    app.get(format!("/auth/sso-sas/callback?code={code}&state={state}"))
        .with_cookies_from(&start)
        .await
}

/// Makes writing the tenant's access rows fail, or work again.
pub fn break_access(slug: &str, broken: bool) {
    let context = crate::shared::tenancy::TenantContext::of(tenant_id(slug)).expect("a test tenant");
    let mut url = crate::testing::server();
    url.set_path(context.database());
    let change = if broken {
        "REVOKE INSERT, UPDATE ON hrms.employee_access FROM"
    } else {
        "GRANT INSERT, UPDATE ON hrms.employee_access TO"
    };

    crate::testing::psql(&url, &format!(r#"{change} "{}";"#, context.role())).expect("the access grant changes");
}

/// Makes writing the tenant's audit trail fail, or work again. The runtime role can't change
/// tables, so the administrator takes the right away.
pub fn break_audit(slug: &str, broken: bool) {
    break_writes_to(slug, "hrms.audit_events", broken);
}

/// The same for the events left for the platform.
pub fn break_outbox(slug: &str, broken: bool) {
    break_writes_to(slug, "hrms.outbox_events", broken);
}

/// Runs `script` in a session of its own on the tenant's database, as another server would, and
/// returns once that session has a two-key advisory lock. All a test's own queries share one
/// connection to each database, in a transaction that never commits, so only a second session can
/// act beside a request, and it sees only what is committed.
pub fn in_another_session(slug: &str, script: String) -> std::thread::JoinHandle<()> {
    let context = crate::shared::tenancy::TenantContext::of(tenant_id(slug)).expect("a test tenant");
    let mut url = crate::testing::server();
    url.set_path(context.database());
    let other = url.clone();
    let session = std::thread::spawn(move || {
        crate::testing::psql(&other, &script).expect("the other session runs");
    });
    let held = "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND classid = 1 AND granted
        AND database = (SELECT oid FROM pg_database WHERE datname = current_database());";
    for _ in 0..200 {
        if crate::testing::psql(&url, held).expect("the locks are read").trim() != "0" {
            return session;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }

    panic!("the other session took no advisory lock");
}

/// Puts a company and one branch of it in the tenant's `core` schema, as the platform's console
/// would. Returns the branch's id.
pub fn add_branch(slug: &str, company: &str, branch: &str, archived: bool) -> u64 {
    let context = crate::shared::tenancy::TenantContext::of(tenant_id(slug)).expect("a test tenant");
    let mut url = crate::testing::server();
    url.set_path(context.database());
    let archived = if archived { "now()" } else { "NULL" };
    let id = crate::testing::psql(
        &url,
        &format!(
            "WITH company AS (
                 INSERT INTO core.companies (code, name, archived_at, created_at, updated_at)
                 VALUES (upper('{company}'), '{company}', {archived}, now(), now())
                 ON CONFLICT (code) DO UPDATE SET name = excluded.name RETURNING id
             )
             INSERT INTO core.branches (company_id, name, created_at, updated_at)
             SELECT id, '{branch}', now(), now() FROM company RETURNING id;"
        ),
    )
    .expect("a branch");

    id.trim().parse().expect("its id")
}

/// The same for any table, named with its schema.
pub fn break_writes_to(slug: &str, table: &str, broken: bool) {
    let context = crate::shared::tenancy::TenantContext::of(tenant_id(slug)).expect("a test tenant");
    let mut url = crate::testing::server();
    url.set_path(context.database());
    let (change, direction) = if broken { ("REVOKE", "FROM") } else { ("GRANT", "TO") };

    crate::testing::psql(
        &url,
        &format!(r#"{change} INSERT ON {table} {direction} "{}";"#, context.role()),
    )
    .expect("the grant changes");
}

/// The linking use cases for tests, which set rows up and look at them: each call works through the
/// real ports, hands the domain the employee a row stands for and brings the row's link up to date.
pub mod linking {
    use crate::domains::employees::link_account as service;
    use crate::domains::employees::records::Employee as Row;
    use crate::domains::employees::{AccountDirectory, Ports, ports};
    use crate::shared::auth::User;
    use crate::shared::tenancy::{Tenant, TenantScope};

    async fn tenant(id: u64) -> laravel::Result<Tenant> {
        ports().accounts().tenant(id).await
    }

    pub async fn link_by_email(user: &User, tenant_ids: &[u64]) -> laravel::Result<u64> {
        service::link_by_email(&ports(), user, tenant_ids).await
    }

    pub async fn available(
        tenant_id: u64,
        user_id: u64,
    ) -> laravel::Result<Option<crate::domains::employees::Account>> {
        service::available(&ports(), TenantScope::of(&tenant(tenant_id).await?), user_id).await
    }

    pub async fn link(row: &mut Row, user: &User) -> laravel::Result<bool> {
        let mut employee = row.clone().into();
        let scope = TenantScope::of(&tenant(row.tenant_id).await?);
        let linked = service::link(&ports(), scope, &mut employee, user.id).await?;
        row.user_id = employee.user_id;

        Ok(linked)
    }

    pub async fn link_new(row: &mut Row) -> laravel::Result<()> {
        let mut employee = row.clone().into();
        service::link_new(&ports(), &tenant(row.tenant_id).await?, &mut employee).await?;
        row.user_id = employee.user_id;

        Ok(())
    }

    pub async fn unlink(row: &mut Row) -> laravel::Result<bool> {
        let mut employee = row.clone().into();
        let scope = TenantScope::of(&tenant(row.tenant_id).await?);
        let unlinked = service::unlink(&ports(), scope, &mut employee).await?;
        row.user_id = employee.user_id;

        Ok(unlinked)
    }
}

/// The domain's view of these rows.
pub fn entities(rows: Vec<crate::domains::employees::records::Employee>) -> Vec<crate::domains::employees::Employee> {
    rows.into_iter().map(Into::into).collect()
}

/// People signed in to Maju Jaya with their employee records, for tests of a whole request: asked by
/// one person, answered by another.
pub mod workforce {
    use crate::shared::notifications::{InAppNotification, deadlines};
    use laravel::http::client::Attachment;
    use laravel::model::{create, update};
    use laravel::testing::prelude::*;
    use laravel::testing::{TestRequest, TestResponse};
    use laravel::time::civil::Date;
    use serde_json::{Value, json};
    use sso_sas::testing::FakePlatform;

    use crate::domains::attendance::records::{AttendanceSite, Punch, RosterEntry};
    use crate::domains::attendance::{Direction, Review, Source, Zone};
    use crate::domains::employees::EmployeeStatus;
    use crate::domains::employees::records::Employee;
    use crate::domains::organization::{LineKind, NewLine, manage_reporting, ports};
    use crate::shared::auth::User;
    use crate::shared::auth::access::{self, permission};
    use crate::shared::tenancy::{Tenant, TenantScope, TenantUser};

    pub const SELF: [&str; 1] = [permission::SELF_VIEW];

    /// Another account at the platform, a member of Maju Jaya.
    pub fn joins(platform: &FakePlatform, sub: &str, name: &str) {
        platform
            .person(sub, name, &format!("{sub}@example.test"))
            .grant(sub, vec![super::sso_tenant("maju-jaya", "user")]);
    }

    /// Someone signed in to Maju Jaya holding exactly the permissions given.
    pub struct Person {
        pub cookies: TestResponse,
        pub sub: &'static str,
    }

    impl Person {
        pub async fn with(app: &Application, platform: &FakePlatform, sub: &'static str, permissions: &[&str]) -> Self {
            let cookies = super::sign_in(app, platform, sub).await;
            // Sari is in two tenants, and says which one she works in.
            if sub == "sub-sari" {
                app.post("/workspace")
                    .with_cookies_from(&cookies)
                    .form([("tenant", super::tenant_id("maju-jaya"))])
                    .await
                    .assert_redirect();
            }
            app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
            super::in_tenant("maju-jaya", async || {
                let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
                let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
                access::sync_access(&user, &tenant().await, &[], &permissions)
                    .await
                    .unwrap();
            })
            .await;

            Self { cookies, sub }
        }

        pub fn get(&self, app: &Application, path: &str) -> TestRequest {
            app.get(path).with_cookies_from(&self.cookies)
        }

        pub async fn list(&self, app: &Application, path: &str, prop: &str) -> Vec<Value> {
            self.get(app, path)
                .await
                .assert_ok()
                .assert_inertia()
                .prop(prop)
                .and_then(Value::as_array)
                .cloned()
                .expect("a list")
        }

        pub fn post(&self, app: &Application, path: &str, body: Value) -> TestRequest {
            app.post(path)
                .with_cookies_from(&self.cookies)
                .from("/dashboard")
                .form(stamped(body))
        }

        /// A form with one file in it.
        pub fn upload(&self, app: &Application, path: &str, body: Value, field: &str, file: Attachment) -> TestRequest {
            app.post(path)
                .with_cookies_from(&self.cookies)
                .from("/dashboard")
                .attach(field, file)
                .form(stamped(body))
        }

        pub fn put(&self, app: &Application, path: &str, body: Value) -> TestRequest {
            app.put(path)
                .with_cookies_from(&self.cookies)
                .from("/dashboard")
                .form(stamped(body))
        }

        pub fn delete(&self, app: &Application, path: &str) -> TestRequest {
            app.delete(path)
                .with_cookies_from(&self.cookies)
                .from("/dashboard")
                .form(stamped(json!({})))
        }
    }

    /// The fields as a browser form sends them, saying which tenant the form was opened for.
    fn stamped(mut body: Value) -> Vec<(String, String)> {
        body["tenant"] = json!(super::tenant_id("maju-jaya"));
        let text = |value: &Value| match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };

        body.as_object()
            .expect("fields by name")
            .iter()
            .flat_map(|(name, value)| match value {
                Value::Array(items) => items.iter().map(|item| (format!("{name}[]"), text(item))).collect(),
                Value::Null => Vec::new(),
                other => vec![(name.clone(), text(other))],
            })
            .collect()
    }

    pub async fn tenant() -> Tenant {
        Tenant::first_where(Tenant::sso_tenant_id.eq(super::tenant_id("maju-jaya")))
            .await
            .unwrap()
            .unwrap()
    }

    /// An active employee record, linked to the account when one is named.
    pub async fn employee(number: &str, name: &str, hired: &str, sub: Option<&str>) -> u64 {
        let tenant = tenant().await;
        super::in_tenant("maju-jaya", async || {
            let row = create!(Employee {
                tenant_id: tenant.id,
                employee_number: number.to_owned(),
                full_name: name.to_owned(),
                hire_date: Some(hired.parse::<Date>().unwrap()),
                status: EmployeeStatus::Active,
            })
            .await
            .unwrap();
            if let Some(sub) = sub {
                let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
                update!(Employee::query().filter(Employee::id.eq(row.id)) {
                    user_id: Some(user.id),
                })
                .await
                .unwrap();
            }

            row.id
        })
        .await
    }

    /// A shift on the roster, in minutes from midnight on the clock of Jakarta.
    pub async fn rostered(employee: u64, day: &str, start: u16, end: u16) {
        let tenant = tenant().await;
        super::in_tenant("maju-jaya", async || {
            create!(RosterEntry {
                tenant_id: tenant.id,
                employee_id: employee,
                work_date: day.parse::<Date>().unwrap(),
                start_minute: Some(i32::from(start)),
                end_minute: Some(i32::from(end)),
                break_minutes: 0,
                tolerance_minutes: 0,
            })
            .await
            .unwrap();
        })
        .await;
    }

    /// A clock-in and a clock-out that count, for the work of a day. The instants are in UTC.
    /// They fill that day's shift when one is rostered already, as punching does.
    pub async fn punched(employee: u64, day: &str, came: &str, left: &str) {
        let tenant = tenant().await;
        super::in_tenant("maju-jaya", async || {
            let site = create!(AttendanceSite {
                tenant_id: tenant.id,
                name: format!("Kantor {employee} {day}"),
                latitude: -6.2,
                longitude: 106.8,
                radius_m: 100,
                zone: Zone::Wib,
            })
            .await
            .unwrap();
            let shift = RosterEntry::query()
                .filter(RosterEntry::employee_id.eq(employee))
                .filter(RosterEntry::work_date.eq(day.parse::<Date>().unwrap()))
                .first()
                .await
                .unwrap()
                .map(|entry| entry.id);
            for (direction, at) in [(Direction::In, came), (Direction::Out, left)] {
                create!(Punch {
                    tenant_id: tenant.id,
                    employee_id: employee,
                    direction: direction,
                    source: Source::Web,
                    received_at: at.parse::<laravel::time::Timestamp>().unwrap(),
                    work_date: day.parse::<Date>().unwrap(),
                    roster_entry_id: shift,
                    site_id: site.id,
                    latitude: -6.2,
                    longitude: 106.8,
                    distance_m: 0,
                    outside: false,
                    unscheduled: false,
                    low_accuracy: false,
                    mocked: false,
                    review: Review::None,
                    client_key: format!("{day}-{at}"),
                })
                .await
                .unwrap();
            }
        })
        .await;
    }

    /// How long one of the other approval queues may wait, as HR would set it.
    pub async fn waits_at_most(queue: &str, hours: u16) {
        let tenant = tenant().await;
        super::in_tenant("maju-jaya", async || {
            deadlines::save(&tenant, None, queue, Some(hours)).await.unwrap();
        })
        .await;
    }

    /// The titles the account was told, the oldest first, with whether each has been dealt with.
    pub async fn told_to(sub: &str) -> Vec<(String, bool)> {
        let sub = sub.to_owned();
        super::in_tenant("maju-jaya", async || {
            InAppNotification::query()
                .filter(InAppNotification::user_sub.eq(sub))
                .order_by(InAppNotification::id.asc())
                .get()
                .await
                .unwrap()
                .into_iter()
                .map(|one| (one.title, one.read_at.is_some()))
                .collect()
        })
        .await
    }

    /// Stops the account at the platform, as a suspension there leaves it.
    pub async fn suspends(sub: &str) {
        update!(User::query().filter(User::sub.eq(sub)) { suspended: true })
            .await
            .unwrap();
    }

    /// Takes the account out of the company, as the platform withdrawing its access leaves it.
    pub async fn let_out(sub: &str) {
        let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
        let tenant = tenant().await;
        update!(TenantUser::query()
            .filter(TenantUser::tenant_id.eq(tenant.id) & TenantUser::user_id.eq(user.id)) {
            revoked_at: Some(laravel::now().timestamp()),
        })
        .await
        .unwrap();
    }

    pub async fn works_at(employee: u64, branch: u64) {
        super::in_tenant("maju-jaya", async || {
            update!(Employee::query().filter(Employee::id.eq(employee)) {
                branch_id: Some(branch),
            })
            .await
            .unwrap();
        })
        .await;
    }

    /// Marks the employment as over, as a resignation leaves it.
    pub async fn leaves(employee: u64) {
        super::in_tenant("maju-jaya", async || {
            update!(Employee::query().filter(Employee::id.eq(employee)) {
                status: EmployeeStatus::Resigned,
            })
            .await
            .unwrap();
        })
        .await;
    }

    pub async fn works_in(employee: u64, department: &str) {
        super::in_tenant("maju-jaya", async || {
            update!(Employee::query().filter(Employee::id.eq(employee)) {
                department: Some(department.to_owned()),
            })
            .await
            .unwrap();
        })
        .await;
    }

    pub async fn set_position(employee: u64, title: &str) {
        super::in_tenant("maju-jaya", async || {
            update!(Employee::query().filter(Employee::id.eq(employee)) {
                position: Some(title.to_owned()),
            })
            .await
            .unwrap();
        })
        .await;
    }

    /// Puts an approved reporting line in place, as two HR people would.
    pub async fn reports_to(employee: u64, manager: u64) {
        let line = NewLine {
            employee_id: employee,
            manager_id: Some(manager),
            kind: LineKind::Primary,
            effective_from: "2026-01-01".parse().unwrap(),
            reason: "Struktur".to_owned(),
        };
        super::in_tenant("maju-jaya", async || {
            let tenant = tenant().await;
            let proposer = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
            manage_reporting::propose(&ports(), &tenant, &proposer, line)
                .await
                .unwrap()
                .unwrap();
            let waiting = manage_reporting::pending(&ports(), TenantScope::of(&tenant))
                .await
                .unwrap();
            let decider = User {
                sub: "sub-penyetuju".to_owned(),
                ..proposer
            };
            manage_reporting::decide(&ports(), &tenant, &decider, waiting[0].id, true, None)
                .await
                .unwrap()
                .unwrap();
            // Drawing the line is setup: what it told people is not what a test looks for.
            let key = format!("approval:line:{}", waiting[0].id);
            let theirs = vec![format!("{key}:stuck"), format!("{key}:done"), key];
            InAppNotification::query()
                .filter(InAppNotification::key.is_in(theirs))
                .delete()
                .await
                .unwrap();
        })
        .await;
    }
}

/// What the platform's support staff send: a signed order, and the call that carries it.
pub mod support {
    use std::sync::atomic::{AtomicU64, Ordering};

    use laravel::model::create;
    use laravel::testing::TestRequest;
    use laravel::testing::prelude::*;
    use serde_json::{Value, json};
    use sso_sas::testing::FakePlatform;

    use crate::shared::tenancy::Tenant;

    pub const ROUTE: &str = "/api/v1/hrms/support/operations";
    /// The operator of the orders below, as the platform names them.
    pub const SUB: &str = "7f0c2d9e-1c1b-4c0e-9a55-0a3f6b8d2e10";
    /// Who gave the agreement the orders below carry, as the platform names them.
    pub const APPROVER: &str = "sub-penyetuju";

    /// The parameters the shared test vector hashes.
    pub fn params() -> Value {
        json!({ "employee_number": "E-001", "role": "hr_manager" })
    }

    /// The central row of a test tenant, as HRMS makes it the first time someone reaches it.
    pub async fn local_tenant(slug: &str) -> Tenant {
        Tenant::first_or_create(
            Tenant::sso_tenant_id.eq(super::tenant_id(slug)),
            create!(Tenant { name: slug, .. }),
        )
        .await
        .expect("the tenant row")
    }

    /// A member of the tenant with the employee record E-001, whom the operations of the tests work on:
    /// as if they had signed in and HR had linked them. Done once.
    pub async fn seed_member(slug: &str) {
        use crate::domains::employees::records::Employee;
        use crate::shared::auth::User;
        use crate::shared::auth::access;
        use crate::shared::tenancy::TenantUser;

        if User::first_where(User::sub.eq("sub-seed")).await.unwrap().is_some() {
            return;
        }
        let tenant = local_tenant(slug).await;
        let user = create!(User {
            sub: "sub-seed",
            name: "Seed",
            email: "seed@example.test",
        })
        .await
        .unwrap();
        create!(TenantUser {
            tenant_id: tenant.id,
            user_id: user.id,
        })
        .await
        .unwrap();
        super::in_tenant(slug, async || {
            access::ensure_tenant(&tenant).await.unwrap();
            access::grant_default_role(&tenant, &user).await.unwrap();
            create!(Employee {
                tenant_id: tenant.id,
                employee_number: "E-001",
                full_name: "Seed",
                user_id: Some(user.id),
            })
            .await
            .unwrap();
        })
        .await;
    }

    /// The claims of a fresh order for `operation` on a test tenant. Each has a `jti` of its own, and
    /// carries an agreement of its own, and the second person who gave it, which the operations that
    /// need one ask for. A test that needs none sets both to `null`.
    pub fn claims(slug: &str, operation: &str, params: &Value) -> Value {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let now = laravel::now().timestamp().as_second();

        json!({
            "iss": FakePlatform::URL,
            "aud": FakePlatform::CLIENT_ID,
            "sub": SUB,
            "name": "Dewi Dukungan",
            "tenant": super::tenant_id(slug),
            "operation": operation,
            "ticket": "TKT-500",
            "reason": "Karyawan pindah divisi dan tidak lagi mengelola cuti",
            "params_sha256": crate::shared::auth::support::params_sha256(params),
            "approval": number + 1000,
            "approver": APPROVER,
            "run": number,
            "jti": format!("jti-{}-{number}", std::process::id()),
            "iat": now,
            "exp": now + 300,
        })
    }

    pub fn header(typ: &str) -> Value {
        json!({ "alg": "RS256", "typ": typ, "kid": "test-key" })
    }

    /// The order as the platform signs it.
    pub fn order(platform: &FakePlatform, claims: &Value) -> String {
        platform.sign_with(&header("support+jwt"), claims)
    }

    /// The call that carries `token` to `operation`, with a body for the tenant and the params.
    pub fn call(app: &Application, token: &str, operation: &str, tenant: &str, params: &Value) -> TestRequest {
        app.post(format!("{ROUTE}/{operation}"))
            .token(token)
            .header("accept", "application/json")
            .json(json!({ "tenant": tenant, "params": params }))
    }
}
