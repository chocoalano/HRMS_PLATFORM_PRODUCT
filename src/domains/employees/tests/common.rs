//! A second HR person, who decides what the first one asks for.

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use sso_sas::testing::FakePlatform;

use crate::domains::employees::records::EmploymentChange;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{self as common, sign_in, tenant_id};

/// Sari, working in Maju Jaya with the right to decide.
pub struct Approver {
    cookies: TestResponse,
}

impl Approver {
    pub async fn sign_in(app: &Application, platform: &FakePlatform) -> Self {
        let cookies = sign_in(app, platform, "sub-sari").await;
        app.post("/workspace")
            .with_cookies_from(&cookies)
            .form([("tenant", tenant_id("maju-jaya"))])
            .await
            .assert_redirect();
        app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
        common::in_tenant("maju-jaya", async || {
            let tenant = Tenant::first_or_create(
                Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")),
                create!(Tenant { name: "maju-jaya", .. }),
            )
            .await
            .unwrap();
            let user = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
            let permissions = [permission::EMPLOYEES_VIEW, permission::EMPLOYEES_UPDATE]
                .map(str::to_owned)
                .to_vec();
            access::sync_access(&user, &tenant, &[], &permissions).await.unwrap();
        })
        .await;

        Self { cookies }
    }

    pub fn cookies(&self) -> &TestResponse {
        &self.cookies
    }

    pub fn decide(&self, app: &Application, change: u64, decision: &str) -> TestRequest {
        app.put(format!("/employment-approvals/{change}"))
            .with_cookies_from(&self.cookies)
            .from("/employment-approvals")
            .form([
                ("tenant", tenant_id("maju-jaya")),
                ("decision", decision),
                ("note", "Sudah diperiksa"),
            ])
    }

    /// Approves every change waiting for a decision, in the order it was asked.
    pub async fn approve_all(&self, app: &Application) {
        let waiting = common::in_tenant("maju-jaya", async || {
            EmploymentChange::query()
                .order_by(EmploymentChange::id.asc())
                .get()
                .await
                .unwrap()
        })
        .await;
        for change in waiting {
            if change.approval == crate::domains::organization::Approval::Pending && change.cancelled_at.is_none() {
                self.decide(app, change.id, "approve").await.assert_redirect();
            }
        }
    }
}
