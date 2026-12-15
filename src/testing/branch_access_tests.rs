//! Someone restricted to a branch, holding every permission, is shown nobody outside it anywhere.

use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::workforce::{joins, reports_to};
use crate::testing::fixtures::{self as common, add_branch, create, platform, sign_in, tenant_id};

/// Nobody else is called anything like it, so finding it anywhere is a leak.
const HIDDEN: &str = "Zulkarnain";
const SEEN: &str = "Budiman";

async fn local_tenant() -> Tenant {
    Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")))
        .await
        .unwrap()
        .unwrap()
}

/// Signs in as someone holding the permissions, in Maju Jaya.
async fn person(app: &Application, platform: &FakePlatform, sub: &str, permissions: &[&str]) -> TestResponse {
    let cookies = sign_in(app, platform, sub).await;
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
        let names: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
        access::sync_access(&user, &local_tenant().await, &[], &names)
            .await
            .unwrap();
    })
    .await;

    cookies
}

async fn account(sub: &str) -> u64 {
    User::first_where(User::sub.eq(sub)).await.unwrap().unwrap().id
}

async fn employee(number: &str, name: &str, branch: u64, department: &str, sub: Option<&str>) -> u64 {
    let tenant = local_tenant().await;
    let user = match sub {
        Some(sub) => Some(account(sub).await),
        None => None,
    };
    common::in_tenant("maju-jaya", async || {
        let row = create!(Employee {
            tenant_id: tenant.id,
            employee_number: number.to_owned(),
            full_name: name.to_owned(),
            status: EmployeeStatus::Active,
        })
        .await
        .unwrap();
        update!(Employee::query().filter(Employee::id.eq(row.id)) {
            branch_id: Some(branch),
            department: Some(department.to_owned()),
            user_id: user,
        })
        .await
        .unwrap();

        row.id
    })
    .await
}

fn post(app: &Application, cookies: &TestResponse, path: &str, body: &Value) -> TestRequest {
    let mut fields = vec![("tenant".to_owned(), tenant_id("maju-jaya").to_owned())];
    for (name, value) in body.as_object().unwrap() {
        let text = |value: &Value| value.as_str().map_or_else(|| value.to_string(), str::to_owned);
        match value {
            Value::Array(items) => fields.extend(items.iter().map(|item| (format!("{name}[]"), text(item)))),
            other => fields.push((name.clone(), text(other))),
        }
    }

    app.post(path)
        .with_cookies_from(cookies)
        .from("/dashboard")
        .form(fields)
}

async fn get(app: &Application, cookies: &TestResponse, path: &str) -> TestResponse {
    app.get(path).with_cookies_from(cookies).await
}

/// Every page and file a signed-in person can ask for without naming a record.
const PAGES: [&str; 31] = [
    "/dashboard",
    "/notifications",
    "/employees",
    "/employees?search=Zulkarnain",
    "/company-assets",
    "/employee-exports",
    "/employee-reports",
    "/employee-access-logs",
    "/employee-reconciliations",
    "/employee-imports/create",
    "/organization",
    "/organization/chart",
    "/organization/reports",
    "/team",
    "/employment-approvals",
    "/approvals",
    "/time-off",
    "/time-off/calendar",
    "/time-off/admin",
    "/overtime",
    "/payroll",
    "/payroll/export",
    "/attendance",
    "/attendance/approvals",
    "/attendance/swaps",
    "/attendance/reports",
    "/attendance/setup",
    "/attendance/roster",
    "/people",
    "/document-templates",
    "/profile",
];

/// The whole application with a restricted person, someone of their branch, and someone outside it.
struct Company {
    hr: TestResponse,
    andi: TestResponse,
    hidden: u64,
}

async fn company(app: &Application, platform: &FakePlatform) -> Company {
    platform
        .person("sub-andi", "Andi Pratama", "sub-andi@example.test")
        .grant("sub-andi", vec![common::sso_tenant("maju-jaya", "user")]);
    platform
        .person("sub-zul", "Zulkarnain", "sub-zul@example.test")
        .grant("sub-zul", vec![common::sso_tenant("maju-jaya", "user")]);
    let west = add_branch("maju-jaya", "MAJU", "Cabang Barat", false);
    let east = add_branch("maju-jaya", "MAJU", "Cabang Timur", false);
    let hr = person(app, platform, "sub-sari", &permission::ALL).await;
    let andi = person(app, platform, "sub-andi", &permission::ALL).await;
    person(app, platform, "sub-zul", &[permission::SELF_VIEW]).await;
    employee("E-1", "Andi Pratama", west, "Gudang", Some("sub-andi")).await;
    employee("E-2", SEEN, west, "Gudang", None).await;
    let hidden = employee("E-3", "Zulkarnain Rahasia", east, "Keuangan", Some("sub-zul")).await;
    let user = account("sub-andi").await;
    app.put(format!("/people/{user}/branches"))
        .with_cookies_from(&hr)
        .from("/people")
        .form([("tenant", tenant_id("maju-jaya")), ("branch_ids[]", &west.to_string())])
        .await
        .assert_redirect_back_without_errors();

    Company { hr, andi, hidden }
}

/// Things the hidden person has that could surface somewhere.
async fn footprints(app: &Application, platform: &FakePlatform, company: &Company) {
    let zul = sign_in(app, platform, "sub-zul").await;
    let done = |response: TestResponse| {
        response.assert_redirect().assert_session_missing("errors");
    };
    let roster = |shift: &str| {
        json!({ "employee_ids": [company.hidden], "from": "2026-12-14", "to": "2026-12-20",
            "weekdays": [1, 2, 3, 4, 5], "shift": shift })
    };
    post(app, &company.hr, "/attendance/roster", &roster("off"))
        .await
        .assert_redirect();
    done(post(app, &company.hr, "/time-off/default-types", &json!({})).await);
    let page = get(app, &zul, "/time-off").await;
    let kind = page
        .assert_ok()
        .assert_inertia()
        .prop("types")
        .and_then(Value::as_array)
        .and_then(|types| {
            types
                .iter()
                .find(|one| one["has_balance"] == false && one["needs_attachment"] == false)
        })
        .and_then(|one| one["id"].as_u64())
        .expect("a kind of leave that needs no balance");
    let leave = json!({ "leave_type_id": kind, "starts_on": "2026-12-21", "ends_on": "2026-12-21",
        "reason": "Urusan keluarga" });
    done(post(app, &zul, "/time-off/requests", &leave).await);
    let overtime = json!({ "work_date": "2026-12-15", "starts": "18:00", "ends": "20:00", "reason": "Tutup buku" });
    done(post(app, &zul, "/overtime/requests", &overtime).await);
    let line = json!({ "employee_id": company.hidden, "kind": "primary", "effective_from": "2026-12-14",
        "reason": "Penempatan" });
    done(post(app, &company.hr, "/organization/reporting-lines", &line).await);
    let correction = json!({ "work_date": "2026-12-11", "clock_in": "08:00", "clock_out": "17:00",
        "reason": "Lupa absen" });
    done(post(app, &zul, "/attendance/corrections", &correction).await);
}

#[laravel::test(app = create)]
async fn nobody_outside_the_branch_appears_on_any_page(app: Application) {
    app.travel_to("2026-12-14T03:00:00Z".parse::<laravel::time::Timestamp>().unwrap());
    let platform = platform();
    let _fake = platform.serve();
    let company = company(&app, &platform).await;
    footprints(&app, &platform, &company).await;

    let mut leaks = Vec::new();
    for path in PAGES {
        let response = get(&app, &company.andi, path).await;
        let status = response.status().as_u16();
        assert!([200, 302, 303, 403, 404].contains(&status), "{path} answered {status}");
        // The search box repeats what was typed; the name's other half is what gives it away.
        if response.text().contains("Rahasia") || (!path.contains("search") && response.text().contains(HIDDEN)) {
            leaks.push(path);
        }
    }
    assert!(leaks.is_empty(), "shown on {leaks:?}");

    let listed = get(&app, &company.andi, "/employees").await;
    assert!(listed.text().contains(SEEN));
    assert!(get(&app, &company.hr, "/employees").await.text().contains(HIDDEN));
    for path in ["/employees/{id}", "/employees/{id}/identity/edit"] {
        let status = get(&app, &company.andi, &path.replace("{id}", &company.hidden.to_string()))
            .await
            .status()
            .as_u16();
        assert!([403, 404].contains(&status), "{path} answered {status}");
    }
}

/// The id and branch of the record with this number.
async fn record(number: &str) -> (u64, u64) {
    common::in_tenant("maju-jaya", async || {
        let row = Employee::query()
            .filter(Employee::employee_number.eq(number))
            .sole()
            .await
            .unwrap();

        (row.id, row.branch_id.unwrap())
    })
    .await
}

/// What an approver reads beside a request names others: team mates who are away, and whoever
/// answers an earlier turn.
#[laravel::test(app = create)]
async fn what_an_approver_reads_names_nobody_outside_the_branch(app: Application) {
    app.travel_to("2026-12-14T03:00:00Z".parse::<laravel::time::Timestamp>().unwrap());
    let platform = platform();
    joins(&platform, "sub-citra", "Citra Dewi");
    let _fake = platform.serve();
    let company = company(&app, &platform).await;
    let budi = person(&app, &platform, "sub-budi", &[permission::SELF_VIEW]).await;
    let citra = person(&app, &platform, "sub-citra", &[permission::SELF_VIEW]).await;
    let zul = sign_in(&app, &platform, "sub-zul").await;
    let (manager, west) = record("E-2").await;
    let budi_id = employee("E-4", "Budi Santoso", west, "Gudang", Some("sub-budi")).await;
    let citra_id = employee("E-5", "Citra Dewi", west, "Gudang", Some("sub-citra")).await;
    // Budi shares a manager with the hidden person; Citra reports to them.
    reports_to(budi_id, manager).await;
    reports_to(company.hidden, manager).await;
    reports_to(citra_id, company.hidden).await;
    post(&app, &company.hr, "/time-off/default-types", &json!({}))
        .await
        .assert_redirect();
    let kind = get(&app, &zul, "/time-off")
        .await
        .assert_inertia()
        .prop("types")
        .and_then(Value::as_array)
        .and_then(|types| {
            types
                .iter()
                .find(|one| one["has_balance"] == false && one["needs_attachment"] == false)
        })
        .and_then(|one| one["id"].as_u64())
        .expect("a kind of leave that needs no balance");
    let leave = json!({ "leave_type_id": kind, "starts_on": "2026-12-21", "ends_on": "2026-12-21",
        "reason": "Urusan keluarga" });
    for who in [&zul, &budi, &citra] {
        post(&app, who, "/time-off/requests", &leave)
            .await
            .assert_redirect()
            .assert_session_missing("errors");
    }

    let restricted = get(&app, &company.andi, "/approvals").await;
    let restricted = restricted.text();
    assert!(restricted.contains("Budi Santoso") && restricted.contains("Citra Dewi"));
    assert!(!restricted.contains(HIDDEN), "the hidden person is named");
    assert!(restricted.contains("1 orang di cabang lain"));
    assert!(get(&app, &company.hr, "/approvals").await.text().contains(HIDDEN));
}

#[laravel::test(app = create)]
async fn company_wide_settings_are_closed_to_someone_restricted(app: Application) {
    app.travel_to("2026-12-14T03:00:00Z".parse::<laravel::time::Timestamp>().unwrap());
    let platform = platform();
    let _fake = platform.serve();
    let company = company(&app, &platform).await;

    for path in ["/people", "/payroll", "/attendance/setup", "/employee-access-logs"] {
        get(&app, &company.andi, path).await.assert_forbidden();
    }
    for (path, body) in [
        ("/attendance/shifts", json!({})),
        ("/time-off/types", json!({})),
        ("/time-off/collective-days", json!({})),
        ("/organization/departments", json!({})),
    ] {
        post(&app, &company.andi, path, &body).await.assert_forbidden();
    }
    for path in ["/attendance/setup/retention", "/employee-reports/retention"] {
        app.put(path)
            .with_cookies_from(&company.andi)
            .from("/dashboard")
            .form([("tenant", tenant_id("maju-jaya")), ("years", "10")])
            .await
            .assert_forbidden();
    }
    // Putting someone outside the branch on the roster is refused.
    let fill = json!({ "employee_ids": [company.hidden], "from": "2026-12-14", "to": "2026-12-14",
        "weekdays": [1], "shift": "off" });
    let status = post(&app, &company.andi, "/attendance/roster", &fill)
        .await
        .status()
        .as_u16();
    assert!(status == 403 || status == 404, "{status}");
}

#[laravel::test(app = create)]
async fn nobody_outside_the_branch_can_be_changed(app: Application) {
    app.travel_to("2026-12-14T03:00:00Z".parse::<laravel::time::Timestamp>().unwrap());
    let platform = platform();
    let _fake = platform.serve();
    let company = company(&app, &platform).await;
    let andi = &company.andi;

    let line = json!({ "employee_id": company.hidden, "kind": "primary", "effective_from": "2026-12-14",
        "reason": "Penempatan" });
    post(&app, andi, "/organization/reporting-lines", &line)
        .await
        .assert_not_found();
    let grant = json!({ "leave_type_id": 1, "employee_ids": [company.hidden], "days": 1 });
    post(&app, &company.hr, "/time-off/default-types", &json!({}))
        .await
        .assert_redirect();
    post(&app, andi, "/time-off/grants", &grant)
        .await
        .assert_session_present("errors");
}

#[laravel::test(app = create)]
async fn someone_added_by_a_restricted_person_joins_their_branch(app: Application) {
    app.travel_to("2026-12-14T03:00:00Z".parse::<laravel::time::Timestamp>().unwrap());
    let platform = platform();
    let _fake = platform.serve();
    let company = company(&app, &platform).await;

    let new = json!({ "employee_number": "E-9", "full_name": "Citra Lestari", "status": "active",
        "email": "citra@example.test" });
    post(&app, &company.andi, "/employees", &new)
        .await
        .assert_redirect()
        .assert_session_missing("errors");

    assert!(
        get(&app, &company.andi, "/employees")
            .await
            .text()
            .contains("Citra Lestari")
    );
}
