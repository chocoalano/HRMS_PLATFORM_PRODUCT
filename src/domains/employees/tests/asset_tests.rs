//! What the company has put in someone's hands: handed over, returned, and never held twice.

use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::civil::Date;
use serde_json::Value;
use sso_sas::testing::FakePlatform;

use crate::domains::employees::records::{CompanyAsset, Employee, EmployeeAsset};
use crate::domains::employees::{AssetStatus, EmployeeStatus};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{self as common, create, platform, sign_in, tenant_id};

const HR: [&str; 2] = [permission::EMPLOYEES_VIEW, permission::EMPLOYEES_UPDATE];

/// Budi, working in Maju Jaya with exactly these permissions.
struct Hr {
    cookies: TestResponse,
}

impl Hr {
    async fn with(app: &Application, platform: &FakePlatform, permissions: &[&str]) -> Self {
        let cookies = sign_in(app, platform, "sub-budi").await;
        app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();

        common::in_tenant("maju-jaya", async || {
            let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
            let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
            access::sync_access(&user, &local_tenant().await, &[], &permissions)
                .await
                .unwrap();
        })
        .await;

        Self { cookies }
    }

    fn page(&self, app: &Application, employee: &Employee) -> TestRequest {
        app.get(format!("/employees/{}", employee.id))
            .with_cookies_from(&self.cookies)
    }

    /// Hands something over to the employee. `tenant` is filled in.
    fn hand_over(&self, app: &Application, employee: &Employee, fields: &[(&str, &str)]) -> TestRequest {
        app.post(format!("/employees/{}/assets", employee.id))
            .with_cookies_from(&self.cookies)
            .from(&format!("/employees/{}", employee.id))
            .form(body(fields))
    }

    fn take_back(
        &self,
        app: &Application,
        employee: &Employee,
        asset: &EmployeeAsset,
        fields: &[(&str, &str)],
    ) -> TestRequest {
        app.post(format!("/employees/{}/assets/{}/return", employee.id, asset.id))
            .with_cookies_from(&self.cookies)
            .from(&format!("/employees/{}", employee.id))
            .form(body(fields))
    }
}

fn body(fields: &[(&str, &str)]) -> Vec<(String, String)> {
    std::iter::once(("tenant", tenant_id("maju-jaya")))
        .chain(fields.iter().copied())
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

async fn local_tenant() -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")),
        create!(Tenant { name: "maju-jaya", .. }),
    )
    .await
    .unwrap()
}

async fn employee(number: &str) -> Employee {
    common::in_tenant("maju-jaya", async || {
        create!(Employee {
            tenant_id: local_tenant().await.id,
            employee_number: number,
            full_name: "Sari Dewi",
            status: EmployeeStatus::Active,
        })
        .await
        .unwrap()
    })
    .await
}

async fn assets() -> Vec<EmployeeAsset> {
    common::in_tenant("maju-jaya", async || {
        EmployeeAsset::query()
            .order_by(EmployeeAsset::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

async fn entries(action: &str) -> Vec<AuditEvent> {
    common::in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq(action))
            .get()
            .await
            .unwrap()
    })
    .await
}

/// Days from today, as a form sends a date.
fn day(from_today: i64) -> String {
    let today: Date = crate::shared::tenancy::today();

    today.checked_add(from_today.days()).unwrap().to_string()
}

fn laptop<'a>(serial: &'a str, on: &'a str) -> [(&'a str, &'a str); 5] {
    [
        ("kind", "laptop"),
        ("name", "ThinkPad T14"),
        ("serial", serial),
        ("condition", "Baru"),
        ("handed_over_on", on),
    ]
}

#[laravel::test(app = create)]
async fn what_is_handed_over_is_listed_and_audited(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = employee("E-001").await;
    let today = day(0);

    hr.hand_over(&app, &sari, &laptop("SN-1", &today))
        .await
        .assert_redirect_to(format!("/employees/{}", sari.id));

    let held = assets().await.remove(0);
    assert_eq!((held.employee_id, held.serial.as_deref()), (sari.id, Some("SN-1")));
    assert!(held.returned_on.is_none());
    assert_eq!(entries("employee.asset_handed_over").await.len(), 1);

    hr.page(&app, &sari)
        .await
        .assert_inertia()
        .satisfies("assets", |rows: Vec<Value>| {
            rows.len() == 1 && rows[0]["name"] == "ThinkPad T14" && rows[0]["returned_on"] == Value::Null
        });
}

#[laravel::test(app = create)]
async fn one_serial_number_is_not_held_twice_at_once(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let (sari, andi) = (employee("E-001").await, employee("E-002").await);
    let today = day(0);

    hr.hand_over(&app, &sari, &laptop("SN-1", &today))
        .await
        .assert_redirect_to(format!("/employees/{}", sari.id));
    // The same number however it is typed, for whoever asks.
    for (person, serial) in [(&andi, "sn-1"), (&sari, "  SN-1  ")] {
        hr.hand_over(&app, person, &laptop(serial, &today))
            .await
            .assert_redirect_back_with_errors(&["serial"]);
    }
    assert_eq!(assets().await.len(), 1);

    let held = assets().await.remove(0);
    hr.take_back(&app, &sari, &held, &[("returned_on", &today)])
        .await
        .assert_redirect_to(format!("/employees/{}", sari.id));
    hr.hand_over(&app, &andi, &laptop("SN-1", &today))
        .await
        .assert_redirect_to(format!("/employees/{}", andi.id));
    assert_eq!(assets().await.len(), 2);
}

#[laravel::test(app = create)]
async fn a_return_is_recorded_once_and_not_before_the_handover(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = employee("E-001").await;
    let (today, yesterday) = (day(0), day(-1));
    hr.hand_over(&app, &sari, &laptop("SN-1", &today))
        .await
        .assert_redirect_to(format!("/employees/{}", sari.id));
    let held = assets().await.remove(0);

    hr.take_back(&app, &sari, &held, &[("returned_on", &yesterday)])
        .await
        .assert_redirect_back_with_errors(&["returned_on"]);
    hr.take_back(
        &app,
        &sari,
        &held,
        &[("returned_on", &today), ("return_condition", "Layar retak")],
    )
    .await
    .assert_redirect_to(format!("/employees/{}", sari.id));
    hr.take_back(&app, &sari, &held, &[("returned_on", &today)])
        .await
        .assert_redirect_back_with_errors(&["asset"]);

    let back = assets().await.remove(0);
    assert_eq!(back.returned_on.map(|on| on.to_string()), Some(today));
    assert_eq!(back.return_condition.as_deref(), Some("Layar retak"));
    assert_eq!(entries("employee.asset_returned").await.len(), 1);
}

#[laravel::test(app = create)]
async fn what_is_handed_over_needs_a_kind_a_name_and_a_day(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = employee("E-001").await;

    hr.hand_over(&app, &sari, &[("kind", "boat")])
        .await
        .assert_redirect_back_with_errors(&["kind", "name", "handed_over_on"]);

    assert!(assets().await.is_empty());
}

#[laravel::test(app = create)]
async fn handing_over_needs_the_permission_the_tenant_and_the_right_person(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let viewer = Hr::with(&app, &platform, &[permission::EMPLOYEES_VIEW]).await;
    let (sari, andi) = (employee("E-001").await, employee("E-002").await);
    let today = day(0);

    viewer
        .hand_over(&app, &sari, &laptop("SN-1", &today))
        .await
        .assert_forbidden();

    let hr = Hr::with(&app, &platform, &HR).await;
    let mut stale = body(&laptop("SN-1", &today));
    stale[0].1 = tenant_id("sentosa").to_owned();
    app.post(format!("/employees/{}/assets", sari.id))
        .with_cookies_from(&hr.cookies)
        .form(stale)
        .await
        .assert_status(409);
    assert!(assets().await.is_empty());

    hr.hand_over(&app, &sari, &laptop("SN-1", &today))
        .await
        .assert_redirect_to(format!("/employees/{}", sari.id));
    let held = assets().await.remove(0);
    // Sari's laptop is not Andi's to return.
    hr.take_back(&app, &andi, &held, &[("returned_on", &today)])
        .await
        .assert_redirect_back_with_errors(&["asset"]);
    assert!(assets().await[0].returned_on.is_none());
}

#[laravel::test(app = create)]
async fn a_person_sees_what_they_hold_on_their_own_profile(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let budi = Hr::with(&app, &platform, &[permission::SELF_VIEW, permission::EMPLOYEES_UPDATE]).await;
    let own = employee("E-001").await;
    let other = employee("E-002").await;
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        update!(Employee::query().filter(Employee::id.eq(own.id)) { user_id: Some(user.id) })
            .await
            .unwrap();
    })
    .await;
    let today = day(0);
    for (person, serial) in [(&own, "SN-1"), (&other, "SN-2")] {
        budi.hand_over(&app, person, &laptop(serial, &today))
            .await
            .assert_redirect_to(format!("/employees/{}", person.id));
    }

    app.get("/profile")
        .with_cookies_from(&budi.cookies)
        .await
        .assert_inertia()
        .satisfies("assets", |rows: Vec<Value>| {
            rows.len() == 1 && rows[0]["serial"] == "SN-1"
        });
}

async fn inventory() -> Vec<CompanyAsset> {
    common::in_tenant("maju-jaya", async || {
        CompanyAsset::query()
            .order_by(CompanyAsset::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

fn register(app: &Application, hr: &Hr, fields: &[(&str, &str)]) -> TestRequest {
    app.post("/company-assets")
        .with_cookies_from(&hr.cookies)
        .from("/company-assets")
        .form(body(fields))
}

fn change(app: &Application, hr: &Hr, id: u64, fields: &[(&str, &str)]) -> TestRequest {
    app.put(format!("/company-assets/{id}"))
        .with_cookies_from(&hr.cookies)
        .from("/company-assets")
        .form(body(fields))
}

async fn listed(app: &Application, hr: &Hr) -> Vec<Value> {
    let response = app.get("/company-assets").with_cookies_from(&hr.cookies).await;
    response.assert_ok();
    let mut rows = Vec::new();
    response.assert_inertia().satisfies("assets", |kept: Vec<Value>| {
        rows = kept;
        true
    });

    rows
}

#[laravel::test(app = create)]
async fn the_inventory_lists_every_asset_with_its_code_and_who_holds_it(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = employee("E-001").await;

    register(
        &app,
        &hr,
        &[
            ("code", "LPT-07"),
            ("kind", "laptop"),
            ("name", "MacBook Air"),
            ("serial", "MB-1"),
        ],
    )
    .await
    .assert_redirect_to("/company-assets");
    // A code and a serial number each name one thing.
    register(&app, &hr, &[("code", "lpt-07"), ("kind", "laptop"), ("name", "Lain")])
        .await
        .assert_redirect_back_with_errors(&["code"]);
    register(&app, &hr, &[("kind", "laptop"), ("name", "Lain"), ("serial", "mb-1")])
        .await
        .assert_redirect_back_with_errors(&["serial"]);
    // Without a code, one is made up.
    register(&app, &hr, &[("kind", "phone"), ("name", "Pixel")])
        .await
        .assert_redirect_to("/company-assets");

    let rows = listed(&app, &hr).await;
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row["status"] == "available"));
    assert!(rows.iter().any(|row| row["code"] == "LPT-07"));
    assert!(rows.iter().any(|row| row["code"].as_str().unwrap().starts_with("AST-")));

    // Handed over by its code, it is the inventory's thing that goes out.
    hr.hand_over(
        &app,
        &sari,
        &[
            ("code", "LPT-07"),
            ("kind", "other"),
            ("name", "x"),
            ("handed_over_on", &day(0)),
        ],
    )
    .await
    .assert_redirect_to(format!("/employees/{}", sari.id));
    let held = assets().await.remove(0);
    assert_eq!(
        (held.name.as_str(), held.serial.as_deref()),
        ("MacBook Air", Some("MB-1"))
    );
    let row = listed(&app, &hr)
        .await
        .into_iter()
        .find(|row| row["code"] == "LPT-07")
        .unwrap();
    assert_eq!(row["status"], "assigned");
    assert_eq!(row["holder"]["id"], sari.id);
    assert_eq!(entries("employee.asset_registered").await.len(), 2);
}

#[laravel::test(app = create)]
async fn only_what_is_available_is_handed_over_and_a_return_says_its_state(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let (sari, andi) = (employee("E-001").await, employee("E-002").await);
    let today = day(0);
    hr.hand_over(&app, &sari, &laptop("SN-9", &today))
        .await
        .assert_redirect();
    let code = inventory().await[0].code.clone();
    let again = [
        ("code", code.as_str()),
        ("kind", "laptop"),
        ("name", "x"),
        ("handed_over_on", &today),
    ];

    hr.hand_over(&app, &andi, &again)
        .await
        .assert_redirect_back_with_errors(&["code"]);
    let id = inventory().await[0].id;
    // What someone holds changes state only by coming back.
    change(
        &app,
        &hr,
        id,
        &[("kind", "laptop"), ("name", "x"), ("status", "available")],
    )
    .await
    .assert_redirect_back_with_errors(&["status"]);

    let held = assets().await.remove(0);
    hr.take_back(
        &app,
        &sari,
        &held,
        &[("returned_on", &today), ("outcome", "maintenance")],
    )
    .await
    .assert_redirect();
    assert_eq!(inventory().await[0].status, AssetStatus::Maintenance);
    hr.hand_over(&app, &andi, &again)
        .await
        .assert_redirect_back_with_errors(&["code"]);

    change(
        &app,
        &hr,
        id,
        &[("kind", "laptop"), ("name", "ThinkPad T14"), ("status", "available")],
    )
    .await
    .assert_redirect_to("/company-assets");
    hr.hand_over(&app, &andi, &again).await.assert_redirect();
    assert_eq!(inventory().await[0].status, AssetStatus::Assigned);
}

#[laravel::test(app = create)]
async fn the_inventory_needs_permission(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &[permission::EMPLOYEES_VIEW]).await;

    app.get("/company-assets")
        .with_cookies_from(&hr.cookies)
        .await
        .assert_ok();
    register(&app, &hr, &[("kind", "laptop"), ("name", "x")])
        .await
        .assert_forbidden();
    assert!(inventory().await.is_empty());
}

#[laravel::test(app = create)]
async fn someone_still_holding_something_is_not_deleted(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let permissions = [HR[0], HR[1], permission::EMPLOYEES_DELETE];
    let hr = Hr::with(&app, &platform, &permissions).await;
    let sari = employee("E-001").await;
    hr.hand_over(&app, &sari, &laptop("SN-1", &day(0)))
        .await
        .assert_redirect_to(format!("/employees/{}", sari.id));
    let delete = async || {
        app.delete(format!("/employees/{}", sari.id))
            .with_cookies_from(&hr.cookies)
            .from(&format!("/employees/{}", sari.id))
            .form(body(&[("reason", "Data ganda")]))
            .await
    };

    delete().await.assert_redirect_back_with_errors(&["reason"]);

    let held = assets().await.remove(0);
    hr.take_back(&app, &sari, &held, &[("condition", "Baik"), ("returned_on", &day(0))])
        .await
        .assert_redirect_to(format!("/employees/{}", sari.id));
    delete().await.assert_redirect_to("/employees");
}
