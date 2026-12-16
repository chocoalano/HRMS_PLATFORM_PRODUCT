//! A company with two employees, a claim agreed to, and an advance paid out, ready for a period.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::json;
use sso_sas::testing::FakePlatform;

use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::in_tenant;
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, reports_to, tenant};

pub const PERIOD: &str = "2026-12";

const HR: [&str; 5] = [
    permission::PAYROLL_MANAGE,
    permission::REIMBURSEMENT_MANAGE,
    permission::CASH_ADVANCE_MANAGE,
    permission::LEAVE_MANAGE,
    permission::SELF_VIEW,
];
const FINANCE: [&str; 4] = [
    permission::PAYROLL_MANAGE,
    permission::PAYROLL_LOCK,
    permission::PAYROLL_REOPEN,
    permission::SELF_VIEW,
];

pub struct Bridge {
    /// Composes previews, and keeps claims and advances.
    pub hr: Person,
    /// Locks, exports, acknowledges, and opens periods again.
    pub finance: Person,
    pub budi: Person,
    pub andi: Person,
    pub budi_id: u64,
    pub tenant: Tenant,
}

impl Bridge {
    pub fn scope(&self) -> TenantScope {
        TenantScope::of(&self.tenant)
    }
}

pub async fn user(sub: &str) -> User {
    User::first_where(User::sub.eq(sub)).await.unwrap().unwrap()
}

/// Monday 14 December 2026. Budi, who reports to Andi, is paid 10 million and Andi 7 million. Budi
/// has a 250,000 claim that Andi agreed to, and a three million advance paid out in November, whose
/// first installment of a million falls in December.
pub async fn bridge(app: &Application, platform: &FakePlatform) -> Bridge {
    bridge_with(app, platform, 3_000_000, 3).await
}

/// The same company, with an advance of another size.
pub async fn bridge_with(app: &Application, platform: &FakePlatform, principal: i64, tenor: u8) -> Bridge {
    bridge_at(app, platform, principal, tenor, 0).await
}

/// The same company, with an advance of another size, lent at a yearly rate in basis points.
pub async fn bridge_at(
    app: &Application,
    platform: &FakePlatform,
    principal: i64,
    tenor: u8,
    interest_bps: u16,
) -> Bridge {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-andi", "Andi Pratama");
    joins(platform, "sub-fina", "Fina Rahma");
    let hr = Person::with(app, platform, "sub-sari", &HR).await;
    let finance = Person::with(app, platform, "sub-fina", &FINANCE).await;
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let andi = Person::with(app, platform, "sub-andi", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    reports_to(budi_id, andi_id).await;
    for (employee_id, basic, fixed) in [(budi_id, 8_000_000, 2_000_000), (andi_id, 6_000_000, 1_000_000)] {
        finance
            .post(
                app,
                "/payroll/salaries",
                json!({
                    "employee_id": employee_id,
                    "effective_from": "2026-01-01",
                    "basic": basic,
                    "fixed_allowance": fixed,
                }),
            )
            .await
            .assert_redirect_back_without_errors();
    }
    let bridge = Bridge {
        hr,
        finance,
        budi,
        andi,
        budi_id,
        tenant: tenant().await,
    };
    bridge.claim(app, 250_000).await;
    if interest_bps > 0 {
        bridge
            .hr
            .put(
                app,
                "/cash-advances/policy",
                json!({
                    "ceiling_months": 3,
                    "max_tenor": 12,
                    "max_open": 1,
                    "min_service_months": 3,
                    "deduction_percent": 50,
                    "interest_bps_per_year": interest_bps,
                    "max_interest_bps": 2400,
                }),
            )
            .await
            .assert_redirect_back_without_errors();
    }
    bridge.advance(app, principal, tenor).await;

    bridge
}

impl Bridge {
    /// Budi claims an expense of the 10th, and Andi agrees to it.
    pub async fn claim(&self, app: &Application, amount: i64) -> u64 {
        if self.hr.list(app, "/reimbursements", "categories").await.is_empty() {
            self.hr
                .post(
                    app,
                    "/reimbursements/categories",
                    json!({ "name": "Transport", "per_claim": 500_000, "taxable": true }),
                )
                .await
                .assert_redirect_back_without_errors();
        }
        let category = self.hr.list(app, "/reimbursements", "categories").await[0]["id"]
            .as_u64()
            .unwrap();
        self.budi
            .post(
                app,
                "/reimbursements/claims",
                json!({
                    "category_id": category,
                    "amount": amount,
                    "expense_date": "2026-12-10",
                    "description": "Taksi ke klien",
                }),
            )
            .await
            .assert_redirect_back_without_errors();
        self.agree(app, "/reimbursements/request-decisions/").await;

        self.budi.list(app, "/reimbursements", "claims").await[0]["id"]
            .as_u64()
            .unwrap()
    }

    /// Budi asks for an advance and Andi agrees; finance pays it out on the 20th of November.
    pub async fn advance(&self, app: &Application, principal: i64, tenor: u8) -> u64 {
        self.budi
            .post(
                app,
                "/cash-advances/requests",
                json!({ "principal": principal, "tenor": tenor, "reason": "Biaya sekolah anak" }),
            )
            .await
            .assert_redirect_back_without_errors();
        self.agree(app, "/cash-advances/request-decisions/").await;
        let id = self.budi.list(app, "/cash-advances", "advances").await[0]["id"]
            .as_u64()
            .unwrap();
        self.finance
            .post(
                app,
                &format!("/cash-advances/disbursements/{id}"),
                json!({ "on": "2026-11-20", "reference": "TRF-KASBON" }),
            )
            .await
            .assert_redirect_back_without_errors();

        id
    }

    /// Budi claims another expense, and Andi agrees to only part of it, saying why.
    pub async fn claim_in_part(&self, app: &Application, asked: i64, agreed: i64) {
        let category = self.hr.list(app, "/reimbursements", "categories").await[0]["id"]
            .as_u64()
            .unwrap();
        self.budi
            .post(
                app,
                "/reimbursements/claims",
                json!({
                    "category_id": category,
                    "amount": asked,
                    "expense_date": "2026-12-11",
                    "description": "Parkir dan tol",
                }),
            )
            .await
            .assert_redirect_back_without_errors();
        let waiting = self.andi.list(app, "/approvals", "waiting").await;
        let decide = waiting[0]["decide_url"].as_str().unwrap().to_owned();
        self.andi
            .put(
                app,
                &decide,
                json!({ "approved": true, "level": 1, "approved_amount": agreed, "note": "Tol pribadi tidak ditanggung" }),
            )
            .await
            .assert_redirect_back_without_errors();
    }

    /// Andi agrees to whatever of the kind waits for him.
    async fn agree(&self, app: &Application, prefix: &str) {
        for waiting in self.andi.list(app, "/approvals", "waiting").await {
            let decide = waiting["decide_url"].as_str().unwrap().to_owned();
            if decide.starts_with(prefix) {
                self.andi
                    .put(app, &decide, json!({ "approved": true, "level": 1 }))
                    .await
                    .assert_redirect_back_without_errors();
            }
        }
    }

    /// Runs `work` in the tenant of the company.
    pub async fn within<T>(&self, work: impl AsyncFnOnce() -> T) -> T {
        in_tenant("maju-jaya", work).await
    }
}

/// The amounts of a snapshot as `(person, component, amount)`.
pub fn amounts(lines: &[crate::domains::payroll::Line]) -> Vec<(String, &'static str, i64)> {
    lines
        .iter()
        .map(|line| (line.employee_name.clone(), line.component.as_str(), line.amount))
        .collect()
}
