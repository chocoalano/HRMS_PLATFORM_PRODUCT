//! What the attendance tests share: people signed in with named permissions, and the rows to start
//! from. Times are written as the clocks in Jakarta show them.

use laravel::http::client::Attachment;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::events::OutboxEvent;
use crate::shared::notifications::InAppNotification;
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{self as common, sign_in, tenant_id};

pub const HR: [&str; 3] = [
    permission::ATTENDANCE_VIEW,
    permission::ATTENDANCE_MANAGE,
    permission::ATTENDANCE_APPROVE,
];
pub const SELF: [&str; 1] = [permission::SELF_VIEW];

/// Monday 14 December 2026, the day most tests happen on.
pub const MONDAY: &str = "2026-12-14";

/// The moment the clocks in Jakarta show `HH:MM` on the day.
pub fn at(day: &str, time: &str) -> Timestamp {
    format!("{day}T{time}:00+07:00").parse().unwrap()
}

/// Another account at the platform, a member of Maju Jaya.
pub fn joins(platform: &FakePlatform, sub: &str, name: &str) {
    platform
        .person(sub, name, &format!("{sub}@example.test"))
        .grant(sub, vec![common::sso_tenant("maju-jaya", "user")]);
}

/// Someone signed in to Maju Jaya holding exactly the permissions given.
pub struct Person {
    pub cookies: TestResponse,
    sub: &'static str,
}

impl Person {
    pub async fn with(app: &Application, platform: &FakePlatform, sub: &'static str, permissions: &[&str]) -> Self {
        let cookies = Self::open(app, platform, sub).await;
        common::in_tenant("maju-jaya", async || {
            let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
            let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
            access::sync_access(&user, &local_tenant().await, &[], &permissions)
                .await
                .unwrap();
        })
        .await;

        Self { cookies, sub }
    }

    async fn open(app: &Application, platform: &FakePlatform, sub: &str) -> TestResponse {
        let cookies = sign_in(app, platform, sub).await;
        // Sari is in two tenants, and says which one she works in.
        if sub == "sub-sari" {
            app.post("/workspace")
                .with_cookies_from(&cookies)
                .form([("tenant", tenant_id("maju-jaya"))])
                .await
                .assert_redirect();
        }
        app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();

        cookies
    }

    /// Signs in again, after a test has moved the clock past the life of a session.
    pub async fn again(&mut self, app: &Application, platform: &FakePlatform) {
        self.cookies = Self::open(app, platform, self.sub).await;
    }

    pub fn get(&self, app: &Application, path: &str) -> TestRequest {
        app.get(path).with_cookies_from(&self.cookies)
    }

    pub fn post(&self, app: &Application, path: &str, body: Value) -> TestRequest {
        app.post(path)
            .with_cookies_from(&self.cookies)
            .from("/attendance")
            .form(stamped(body))
    }

    /// A form with one file in it.
    pub fn upload(&self, app: &Application, path: &str, body: Value, field: &str, file: Attachment) -> TestRequest {
        app.post(path)
            .with_cookies_from(&self.cookies)
            .from("/attendance")
            .attach(field, file)
            .form(stamped(body))
    }

    pub fn put(&self, app: &Application, path: &str, body: Value) -> TestRequest {
        app.put(path)
            .with_cookies_from(&self.cookies)
            .from("/attendance")
            .form(stamped(body))
    }

    /// A body of JSON, which is how a page sends fields that hold lists of objects.
    pub fn put_json(&self, app: &Application, path: &str, mut body: Value) -> TestRequest {
        body["tenant"] = json!(tenant_id("maju-jaya"));

        app.put(path)
            .with_cookies_from(&self.cookies)
            .from("/attendance")
            .json(body)
    }

    pub fn delete(&self, app: &Application, path: &str) -> TestRequest {
        app.delete(path)
            .with_cookies_from(&self.cookies)
            .from("/attendance")
            .form(stamped(json!({})))
    }
}

/// The fields as a browser form sends them, saying which tenant the form was opened for, as every
/// page does.
fn stamped(mut body: Value) -> Vec<(String, String)> {
    body["tenant"] = json!(tenant_id("maju-jaya"));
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

pub async fn local_tenant() -> Tenant {
    Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")))
        .await
        .unwrap()
        .unwrap()
}

pub async fn employee(number: &str, name: &str) -> Employee {
    let tenant = local_tenant().await;
    common::in_tenant("maju-jaya", async || {
        create!(Employee {
            tenant_id: tenant.id,
            employee_number: number.to_owned(),
            full_name: name.to_owned(),
            status: EmployeeStatus::Active,
        })
        .await
        .unwrap()
    })
    .await
}

/// Makes the record the signed-in account's own.
pub async fn link(employee: u64, sub: &str) {
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
        let row = Employee::id.eq(employee);
        update!(Employee::query().filter(row) {
            user_id: Some(user.id),
        })
        .await
        .unwrap();
    })
    .await;
}

pub async fn entries(action: &str) -> Vec<AuditEvent> {
    common::in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq(action))
            .get()
            .await
            .unwrap()
    })
    .await
}

pub async fn events(name: &str) -> Vec<Value> {
    common::in_tenant("maju-jaya", async || {
        OutboxEvent::query()
            .filter(OutboxEvent::name.eq(name))
            .order_by(OutboxEvent::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|event| event.payload.0)
            .collect()
    })
    .await
}

/// Puts an approved reporting line in place, as two HR people would.
pub async fn reports_to(employee: u64, manager: u64, from: &str) {
    use crate::domains::organization::{LineKind, NewLine, manage_reporting, ports};

    let line = NewLine {
        employee_id: employee,
        manager_id: Some(manager),
        kind: LineKind::Primary,
        effective_from: from.parse().unwrap(),
        reason: "Struktur".to_owned(),
    };
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant().await;
        let proposer = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        manage_reporting::propose(&ports(), &tenant, &proposer, line)
            .await
            .unwrap()
            .unwrap();
        let waiting = manage_reporting::pending(&ports(), tenant_scope(&tenant))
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

fn tenant_scope(tenant: &Tenant) -> crate::shared::tenancy::TenantScope {
    crate::shared::tenancy::TenantScope::of(tenant)
}

/// A clock-in already on record for the day, however it got there.
pub async fn punched(employee: u64, day: &str) {
    use crate::domains::attendance::infrastructure::records::Punch;
    use crate::domains::attendance::{Direction, Review, Source};

    let tenant = local_tenant().await;
    common::in_tenant("maju-jaya", async || {
        create!(Punch {
            tenant_id: tenant.id,
            employee_id: employee,
            direction: Direction::In,
            source: Source::Web,
            received_at: at(day, "07:55"),
            work_date: day.parse::<Date>().unwrap(),
            site_id: 1,
            latitude: -6.175392,
            longitude: 106.827153,
            distance_m: 0,
            outside: false,
            unscheduled: false,
            low_accuracy: false,
            mocked: false,
            review: Review::None,
            client_key: format!("seed-{employee}-{day}"),
        })
        .await
        .unwrap();
    })
    .await;
}
