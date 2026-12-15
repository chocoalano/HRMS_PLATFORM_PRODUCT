//! What the organization tests share: HR signed in with named permissions, and rows to start from.

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use sso_sas::testing::FakePlatform;

use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::events::OutboxEvent;
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{self as common, sign_in, tenant_id};

pub const HR: [&str; 2] = [permission::EMPLOYEES_VIEW, permission::EMPLOYEES_UPDATE];

/// Someone signed in to Maju Jaya holding exactly the permissions given.
pub struct Person {
    pub cookies: TestResponse,
}

impl Person {
    pub async fn with(app: &Application, platform: &FakePlatform, sub: &str, permissions: &[&str]) -> Self {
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

        common::in_tenant("maju-jaya", async || {
            let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
            let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
            access::sync_access(&user, &local_tenant().await, &[], &permissions)
                .await
                .unwrap();
        })
        .await;

        Self { cookies }
    }

    pub fn get(&self, app: &Application, path: &str) -> TestRequest {
        app.get(path).with_cookies_from(&self.cookies)
    }

    pub fn post(&self, app: &Application, path: &str, fields: &[(&str, &str)]) -> TestRequest {
        app.post(path)
            .with_cookies_from(&self.cookies)
            .from("/organization")
            .form(body(fields))
    }

    pub fn put(&self, app: &Application, path: &str, fields: &[(&str, &str)]) -> TestRequest {
        app.put(path)
            .with_cookies_from(&self.cookies)
            .from("/organization")
            .form(body(fields))
    }

    pub fn delete(&self, app: &Application, path: &str) -> TestRequest {
        app.delete(path)
            .with_cookies_from(&self.cookies)
            .from("/organization")
            .form(body(&[]))
    }
}

/// A form of Maju Jaya's page.
pub fn body(fields: &[(&str, &str)]) -> Vec<(String, String)> {
    std::iter::once(("tenant", tenant_id("maju-jaya")))
        .chain(fields.iter().copied())
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

pub async fn local_tenant() -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")),
        create!(Tenant { name: "maju-jaya", .. }),
    )
    .await
    .unwrap()
}

pub async fn employee(number: &str, name: &str, status: EmployeeStatus) -> Employee {
    common::in_tenant("maju-jaya", async || {
        create!(Employee {
            tenant_id: local_tenant().await.id,
            employee_number: number,
            full_name: name,
            status: status,
        })
        .await
        .unwrap()
    })
    .await
}

pub async fn entries(action: &str) -> Vec<AuditEvent> {
    common::in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq(action))
            .order_by(AuditEvent::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

pub async fn events(name: &str) -> Vec<OutboxEvent> {
    common::in_tenant("maju-jaya", async || {
        OutboxEvent::query()
            .filter(OutboxEvent::name.eq(name))
            .order_by(OutboxEvent::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}
