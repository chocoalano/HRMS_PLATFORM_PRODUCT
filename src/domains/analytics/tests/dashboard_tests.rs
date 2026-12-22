//! What the dashboard shows of each person's work.

use crate::domains::attendance::Zone;
use crate::domains::attendance::records::{AttendanceSite, SiteAssignment};
use crate::domains::employees::records::Employee;
use crate::domains::organization::records::Department;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission, role};
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{create, in_tenant, platform, sign_in, tenant_id};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

#[laravel::test(app = create)]
async fn dashboard_counts_need_employees_view(app: Application) {
    in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in(&app, &platform, "sub-budi").await;

        app.get("/dashboard")
            .with_cookies_from(&budi)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("counts", Value::Null);

        let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        let tenant = Tenant::first_or_create(
            Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")),
            create!(Tenant { name: "maju-jaya", .. }),
        )
        .await
        .unwrap();
        access::sync_access(&user, &tenant, &[], &[permission::EMPLOYEES_VIEW.to_owned()])
            .await
            .unwrap();

        app.get("/dashboard")
            .with_cookies_from(&budi)
            .await
            .assert_ok()
            .assert_inertia()
            .equals(
                "counts",
                json!({ "all": 0, "active": 0, "inactive": 0, "terminated": 0, "resigned": 0, "incoming": 0 }),
            );
    })
    .await;
}

/// The steps the dashboard offers, as `key:done:allowed`.
async fn steps(app: &Application, cookies: &TestResponse) -> Vec<String> {
    let found = std::cell::RefCell::new(Vec::new());
    app.get("/dashboard")
        .with_cookies_from(cookies)
        .await
        .assert_ok()
        .assert_inertia()
        .satisfies("start", |listed: Vec<Value>| {
            *found.borrow_mut() = listed
                .iter()
                .map(|step| {
                    let key = step["key"].as_str().unwrap_or_default();
                    format!("{key}:{}:{}", step["done"], step["allowed"])
                })
                .collect();
            true
        });

    found.into_inner()
}

async fn local_tenant() -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")),
        create!(Tenant { name: "maju-jaya", .. }),
    )
    .await
    .unwrap()
}

async fn grant(sub: &str, roles: &[&str]) {
    in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
        let roles: Vec<String> = roles.iter().map(|name| (*name).to_owned()).collect();
        access::sync_access(&user, &local_tenant().await, &roles, &[])
            .await
            .unwrap();
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_plain_employee_is_shown_only_their_own_steps(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let budi = sign_in(&app, &platform, "sub-budi").await;

    assert_eq!(
        steps(&app, &budi).await,
        ["linked:false:false", "my_site:false:false", "first_punch:false:false"]
    );
}

#[laravel::test(app = create)]
async fn an_administrator_is_led_to_take_an_hr_role_before_setting_up(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let sari = sign_in(&app, &platform, "sub-sari").await;
    app.post("/workspace")
        .with_cookies_from(&sari)
        .form([("tenant", tenant_id("maju-jaya"))])
        .await
        .assert_redirect();

    assert_eq!(
        steps(&app, &sari).await,
        [
            "roles:false:true",
            "structure:false:false",
            "employees:false:false",
            "sites:false:false",
            "shifts:false:false",
            "assignments:false:false",
            "linked:false:false",
            "my_site:false:false",
            "first_punch:false:false",
        ]
    );

    grant("sub-sari", &[role::EMPLOYEE, role::HR_MANAGER]).await;
    let after = steps(&app, &sari).await;
    assert_eq!(after[0], "roles:true:true");
    assert_eq!(after[2], "employees:false:true");
    assert_eq!(after[6], "linked:false:true");
}

#[laravel::test(app = create)]
async fn a_step_is_done_once_its_data_is_there(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let budi = sign_in(&app, &platform, "sub-budi").await;
    app.get("/dashboard").with_cookies_from(&budi).await.assert_ok();
    grant("sub-budi", &[role::EMPLOYEE, role::HR_MANAGER]).await;

    in_tenant("maju-jaya", async || {
        let tenant = local_tenant().await.id;
        let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        let employee = create!(Employee {
            tenant_id: tenant,
            employee_number: "E-1",
            full_name: "Budi",
            user_id: Some(user.id),
        })
        .await
        .unwrap();
        create!(Department {
            tenant_id: tenant,
            code: "OPS",
            name: "Operasional",
        })
        .await
        .unwrap();
        let site = create!(AttendanceSite {
            tenant_id: tenant,
            name: "Kantor",
            latitude: -6.2,
            longitude: 106.8,
            radius_m: 100,
            zone: Zone::Wib,
        })
        .await
        .unwrap();
        create!(SiteAssignment {
            tenant_id: tenant,
            employee_id: employee.id,
            site_id: site.id,
            flexible: false,
            starts_on: crate::shared::tenancy::today(),
        })
        .await
        .unwrap();
    })
    .await;

    assert_eq!(
        steps(&app, &budi).await,
        [
            "structure:true:true",
            "employees:true:true",
            "sites:true:true",
            "shifts:false:true",
            "assignments:true:true",
            "linked:true:true",
            "my_site:true:true",
            "first_punch:false:true",
        ]
    );
}
