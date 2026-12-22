//! What needs attention, and the file of identity numbers, which says on itself that it is secret.

use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::civil::Date;
use serde_json::Value;
use sso_sas::testing::FakePlatform;

use crate::domains::employees::records::{Employee, EmployeeAsset, EmployeeDocument, EmploymentChange, ExportRequest};
use crate::domains::employees::{AssetKind, DocumentKind, EmployeeStatus, EmploymentType, Movement};
use crate::domains::organization::{LineKind, NewLine, manage_reporting, ports as organization};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::notifications::InAppNotification;
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::workforce::{suspends, told_to};
use crate::testing::fixtures::{self as common, create, platform, sign_in, sso_tenant, tenant_id};

const HR: [&str; 4] = [
    permission::EMPLOYEES_VIEW,
    permission::EMPLOYEES_UPDATE,
    permission::EMPLOYEES_EXPORT,
    permission::EMPLOYEES_SENSITIVE,
];

/// Budi, working in Maju Jaya with exactly these permissions.
struct Hr {
    cookies: TestResponse,
}

impl Hr {
    async fn with(app: &Application, platform: &FakePlatform, permissions: &[&str]) -> Self {
        let cookies = sign_in(app, platform, "sub-budi").await;
        app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
        let hr = Self { cookies };
        hr.holds(permissions).await;

        hr
    }

    async fn holds(&self, permissions: &[&str]) {
        common::in_tenant("maju-jaya", async || {
            let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
            let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
            access::sync_access(&user, &local_tenant().await, &[], &permissions)
                .await
                .unwrap();
        })
        .await;
    }

    fn send(&self, app: &Application, method: &str, url: &str, fields: &[(&str, &str)]) -> TestRequest {
        let body: Vec<(String, String)> = std::iter::once(("tenant", tenant_id("maju-jaya")))
            .chain(fields.iter().copied())
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect();
        let request = match method {
            "put" => app.put(url),
            _ => app.post(url),
        };

        request
            .with_cookies_from(&self.cookies)
            .from("/employee-reports")
            .form(body)
    }

    fn ask(&self, app: &Application, fields: &[(&str, &str)]) -> TestRequest {
        self.send(app, "post", "/identity-export-requests", fields)
    }

    fn decide(&self, app: &Application, request: u64, approve: &str) -> TestRequest {
        let url = format!("/identity-export-requests/{request}");

        self.send(app, "put", &url, &[("approve", approve)])
    }

    fn file(&self, app: &Application, request: u64) -> TestRequest {
        app.get(format!("/identity-export-requests/{request}/file"))
            .with_cookies_from(&self.cookies)
    }
}

/// Sari, working in Maju Jaya too, who may approve what Budi asks for.
async fn approver(app: &Application, platform: &FakePlatform, permissions: &[&str]) -> Hr {
    let cookies = sign_in(app, platform, "sub-sari").await;
    app.post("/workspace")
        .with_cookies_from(&cookies)
        .form([("tenant", tenant_id("maju-jaya"))])
        .await
        .assert_redirect();
    app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
        access::sync_access(&user, &local_tenant().await, &[], &permissions)
            .await
            .unwrap();
    })
    .await;

    Hr { cookies }
}

async fn requests() -> Vec<ExportRequest> {
    common::in_tenant("maju-jaya", async || {
        ExportRequest::query()
            .order_by(ExportRequest::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

async fn local_tenant() -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")),
        create!(Tenant { name: "maju-jaya", .. }),
    )
    .await
    .unwrap()
}

async fn employee(number: &str, name: &str, status: EmployeeStatus) -> Employee {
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

/// Days from today.
fn in_days(days: i64) -> Date {
    let today: Date = crate::shared::tenancy::today();

    today.checked_add(days.days()).unwrap()
}

async fn contract_ending(employee: &Employee, days: i64) {
    common::in_tenant("maju-jaya", async || {
        create!(EmploymentChange {
            tenant_id: employee.tenant_id,
            employee_id: employee.id,
            employment_type: EmploymentType::Contract,
            contract_end: Some(in_days(days)),
            effective_date: in_days(-300),
            reason: "Perjanjian",
            recorded_by_sub: "sub-budi",
            applied_at: Some(laravel::now().timestamp()),
        })
        .await
        .unwrap();
    })
    .await;
}

async fn holds_paper(employee: &Employee, kind: DocumentKind) {
    common::in_tenant("maju-jaya", async || {
        create!(EmployeeDocument {
            tenant_id: employee.tenant_id,
            employee_id: employee.id,
            kind: kind,
            name: "berkas.pdf",
            mime: "application/pdf",
            size: 1_u64,
            sha256: "0",
            path: "tenants/x/documents/x",
            uploaded_by_sub: "sub-budi",
        })
        .await
        .unwrap();
    })
    .await;
}

async fn given(employee: &Employee, name: &str) {
    common::in_tenant("maju-jaya", async || {
        create!(EmployeeAsset {
            tenant_id: employee.tenant_id,
            employee_id: employee.id,
            kind: AssetKind::Laptop,
            name: name,
            handed_over_on: in_days(-10),
            recorded_by_sub: "sub-budi",
        })
        .await
        .unwrap();
    })
    .await;
}

async fn exports() -> Vec<AuditEvent> {
    common::in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq("employee.identity_exported"))
            .get()
            .await
            .unwrap()
    })
    .await
}

const PURPOSE: &str = "Pelaporan BPJS bulan ini";

#[laravel::test(app = create)]
async fn asking_needs_both_permissions_the_tenant_and_a_purpose(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let long = "x".repeat(201);

    for purpose in ["", "singkat", long.as_str()] {
        hr.ask(&app, &[("purpose", purpose), ("format", "csv")])
            .await
            .assert_redirect_back_with_errors(&["purpose"]);
    }

    for missing in [permission::EMPLOYEES_SENSITIVE, permission::EMPLOYEES_EXPORT] {
        let rest: Vec<&str> = HR.into_iter().filter(|held| *held != missing).collect();
        hr.holds(&rest).await;
        hr.ask(&app, &[("purpose", PURPOSE), ("format", "csv")])
            .await
            .assert_forbidden();
    }

    hr.holds(&HR).await;
    app.post("/identity-export-requests")
        .with_cookies_from(&hr.cookies)
        .form([
            ("tenant", tenant_id("sentosa")),
            ("purpose", PURPOSE),
            ("format", "csv"),
        ])
        .await
        .assert_status(409);

    assert!(requests().await.is_empty());
}

#[laravel::test(app = create)]
async fn the_file_comes_only_after_someone_else_approves(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = approver(&app, &platform, &HR).await;
    let dewi = employee("E-001", "Sari Dewi", EmployeeStatus::Active).await;
    employee("E-002", "Andi Pratama", EmployeeStatus::Terminated).await;
    app.put(format!("/employees/{}/identity", dewi.id))
        .with_cookies_from(&hr.cookies)
        .form([
            ("tenant", tenant_id("maju-jaya")),
            ("nik", "3174012345678901"),
            ("bank_name", "Bank Contoh"),
            ("bank_account", "1234567890"),
            ("bank_holder", "=HYPERLINK(\"x\")"),
            ("reason", "Melengkapi data"),
        ])
        .await
        .assert_redirect_to(format!("/employees/{}", dewi.id));

    hr.ask(&app, &[("purpose", PURPOSE), ("format", "csv"), ("status", "active")])
        .await
        .assert_redirect_to("/employee-reports");
    let request = requests().await[0].id;
    let told = common::in_tenant("maju-jaya", async || InAppNotification::query().get().await.unwrap()).await;
    assert_eq!(told.len(), 1);
    assert!(told[0].title.contains(PURPOSE) && told[0].user_sub == "sub-sari");

    hr.file(&app, request).await.assert_forbidden();
    hr.decide(&app, request, "1")
        .await
        .assert_redirect_back_with_errors(&["decision"]);
    sari.decide(&app, request, "1").await.assert_redirect();
    assert!(told_to("sub-sari").await.iter().all(|(_, dealt)| *dealt));
    // Only once.
    sari.decide(&app, request, "0")
        .await
        .assert_redirect_back_with_errors(&["decision"]);
    // The file is the one who asked's.
    sari.file(&app, request).await.assert_not_found();

    let file = hr.file(&app, request).await;
    file.assert_ok();
    file.assert_header_contains("content-type", "text/csv");
    file.assert_header_contains("content-disposition", "identitas-maju-jaya-");
    file.assert_header_contains("cache-control", "no-store");
    let text = file.text();
    let first = text.lines().next().unwrap();
    assert!(first.contains("RAHASIA") && first.contains("budi@example.test") && first.contains(PURPOSE));
    assert!(text.contains("3174012345678901") && text.contains("1234567890"));
    // Never a formula when a spreadsheet opens it.
    assert!(text.contains("'=HYPERLINK"));
    assert!(!text.contains("Andi Pratama"));

    let entry = exports().await.remove(0);
    let meta = entry.meta.to_string();
    assert!(meta.contains(PURPOSE) && meta.contains("\"count\":1") && meta.contains("sub-sari"));
    // The trail names the export, never the numbers in it.
    assert!(!meta.contains("3174012345678901"));
}

#[laravel::test(app = create)]
async fn a_refused_or_lapsed_approval_hands_out_nothing(app: Application) {
    app.freeze_time();
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = approver(&app, &platform, &HR).await;
    for _ in 0..2 {
        hr.ask(&app, &[("purpose", PURPOSE), ("format", "xlsx")])
            .await
            .assert_redirect();
    }
    let asked = requests().await;

    sari.decide(&app, asked[0].id, "0").await.assert_redirect();
    hr.file(&app, asked[0].id).await.assert_forbidden();

    sari.decide(&app, asked[1].id, "1").await.assert_redirect();
    app.travel(25.hours());
    let hr = Hr::with(&app, &platform, &HR).await;
    hr.file(&app, asked[1].id).await.assert_status(410);

    assert!(exports().await.is_empty());
}

#[laravel::test(app = create)]
async fn the_report_names_what_needs_attention(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &[permission::EMPLOYEES_VIEW]).await;
    let soon = employee("E-001", "Sari Dewi", EmployeeStatus::Active).await;
    contract_ending(&soon, 60).await;
    let over = employee("E-002", "Andi Pratama", EmployeeStatus::Active).await;
    contract_ending(&over, -3).await;
    let far = employee("E-003", "Rina Marlina", EmployeeStatus::Active).await;
    contract_ending(&far, 120).await;
    holds_paper(&far, DocumentKind::Ktp).await;
    holds_paper(&far, DocumentKind::Contract).await;
    holds_paper(&soon, DocumentKind::Ktp).await;
    let left = employee("E-004", "Dewa Putra", EmployeeStatus::Terminated).await;
    contract_ending(&left, 10).await;
    given(&left, "ThinkPad T14").await;
    // Still working there: what they hold is not owed back.
    given(&far, "iPhone").await;

    app.get("/employee-reports")
        .with_cookies_from(&hr.cookies)
        .await
        .assert_inertia()
        // The one already over comes first.
        .satisfies("contracts", |rows: Vec<Value>| {
            let numbers: Vec<&str> = rows
                .iter()
                .map(|row| row["employee_number"].as_str().unwrap())
                .collect();

            numbers == ["E-002", "E-001"] && rows[0]["days_left"] == -3
        })
        .satisfies("missing_documents", |rows: Vec<Value>| {
            rows.len() == 2
                && rows[0]["employee_number"] == "E-001"
                && rows[0]["missing"] == serde_json::json!(["contract"])
                && rows[1]["missing"] == serde_json::json!(["ktp", "contract"])
        })
        .satisfies("unreturned", |rows: Vec<Value>| {
            rows.len() == 1 && rows[0]["employee_number"] == "E-004" && rows[0]["assets"][0] == "ThinkPad T14"
        });
}

#[laravel::test(app = create)]
async fn the_report_is_for_those_who_may_see_records(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &[permission::SELF_VIEW]).await;

    app.get("/employee-reports")
        .with_cookies_from(&hr.cookies)
        .await
        .assert_forbidden();
}

#[laravel::test(app = create)]
async fn an_ending_contract_names_who_is_responsible_and_what_was_asked(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let manager = employee("E-001", "Bela Putri", EmployeeStatus::Active).await;
    let theirs = employee("E-002", "Dewa Putra", EmployeeStatus::Active).await;
    contract_ending(&theirs, 30).await;
    common::in_tenant("maju-jaya", async || {
        let actor = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        let line = NewLine {
            employee_id: theirs.id,
            manager_id: Some(manager.id),
            kind: LineKind::Primary,
            effective_from: in_days(-30),
            reason: "Susunan tim".to_owned(),
        };
        manage_reporting::add_approved(&organization(), &local_tenant().await, &actor, "sub-lain", line)
            .await
            .unwrap()
            .unwrap();
    })
    .await;
    let report = async || app.get("/employee-reports").with_cookies_from(&hr.cookies).await;

    report()
        .await
        .assert_ok()
        .assert_inertia()
        .equals("contracts.0.manager", "Bela Putri")
        .equals("contracts.0.decision", Value::Null)
        .equals("can.update", true);

    // A change that leaves the end where it is says nothing about the contract.
    hr.send(
        &app,
        "post",
        &format!("/employees/{}/employment-changes", theirs.id),
        &[
            ("movement", "promotion"),
            ("employment_type", "contract"),
            ("effective_date", &in_days(1).to_string()),
            ("contract_end", &in_days(30).to_string()),
            ("reason", "Promosi"),
        ],
    )
    .await
    .assert_redirect();
    report()
        .await
        .assert_ok()
        .assert_inertia()
        .equals("contracts.0.decision", Value::Null);

    hr.send(
        &app,
        "post",
        &format!("/employees/{}/employment-changes", theirs.id),
        &[
            ("movement", "renewal"),
            ("employment_type", "contract"),
            ("effective_date", &in_days(31).to_string()),
            ("contract_end", &in_days(400).to_string()),
            ("reason", "Perpanjangan"),
        ],
    )
    .await
    .assert_redirect();
    report()
        .await
        .assert_inertia()
        .equals("contracts.0.decision.movement", "renewal")
        .equals("contracts.0.decision.approved", false)
        .equals("contracts.0.decision.effective_date", in_days(31).to_string());
}

#[laravel::test(app = create)]
async fn turnover_counts_who_joined_and_who_left(app: Application) {
    app.travel_to("2026-12-14T03:00:00Z".parse::<laravel::time::Timestamp>().unwrap());
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let joined = |id: u64, day: &'static str| async move {
        common::in_tenant("maju-jaya", async || {
            update!(Employee::query().filter(Employee::id.eq(id)) {
                hire_date: Some(day.parse::<Date>().unwrap()),
            })
            .await
            .unwrap();
        })
        .await;
    };
    let stays = employee("E-1", "Tetap", EmployeeStatus::Active).await;
    let new = employee("E-2", "Baru", EmployeeStatus::Active).await;
    let gone = employee("E-3", "Keluar", EmployeeStatus::Resigned).await;
    joined(stays.id, "2024-01-02").await;
    joined(new.id, "2026-12-01").await;
    joined(gone.id, "2024-01-02").await;
    common::in_tenant("maju-jaya", async || {
        create!(EmploymentChange {
            tenant_id: gone.tenant_id,
            employee_id: gone.id,
            movement: Movement::Resignation,
            employment_type: EmploymentType::Permanent,
            effective_date: "2026-12-05".parse::<Date>().unwrap(),
            reason: "Mengundurkan diri",
            recorded_by_sub: "sub-budi",
            applied_at: Some(laravel::now().timestamp()),
        })
        .await
        .unwrap();
    })
    .await;

    let months = app
        .get("/employee-reports")
        .with_cookies_from(&hr.cookies)
        .await
        .assert_ok()
        .assert_inertia()
        .prop("turnover")
        .cloned()
        .unwrap();

    let months = months.as_array().unwrap();
    assert_eq!(months.len(), 12);
    assert_eq!(
        months[11],
        serde_json::json!({ "month": "2026-12", "joined": 1, "left": 1, "headcount": 2, "rate": 50.0 })
    );
}

#[laravel::test(app = create)]
async fn a_request_nobody_else_may_approve_reaches_whoever_manages_access(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    approver(&app, &platform, &[permission::PERMISSIONS_MANAGE]).await;

    hr.ask(&app, &[("purpose", PURPOSE), ("format", "csv"), ("status", "active")])
        .await
        .assert_redirect();

    let told = told_to("sub-sari").await;
    assert_eq!(told.len(), 1);
    assert!(told[0].0.starts_with("Belum ada yang bisa memutuskan"), "{}", told[0].0);
}

async fn grant(sub: &str, permissions: &[&str]) {
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
        let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
        access::sync_access(&user, &local_tenant().await, &[], &permissions)
            .await
            .unwrap();
    })
    .await;
}

/// Dewi works in Maju Jaya, holding nothing yet. Unlike Sari, she does not administer it.
async fn dewi(app: &Application, platform: &FakePlatform) {
    platform
        .person("sub-dewi", "Dewi Lestari", "dewi@example.test")
        .grant("sub-dewi", vec![sso_tenant("maju-jaya", "user")]);
    let cookies = sign_in(app, platform, "sub-dewi").await;
    app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
}

async fn links_of(sub: &str) -> Vec<Option<String>> {
    let sub = sub.to_owned();
    common::in_tenant("maju-jaya", async || {
        InAppNotification::query()
            .filter(InAppNotification::user_sub.eq(sub))
            .order_by(InAppNotification::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|notice| notice.link)
            .collect()
    })
    .await
}

const CSV: [(&str, &str); 3] = [("purpose", PURPOSE), ("format", "csv"), ("status", "active")];

#[laravel::test(app = create)]
async fn someone_who_may_approve_only_since_is_told_of_the_waiting_request(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    dewi(&app, &platform).await;
    hr.ask(&app, &CSV).await.assert_redirect();

    app.command("employees:chase").await.assert_successful();
    assert!(told_to("sub-dewi").await.is_empty());

    grant("sub-dewi", &HR).await;
    app.command("employees:chase").await.assert_successful();
    app.command("employees:chase").await.assert_successful();

    let told = told_to("sub-dewi").await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].0.contains(PURPOSE), "{}", told[0].0);
    assert_eq!(links_of("sub-dewi").await, [Some("/employee-reports".to_owned())]);
    // Whoever asked is not asked to approve it.
    assert!(told_to("sub-budi").await.is_empty());
}

#[laravel::test(app = create)]
async fn whoever_manages_access_is_asked_once_they_take_the_permission(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = approver(&app, &platform, &[permission::PERMISSIONS_MANAGE]).await;
    hr.ask(&app, &CSV).await.assert_redirect();

    grant("sub-sari", &HR).await;
    app.command("employees:chase").await.assert_successful();

    // Told that it was stuck, and now that it is theirs to decide.
    let told = told_to("sub-sari").await;
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(!told[1].0.starts_with("Belum ada"), "{}", told[1].0);
    assert_eq!(
        links_of("sub-sari").await,
        [Some("/people".to_owned()), Some("/employee-reports".to_owned())]
    );

    let request = requests().await[0].id;
    sari.decide(&app, request, "0").await.assert_redirect();

    assert!(told_to("sub-sari").await.iter().all(|(_, dealt)| *dealt));
}

#[laravel::test(app = create)]
async fn a_request_decided_or_no_longer_collectable_is_not_brought_up(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = approver(&app, &platform, &HR).await;
    dewi(&app, &platform).await;
    hr.ask(&app, &CSV).await.assert_redirect();
    let decided = requests().await[0].id;
    sari.decide(&app, decided, "0").await.assert_redirect();
    hr.ask(&app, &CSV).await.assert_redirect();
    // The one who asked may no longer sign in, so there is nobody to hand the file to.
    suspends("sub-budi").await;

    grant("sub-dewi", &HR).await;
    app.command("employees:chase").await.assert_successful();

    assert!(told_to("sub-dewi").await.is_empty());
}

#[laravel::test(app = create)]
async fn the_grant_of_a_report_export_is_none_of_the_identity_files_business(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = approver(&app, &platform, &HR).await;
    let dewi = employee("E-001", "Sari Dewi", EmployeeStatus::Active).await;
    app.put(format!("/employees/{}/identity", dewi.id))
        .with_cookies_from(&hr.cookies)
        .form([
            ("tenant", tenant_id("maju-jaya")),
            ("nik", "3174012345678901"),
            ("reason", "Melengkapi data"),
        ])
        .await
        .assert_redirect();
    // A grant for the file of a report, as the analytics domain writes one: waiting, and one approved.
    let tenant = local_tenant().await;
    let (waiting, approved) = common::in_tenant("maju-jaya", async || {
        let waiting = create!(ExportRequest {
            tenant_id: tenant.id,
            requested_by_sub: "sub-budi",
            purpose: "Rapat",
            format: "csv",
            decision: crate::domains::employees::Decision::Pending,
            kind: "report",
        })
        .await
        .unwrap();
        let approved = create!(ExportRequest {
            tenant_id: tenant.id,
            requested_by_sub: "sub-budi",
            purpose: "Rapat",
            format: "csv",
            decision: crate::domains::employees::Decision::Approved,
            decided_by_sub: Some("sub-sari".to_owned()),
            expires_at: Some(laravel::now().timestamp() + laravel::time::ToSpan::hours(24)),
            kind: "report",
        })
        .await
        .unwrap();

        (waiting.id, approved.id)
    })
    .await;

    // It is not asked after, not listed, not decided, and no file of identity numbers comes of it.
    sari.decide(&app, waiting, "1").await.assert_not_found();
    hr.file(&app, approved).await.assert_not_found();
    app.command("employees:chase").await.assert_successful();
    assert!(told_to("sub-sari").await.is_empty());
    let listed = common::in_tenant("maju-jaya", async || {
        crate::domains::employees::export_identities::listed(&crate::domains::employees::ports(), &tenant)
            .await
            .unwrap()
    })
    .await;
    assert!(listed.is_empty());
    assert!(exports().await.is_empty());
    let rows = requests().await;
    assert_eq!(
        rows.iter()
            .filter(|row| row.decision == crate::domains::employees::Decision::Pending)
            .count(),
        1
    );
    assert!(
        rows.iter()
            .all(|row| row.decided_by_sub.as_deref() != Some("sub-sari") || row.id == approved)
    );
}
