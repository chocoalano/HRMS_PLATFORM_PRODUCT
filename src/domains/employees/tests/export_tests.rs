use crate::testing::fixtures as common;

use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::export_employees as employee_export;
use crate::domains::employees::records::Employee;
use crate::domains::employees::{EmployeeCriteria, EmployeeRepository, Ports, ports};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::files::spreadsheet;
use crate::shared::tenancy::Tenant;
use crate::shared::tenancy::TenantScope;
use calamine::{Data, Reader, Xlsx};
use common::{create, platform, sign_in, tenant_id};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::civil::date;
use sso_sas::testing::FakePlatform;

const EXPORT: &str = permission::EMPLOYEES_EXPORT;
const VIEW: &str = permission::EMPLOYEES_VIEW;
const BOM: char = '\u{FEFF}';

struct Person {
    cookies: TestResponse,
    sub: &'static str,
}

impl Person {
    fn get(&self, app: &Application, uri: impl Into<String>) -> TestRequest {
        app.get(uri.into()).with_cookies_from(&self.cookies)
    }
}

/// Signs in, works in the tenant and has been seen there, so that permissions can be granted.
async fn work_in(app: &Application, platform: &FakePlatform, sub: &'static str, slug: &str) -> Person {
    let cookies = sign_in(app, platform, sub).await;
    if sub == "sub-sari" {
        app.post("/workspace")
            .with_cookies_from(&cookies)
            .form([("tenant", tenant_id(slug))])
            .await
            .assert_redirect();
    }
    app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();

    Person { cookies, sub }
}

async fn local_tenant(slug: &str) -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id(slug)),
        create!(Tenant { name: slug, .. }),
    )
    .await
    .unwrap()
}

/// Replaces what the person holds in the tenant with exactly these permissions.
async fn grant(person: &Person, slug: &str, permissions: &[&str]) {
    common::in_tenant(slug, async || {
        let user = User::first_where(User::sub.eq(person.sub)).await.unwrap().unwrap();
        let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
        access::sync_access(&user, &local_tenant(slug).await, &[], &permissions)
            .await
            .unwrap();
    })
    .await
}

async fn employee(slug: &str, number: &str, name: &str) -> Employee {
    common::in_tenant(slug, async || {
        create!(Employee {
            tenant_id: local_tenant(slug).await.id,
            employee_number: number,
            full_name: name,
        })
        .await
        .unwrap()
    })
    .await
}

async fn employee_in(slug: &str, number: &str, name: &str, department: &str, status: EmployeeStatus) -> Employee {
    common::in_tenant(slug, async || {
        create!(Employee {
            tenant_id: local_tenant(slug).await.id,
            employee_number: number,
            full_name: name,
            department: department,
            status: status,
        })
        .await
        .unwrap()
    })
    .await
}

async fn events() -> Vec<AuditEvent> {
    common::across_tenants(async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq("employee.exported"))
            .order_by(AuditEvent::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

/// The records of a CSV body, BOM removed.
fn records(csv: &str) -> Vec<Vec<String>> {
    let csv = csv.strip_prefix(BOM).expect("the file starts with a BOM");
    csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(csv.as_bytes())
        .records()
        .map(|record| record.unwrap().iter().map(str::to_owned).collect())
        .collect()
}

fn header() -> Vec<String> {
    crate::domains::employees::COLUMNS
        .iter()
        .map(|name| (*name).to_owned())
        .collect()
}

/// A person who may export in Maju Jaya, with the page loaded once.
async fn exporter(app: &Application, platform: &FakePlatform) -> Person {
    let budi = work_in(app, platform, "sub-budi", "maju-jaya").await;
    grant(&budi, "maju-jaya", &[EXPORT]).await;

    budi
}

#[laravel::test(app = create)]
async fn export_requires_permission(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        employee("maju-jaya", "E-001", "Andi Pratama").await;

        budi.get(&app, "/employee-exports?format=csv&purpose=Rekap+audit+internal")
            .await
            .assert_forbidden();
        budi.get(&app, "/employee-exports?purpose=Rekap+audit+internal")
            .await
            .assert_forbidden();

        // Viewing the list is not exporting it.
        grant(&budi, "maju-jaya", &[VIEW]).await;
        budi.get(&app, "/employee-exports?format=csv&purpose=Rekap+audit+internal")
            .await
            .assert_forbidden();

        // The permission is checked before the format is.
        budi.get(&app, "/employee-exports?format=pdf&purpose=Rekap+audit+internal")
            .await
            .assert_forbidden();
        assert!(events().await.is_empty());

        grant(&budi, "maju-jaya", &[EXPORT]).await;
        budi.get(&app, "/employee-exports?format=csv&purpose=Rekap+audit+internal")
            .await
            .assert_ok();
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_guest_is_sent_to_sign_in(app: Application) {
    common::in_tenant("maju-jaya", async || {
        app.get("/employee-exports?format=csv&purpose=Rekap+audit+internal")
            .await
            .assert_redirect_contains("/login");
    })
    .await;
}

#[laravel::test(app = create)]
async fn permission_in_one_tenant_gives_nothing_in_the_other(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[EXPORT]).await;
        employee("sentosa", "S-001", "Orang Sentosa").await;

        app.post("/workspace")
            .with_cookies_from(&sari.cookies)
            .form([("tenant", tenant_id("sentosa"))])
            .await
            .assert_redirect();
        app.get("/dashboard").with_cookies_from(&sari.cookies).await.assert_ok();

        sari.get(&app, "/employee-exports?format=csv&purpose=Rekap+audit+internal")
            .await
            .assert_forbidden();
        sari.get(&app, "/employee-exports?format=xlsx&purpose=Rekap+audit+internal")
            .await
            .assert_forbidden();
        assert!(events().await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn csv_has_header_and_only_the_tenants_active_employees(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        // Sari may export in both tenants, and works in only one at a time.
        grant(&sari, "maju-jaya", &[EXPORT]).await;
        grant(&sari, "sentosa", &[EXPORT]).await;
        create!(Employee {
            tenant_id: local_tenant("maju-jaya").await.id,
            employee_number: "E-002",
            full_name: "Budi Santoso",
            email: "budi@example.test",
            phone: "0812345",
            birth_date: Some(date(1990, 5, 17)),
            gender: "male",
            department: "Keuangan",
            position: "Akuntan",
            hire_date: Some(date(2024, 1, 2)),
            status: EmployeeStatus::Inactive,
            address: "Jl. Merdeka 1",
        })
        .await
        .unwrap();
        employee("maju-jaya", "E-001", "Andi Pratama").await;
        employee("sentosa", "E-001", "Orang Sentosa").await;
        employee("sentosa", "S-777", "Rahasia Sentosa").await;

        let response = sari
            .get(&app, "/employee-exports?format=csv&purpose=Rekap+audit+internal")
            .await;
        response.assert_ok();
        response.assert_header_contains("content-type", "text/csv");
        let text = response.text();
        assert!(text.starts_with(BOM), "the file starts with a BOM");
        assert!(!text.contains("Sentosa"));
        assert_eq!(
            records(&text),
            vec![
                header(),
                [
                    "E-001",
                    "Andi Pratama",
                    "",
                    "",
                    "",
                    "",
                    "",
                    "",
                    "",
                    "active",
                    "",
                    "",
                    ""
                ]
                .map(String::from)
                .to_vec(),
                [
                    "E-002",
                    "Budi Santoso",
                    "budi@example.test",
                    "0812345",
                    "1990-05-17",
                    "male",
                    "Keuangan",
                    "Akuntan",
                    "2024-01-02",
                    "inactive",
                    "Jl. Merdeka 1",
                    "",
                    "",
                ]
                .map(String::from)
                .to_vec(),
            ]
        );

        // The other tenant, once it is the one Sari works in, gives only its own.
        app.post("/workspace")
            .with_cookies_from(&sari.cookies)
            .form([("tenant", tenant_id("sentosa"))])
            .await
            .assert_redirect();
        let other = sari
            .get(&app, "/employee-exports?format=csv&purpose=Rekap+audit+internal")
            .await;
        other.assert_ok();
        let other = records(&other.text());
        assert_eq!(other.len(), 3);
        assert!(other.iter().all(|row| !row.contains(&"Andi Pratama".to_owned())));
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_file_is_named_and_typed_for_its_format(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = exporter(&app, &platform).await;
        employee("maju-jaya", "E-001", "Andi Pratama").await;
        let today = crate::shared::tenancy::today().strftime("%Y%m%d");

        let csv = budi
            .get(&app, "/employee-exports?format=csv&purpose=Rekap+audit+internal")
            .await;
        csv.assert_ok()
            .assert_download(&format!("karyawan-maju-jaya-{today}.csv"));
        csv.assert_header_contains("content-type", "text/csv");

        let xlsx = budi
            .get(&app, "/employee-exports?format=xlsx&purpose=Rekap+audit+internal")
            .await;
        xlsx.assert_ok()
            .assert_download(&format!("karyawan-maju-jaya-{today}.xlsx"));
        xlsx.assert_header(
            "content-type",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        );
        assert!(xlsx.text().starts_with("PK"), "an xlsx file is a zip archive");

        // No format asked for means a spreadsheet.
        let default = budi.get(&app, "/employee-exports?purpose=Rekap+audit+internal").await;
        default
            .assert_ok()
            .assert_download(&format!("karyawan-maju-jaya-{today}.xlsx"));
    })
    .await;
}

#[laravel::test(app = create)]
async fn export_follows_the_list_filters(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = exporter(&app, &platform).await;
        employee_in("maju-jaya", "E-1", "Satu", "Keuangan", EmployeeStatus::Active).await;
        employee_in("maju-jaya", "E-2", "Dua", "Keuangan", EmployeeStatus::Inactive).await;
        employee_in("maju-jaya", "E-3", "Tiga", "Produksi", EmployeeStatus::Active).await;
        employee_in("maju-jaya", "E-4", "Empat", "Keuangan", EmployeeStatus::Terminated).await;

        let numbers = |uri: &'static str| {
            let (app, budi) = (&app, &budi);
            async move {
                let response = budi.get(app, uri).await;
                response.assert_ok();
                records(&response.text())
                    .into_iter()
                    .skip(1)
                    .map(|row| row[0].clone())
                    .collect::<Vec<_>>()
            }
        };

        assert_eq!(
            numbers("/employee-exports?format=csv&purpose=Rekap+audit+internal").await,
            ["E-1", "E-2", "E-3", "E-4"]
        );
        assert_eq!(
            numbers("/employee-exports?format=csv&status=active&purpose=Rekap+audit+internal").await,
            ["E-1", "E-3"]
        );
        assert_eq!(
            numbers("/employee-exports?format=csv&department=Keuangan&purpose=Rekap+audit+internal").await,
            ["E-1", "E-2", "E-4"]
        );
        assert_eq!(
            numbers("/employee-exports?format=csv&department=keuangan&purpose=Rekap+audit+internal").await,
            ["E-1", "E-2", "E-4"]
        );
        assert_eq!(
            numbers("/employee-exports?format=csv&department=Keuangan&status=active&purpose=Rekap+audit+internal")
                .await,
            ["E-1"]
        );
        assert_eq!(
            numbers("/employee-exports?format=csv&q=tiga&purpose=Rekap+audit+internal").await,
            ["E-3"]
        );
        // The list's page number does not cut an export short.
        assert_eq!(
            numbers("/employee-exports?format=csv&page=2&purpose=Rekap+audit+internal").await,
            ["E-1", "E-2", "E-3", "E-4"]
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn soft_deleted_employees_are_excluded(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = exporter(&app, &platform).await;
        employee("maju-jaya", "E-1", "Satu").await;
        let mut gone = employee("maju-jaya", "E-2", "Dihapus").await;
        update!(gone {
            deleted_at: laravel::now().timestamp()
        })
        .await
        .unwrap();

        let response = budi
            .get(&app, "/employee-exports?format=csv&purpose=Rekap+audit+internal")
            .await;
        response.assert_ok();
        assert_eq!(records(&response.text()).len(), 2);
        response.assert_dont_see("Dihapus");
    })
    .await;
}

#[laravel::test(app = create)]
async fn csv_keeps_commas_quotes_and_newlines_in_a_name(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = exporter(&app, &platform).await;
        let name = "Andi, \"Si Kecil\"\nPratama";
        employee("maju-jaya", "E-1", name).await;

        let response = budi
            .get(&app, "/employee-exports?format=csv&purpose=Rekap+audit+internal")
            .await;
        response.assert_ok();
        let rows = records(&response.text());
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1][1], name);
    })
    .await;
}

#[laravel::test(app = create)]
async fn formula_cells_are_neutralised(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = exporter(&app, &platform).await;
        employee("maju-jaya", "E-1", "=HYPERLINK(\"x\")").await;
        employee("maju-jaya", "E-2", "+1").await;
        employee("maju-jaya", "E-3", "-1").await;
        employee("maju-jaya", "E-4", "@SUM(A1)").await;
        employee("maju-jaya", "E-5", "Andi Pratama").await;
        create!(Employee {
            tenant_id: local_tenant("maju-jaya").await.id,
            employee_number: "E-6",
            full_name: "Telepon",
            phone: "0812345",
            address: "\t=cmd",
        })
        .await
        .unwrap();

        let response = budi
            .get(&app, "/employee-exports?format=csv&purpose=Rekap+audit+internal")
            .await;
        response.assert_ok();
        let rows = records(&response.text());
        let names: Vec<&str> = rows.iter().skip(1).map(|row| row[1].as_str()).collect();
        assert_eq!(
            names,
            [
                "'=HYPERLINK(\"x\")",
                "'+1",
                "'-1",
                "'@SUM(A1)",
                "Andi Pratama",
                "Telepon"
            ]
        );
        // What is not at risk is left alone.
        assert_eq!(rows[6][3], "0812345");
        // Split at the tab too, `=cmd` would start a cell of its own.
        assert_eq!(rows[6][10], "'\t'=cmd");
    })
    .await;
}

#[laravel::test(app = create)]
async fn unknown_format_is_422(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = exporter(&app, &platform).await;
        employee("maju-jaya", "E-1", "Satu").await;

        for uri in [
            "/employee-exports?format=docx&purpose=Rekap+audit+internal",
            "/employee-exports?format=CSV%20&purpose=Rekap+audit+internal",
            "/employee-exports?format=xls&purpose=Rekap+audit+internal",
            "/employee-exports?format=CSV&purpose=Rekap+audit+internal",
        ] {
            budi.get(&app, uri).await.assert_unprocessable();
        }
        assert!(events().await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn export_is_audited(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = exporter(&app, &platform).await;
        employee_in("maju-jaya", "E-1", "Satu", "Keuangan", EmployeeStatus::Active).await;
        employee_in("maju-jaya", "E-2", "Dua", "Keuangan", EmployeeStatus::Inactive).await;
        employee_in("sentosa", "E-1", "Orang Sentosa", "Keuangan", EmployeeStatus::Active).await;

        budi.get(
            &app,
            "/employee-exports?format=csv&status=active&department=Keuangan&q=sat&page=3&purpose=Rekap+audit+internal",
        )
        .await
        .assert_ok();
        budi.get(&app, "/employee-exports?purpose=Rekap+audit+internal").await.assert_ok();

        let events = events().await;
        assert_eq!(events.len(), 2);
        let tenant = local_tenant("maju-jaya").await;
        let budi_id = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap().id;
        assert!(events.iter().all(|event| event.tenant_id == tenant.id));
        assert!(events.iter().all(|event| event.actor_user_id == Some(budi_id)));
        assert_eq!(events[0].subject.as_deref(), Some("employees"));
        assert_eq!(
            events[0].meta.0,
            serde_json::json!({
                "format": "csv",
                "count": 1,
                "filters": { "q": "sat", "status": "active", "department": "Keuangan" },
                "purpose": "Rekap audit internal",
                "columns": ["employee_number", "full_name", "email", "phone", "birth_date", "gender", "department", "position", "hire_date", "status", "address", "employment_type", "contract_end"],
            })
        );
        assert_eq!(
            events[1].meta.0,
            serde_json::json!({
                "format": "xlsx",
                "count": 2,
                "filters": {},
                "purpose": "Rekap audit internal",
                "columns": ["employee_number", "full_name", "email", "phone", "birth_date", "gender", "department", "position", "hire_date", "status", "address", "employment_type", "contract_end"],
            })
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_failed_audit_hands_out_no_file(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = exporter(&app, &platform).await;
        employee("maju-jaya", "E-1", "Satu").await;
        common::break_audit("maju-jaya", true);

        let response = budi
            .get(&app, "/employee-exports?format=csv&purpose=Rekap+audit+internal")
            .await;
        response.assert_server_error();
        response.assert_dont_see("Satu");
        response.assert_header_missing("content-disposition");
    })
    .await;
}

#[laravel::test(app = create)]
async fn xlsx_opens_with_the_same_rows(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = exporter(&app, &platform).await;
        let tenant_id = local_tenant("maju-jaya").await.id;
        create!(Employee {
            tenant_id: tenant_id,
            employee_number: "E-1",
            full_name: "Andi, \"Si Kecil\"\nPratama",
            email: "andi@example.test",
            phone: "0812345",
            birth_date: Some(date(1990, 5, 17)),
            hire_date: Some(date(2024, 1, 2)),
            status: EmployeeStatus::Terminated,
            address: "=1+1",
        })
        .await
        .unwrap();
        employee("maju-jaya", "E-2", "+62 Orang").await;
        budi.get(&app, "/employee-exports?format=xlsx&purpose=Rekap+audit+internal")
            .await
            .assert_ok();

        // The response body cannot be read back as bytes, so the file is made the way the handler makes it.
        let tenant = local_tenant("maju-jaya").await;
        let employees = ports()
            .employees()
            .matching(TenantScope::of(&tenant), &EmployeeCriteria::default())
            .await
            .unwrap();
        let rows = employee_export::rows(&employees, &Default::default());
        let bytes = spreadsheet::xlsx_bytes(&rows).unwrap();
        assert!(bytes.starts_with(b"PK"));

        let mut workbook: Xlsx<_> = calamine::open_workbook_from_rs(std::io::Cursor::new(bytes)).unwrap();
        let sheet = workbook.worksheet_range_at(0).unwrap().unwrap();
        let read: Vec<Vec<String>> = sheet
            .rows()
            .map(|row| {
                row.iter()
                    .map(|cell| match cell {
                        Data::String(text) => text.clone(),
                        Data::Empty => String::new(),
                        other => panic!("every cell is text, found {other:?}"),
                    })
                    .collect()
            })
            .collect();

        assert_eq!(read.len(), 3);
        assert_eq!(read[0], header());
        assert_eq!(read[1][1], "Andi, \"Si Kecil\"\nPratama");
        assert_eq!(read[1][4], "1990-05-17");
        assert_eq!(read[1][9], "terminated");
        // A formula is text in the file, and it is neutralised as in the CSV.
        assert_eq!(read[1][10], "'=1+1");
        assert_eq!(read[2][1], "'+62 Orang");
        assert_eq!(read, rows);
    })
    .await;
}

#[test]
fn safe_cell_prefixes_only_what_a_spreadsheet_would_run() {
    for risky in ["=1+1", "+62812", "-1", "@SUM(A1)", "\tx", "\rx"] {
        assert_eq!(spreadsheet::safe_cell(risky), format!("'{risky}"));
    }
    for plain in [
        "",
        "Andi",
        "0812345",
        "2024-01-02",
        "a=b",
        "x+y",
        " =x",
        "'=x",
        "active",
        "Jl. Merdeka 1",
    ] {
        assert_eq!(spreadsheet::safe_cell(plain), plain);
    }
}

#[test]
fn csv_bytes_start_with_a_bom_and_quote_what_needs_it() {
    let rows = vec![
        vec!["a".to_owned(), "b,c".to_owned()],
        vec!["d\"e".to_owned(), "f\ng".to_owned()],
    ];
    let bytes = spreadsheet::csv_bytes(&rows).unwrap();

    assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
    assert_eq!(
        String::from_utf8(bytes).unwrap(),
        format!("{BOM}a,\"b,c\"\n\"d\"\"e\",\"f\ng\"\n")
    );
}

#[laravel::test(app = create)]
async fn an_export_says_what_it_is_for_and_holds_only_the_columns_asked(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = exporter(&app, &platform).await;
        employee_in("maju-jaya", "E-1", "Satu", "Keuangan", EmployeeStatus::Active).await;

        for refused in [
            "/employee-exports?format=csv",
            "/employee-exports?format=csv&purpose=singkat",
            "/employee-exports?format=csv&purpose=Rekap+audit+internal&columns=employee_number,nik",
            "/employee-exports?format=csv&purpose=Rekap+audit+internal&columns=,",
        ] {
            budi.get(&app, refused).await.assert_status(422);
        }
        assert!(events().await.is_empty());

        // In the order of the file, whatever order they were asked in.
        let csv = budi
            .get(
                &app,
                "/employee-exports?format=csv&purpose=Rekap+audit+internal&columns=department,employee_number",
            )
            .await;
        csv.assert_ok();
        assert_eq!(
            records(&csv.text()),
            [["employee_number", "department"], ["E-1", "Keuangan"]]
        );
        assert_eq!(
            events().await[0].meta.0["columns"],
            serde_json::json!(["employee_number", "department"])
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_pdf_says_on_every_page_that_it_is_secret_who_took_it_and_why(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = exporter(&app, &platform).await;
        for number in 0..60 {
            employee_in(
                "maju-jaya",
                &format!("E-{number}"),
                "Satu",
                "Keuangan",
                EmployeeStatus::Active,
            )
            .await;
        }

        let pdf = budi
            .get(&app, "/employee-exports?format=pdf&purpose=Rekap+audit+internal")
            .await;

        pdf.assert_ok();
        pdf.assert_header_contains("content-type", "application/pdf");
        pdf.assert_header_contains("content-disposition", ".pdf");
        let text = pdf.text();
        assert!(text.starts_with("%PDF-1.4"));
        assert!(text.contains("E-59"));
        let pages = text.matches("/Type /Page ").count();
        assert!(pages > 1);
        assert_eq!(text.matches("RAHASIA").count(), pages);
        assert_eq!(text.matches("Rekap audit internal").count(), pages);
    })
    .await;
}

/// Excel set to Indonesian splits a CSV at `;`, so what follows one starts a cell of its own.
#[test]
fn a_formula_cannot_start_a_cell_after_a_separator_and_reads_back_as_typed() {
    for risky in [
        "x;=1+1",
        "x;=cmd|' /C calc'!A0;y",
        "Jl. A;+62",
        "a\n=1",
        "a\t@b",
        "a;; -1",
        "x;\"=1+1\"",
    ] {
        let safe = spreadsheet::safe_cell(risky);
        let opened: Vec<&str> = safe.split([';', '\t', '\n', '\r']).collect();
        assert!(
            opened
                .iter()
                .all(|cell| !cell.trim_start_matches(['"', ' ']).starts_with(['=', '+', '-', '@'])),
            "{risky:?} became {safe:?}"
        );
        let bytes = spreadsheet::csv_bytes(&[vec!["address".to_owned()], vec![safe]]).unwrap();
        let read = spreadsheet::read_rows(&bytes, "karyawan.csv").unwrap();
        assert_eq!(read[1].cells[0], risky);
    }
    for plain in ["Jl. A; Blok 2", "a;'b", "satu\ndua"] {
        assert_eq!(spreadsheet::safe_cell(plain), plain);
    }
}
