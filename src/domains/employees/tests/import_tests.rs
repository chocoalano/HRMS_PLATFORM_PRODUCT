use crate::testing::fixtures as common;

use std::io::{Cursor, Write};
use std::time::{Duration, Instant};

use crate::domains::employees::AccessStatus;
use crate::domains::employees::COLUMNS;
use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::RevokeAccess;
use crate::domains::employees::export_employees as employee_export;
use crate::domains::employees::import_employees::{self, MAX_ROWS, Outcome, RowError};
use crate::domains::employees::ports;
use crate::domains::employees::records::Employee;
use crate::domains::employees::records::EmployeeAccess;
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::events::OutboxEvent;
use crate::shared::files::spreadsheet::{self, SheetRow};
use crate::shared::tenancy::Tenant;
use crate::shared::tenancy::TenantUser;
use common::{create, platform, sign_in, tenant_id};
use laravel::http::client::Attachment;
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::civil::date;
use rust_xlsxwriter::{Format, Workbook};
use serde_json::json;
use sso_sas::testing::FakePlatform;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const IMPORT: &str = permission::EMPLOYEES_IMPORT;
const VIEW: &str = permission::EMPLOYEES_VIEW;
const CREATE: &str = permission::EMPLOYEES_CREATE;
const BOM: char = '\u{FEFF}';
const HEADER: &str =
    "employee_number,full_name,email,phone,birth_date,gender,department,position,hire_date,status,address";
const DELETED_NUMBER: &str = "Nomor karyawan dipakai karyawan yang sudah dihapus.";

struct Person {
    cookies: TestResponse,
    sub: &'static str,
}

impl Person {
    fn get(&self, app: &Application, uri: &str) -> TestRequest {
        app.get(uri).with_cookies_from(&self.cookies)
    }

    /// Sends a file the way the import page does, for the tenant the page was opened for.
    fn upload(&self, app: &Application, opened_for: &str, name: &str, bytes: Vec<u8>) -> TestRequest {
        app.post("/employee-imports")
            .with_cookies_from(&self.cookies)
            .from("/employee-imports/create")
            .attach("file", Attachment::from_data(bytes, name))
            .form([("tenant", opened_for)])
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

async fn user(sub: &str) -> User {
    User::first_where(User::sub.eq(sub)).await.unwrap().unwrap()
}

/// Replaces what the person holds in the tenant with exactly these permissions.
async fn grant(person: &Person, slug: &str, permissions: &[&str]) {
    common::in_tenant(slug, async || {
        let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
        access::sync_access(&user(person.sub).await, &local_tenant(slug).await, &[], &permissions)
            .await
            .unwrap();
    })
    .await
}

/// A person who may import in Maju Jaya and see the list the import leads to.
async fn importer(app: &Application, platform: &FakePlatform) -> Person {
    let budi = work_in(app, platform, "sub-budi", "maju-jaya").await;
    grant(&budi, "maju-jaya", &[IMPORT, VIEW]).await;

    budi
}

/// Whoever runs an import in the direct tests.
async fn hr_officer() -> User {
    create!(User {
        sub: "sub-hr",
        name: "Petugas HR",
        email: "hr@example.test",
        email_verified: true,
    })
    .await
    .unwrap()
}

/// Someone with an account who has been seen in the tenant.
async fn member(slug: &str, sub: &str, email: &str) -> User {
    let person = create!(User {
        sub: sub,
        name: format!("Orang {sub}"),
        email: email,
        email_verified: true,
    })
    .await
    .unwrap();
    create!(TenantUser {
        tenant_id: local_tenant(slug).await.id,
        user_id: person.id
    })
    .await
    .unwrap();

    person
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

async fn find(slug: &str, number: &str) -> Option<Employee> {
    common::in_tenant(slug, async || {
        Employee::query()
            .filter(Employee::tenant_id.eq(local_tenant(slug).await.id) & Employee::employee_number.eq(number))
            .first()
            .await
            .unwrap()
    })
    .await
}

async fn count_in(slug: &str) -> usize {
    common::in_tenant(slug, async || {
        Employee::query()
            .filter(Employee::tenant_id.eq(local_tenant(slug).await.id))
            .get()
            .await
            .unwrap()
            .len()
    })
    .await
}

async fn events() -> Vec<AuditEvent> {
    common::across_tenants(async || AuditEvent::query().order_by(AuditEvent::id.asc()).get().await.unwrap()).await
}

async fn imported_events() -> Vec<AuditEvent> {
    common::across_tenants(async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq("employee.imported"))
            .order_by(AuditEvent::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

fn csv(lines: &[&str]) -> Vec<u8> {
    lines.join("\n").into_bytes()
}

/// The rows of a CSV file with the full header, read the way an upload is read.
fn sheet(lines: &[&str]) -> Vec<SheetRow> {
    let mut all = vec![HEADER];
    all.extend_from_slice(lines);
    spreadsheet::read_rows(&csv(&all), "karyawan.csv").unwrap()
}

fn row(number: usize, cells: &[&str]) -> SheetRow {
    SheetRow {
        number,
        cells: cells.iter().map(|cell| (*cell).to_owned()).collect(),
    }
}

fn rejected(outcome: Outcome) -> Vec<RowError> {
    match outcome {
        Outcome::Rejected(errors) => errors,
        other => panic!("expected the file to be rejected, got {other:?}"),
    }
}

fn places(errors: &[RowError]) -> Vec<(usize, &str)> {
    errors.iter().map(|error| (error.row, error.column.as_str())).collect()
}

fn xlsx(build: impl FnOnce(&mut rust_xlsxwriter::Worksheet)) -> Vec<u8> {
    let mut workbook = Workbook::new();
    build(workbook.add_worksheet());
    workbook.save_to_buffer().unwrap()
}

// --- Reading files ---

#[test]
fn csv_with_bom_and_crlf_is_read() {
    let bytes = format!("{BOM}employee_number,full_name\r\nE-001,\"Pratama, Andi\"\r\n  E-002 , Budi \r\n");

    assert_eq!(
        spreadsheet::read_rows(bytes.as_bytes(), "karyawan.csv").unwrap(),
        vec![
            row(1, &["employee_number", "full_name"]),
            row(2, &["E-001", "Pratama, Andi"]),
            row(3, &["E-002", "Budi"]),
        ]
    );

    // The same rows without a BOM and with LF only.
    let bytes = "employee_number,full_name\nE-001,\"Pratama, Andi\"\n";
    assert_eq!(
        spreadsheet::read_rows(bytes.as_bytes(), "KARYAWAN.CSV").unwrap(),
        vec![
            row(1, &["employee_number", "full_name"]),
            row(2, &["E-001", "Pratama, Andi"]),
        ]
    );
}

#[test]
fn semicolon_csv_is_read() {
    let bytes = format!("{BOM}employee_number;full_name;address\r\nE-001;Andi;\"Jl. Merdeka 1, Jakarta\"\r\n");

    assert_eq!(
        spreadsheet::read_rows(bytes.as_bytes(), "karyawan.csv").unwrap(),
        vec![
            row(1, &["employee_number", "full_name", "address"]),
            row(2, &["E-001", "Andi", "Jl. Merdeka 1, Jakarta"]),
        ]
    );
}

#[test]
fn blank_rows_are_skipped() {
    // An empty line, a row of empty cells and a row of spaces are all blank. A quoted line break
    // inside a cell does not move the row numbers of the rows after it.
    let bytes = "employee_number,full_name\n\nE-001,\"Andi\nPratama\"\n,\n  ,  \nE-002,Budi\n";
    assert_eq!(
        spreadsheet::read_rows(bytes.as_bytes(), "karyawan.csv").unwrap(),
        vec![
            row(1, &["employee_number", "full_name"]),
            row(3, &["E-001", "Andi\nPratama"]),
            row(6, &["E-002", "Budi"]),
        ]
    );

    // The same with Windows line ends.
    let bytes = "employee_number,full_name\r\n\r\nE-001,\"Andi\r\nPratama\"\r\n,\r\nE-002,Budi\r\n";
    assert_eq!(
        spreadsheet::read_rows(bytes.as_bytes(), "karyawan.csv").unwrap(),
        vec![
            row(1, &["employee_number", "full_name"]),
            row(3, &["E-001", "Andi\r\nPratama"]),
            row(5, &["E-002", "Budi"]),
        ]
    );

    // A workbook whose first row is empty and with an empty row between two others.
    let bytes = xlsx(|sheet| {
        sheet.write_string(1, 0, "employee_number").unwrap();
        sheet.write_string(1, 1, "full_name").unwrap();
        sheet.write_string(2, 0, "E-001").unwrap();
        sheet.write_string(2, 1, "Andi").unwrap();
        sheet.write_string(3, 1, "   ").unwrap();
        sheet.write_string(4, 0, "E-002").unwrap();
        sheet.write_string(4, 1, "Budi").unwrap();
    });
    assert_eq!(
        spreadsheet::read_rows(&bytes, "karyawan.xlsx").unwrap(),
        vec![
            row(2, &["employee_number", "full_name"]),
            row(3, &["E-001", "Andi"]),
            row(5, &["E-002", "Budi"]),
        ]
    );
}

#[test]
fn excel_date_serials_become_iso_dates() {
    let bytes = xlsx(|sheet| {
        let iso = Format::new().set_num_format("yyyy-mm-dd");
        let local = Format::new().set_num_format("dd/mm/yyyy");
        for (column, name) in ["employee_number", "birth_date", "hire_date", "phone"]
            .iter()
            .enumerate()
        {
            sheet.write_string(0, u16::try_from(column).unwrap(), *name).unwrap();
        }
        sheet.write_number(1, 0, 1001.0).unwrap();
        sheet.write_number_with_format(1, 1, 33010.0, &iso).unwrap();
        sheet.write_number_with_format(1, 2, 45658.0, &local).unwrap();
        sheet.write_number(1, 3, 6_281_234_567_890.0).unwrap();
        sheet.write_number(2, 0, 7.5).unwrap();
    });

    let rows = spreadsheet::read_rows(&bytes, "karyawan.xlsx").unwrap();

    // A number without a fraction is written without one, so `1001` stays `1001`.
    assert_eq!(rows[1], row(2, &["1001", "1990-05-17", "2025-01-01", "6281234567890"]));
    assert_eq!(rows[2], row(3, &["7.5", "", "", ""]));
}

#[test]
fn a_broken_file_is_a_sheet_error_not_a_panic() {
    let noise: Vec<u8> = (0..4096u32).map(|i| u8::try_from(i * 7919 % 251).unwrap()).collect();
    assert!(spreadsheet::read_rows(&noise, "karyawan.xlsx").is_err());

    let mut zip_like = b"PK\x03\x04".to_vec();
    zip_like.extend_from_slice(&noise);
    assert!(spreadsheet::read_rows(&zip_like, "karyawan.xlsx").is_err());

    let whole = xlsx(|sheet| {
        sheet.write_string(0, 0, "employee_number").unwrap();
    });
    assert!(spreadsheet::read_rows(&whole[..whole.len() / 2], "karyawan.xlsx").is_err());

    // Text that is not UTF-8 (Latin-1 `é`), and a format the reader does not know.
    assert!(spreadsheet::read_rows(b"employee_number,full_name\nE-1,Jos\xe9\n", "karyawan.csv").is_err());
    assert!(spreadsheet::read_rows(b"employee_number\nE-1\n", "karyawan.pdf").is_err());
    assert!(spreadsheet::read_rows(b"employee_number\nE-1\n", "karyawan").is_err());
}

#[test]
fn a_sparse_workbook_is_read_without_filling_the_gaps() {
    // Two cells, but a sheet from A1 to XFD6000: read as a grid that is about 98 million cells.
    let bytes = xlsx(|sheet| {
        sheet.write_string(0, 0, "employee_number").unwrap();
        sheet.write_string(5_999, 16_383, "jauh").unwrap();
    });

    let started = Instant::now();
    let rows = spreadsheet::read_rows(&bytes, "karyawan.xlsx").unwrap();

    // A cell far beyond any column of an employee is not read, so its row is blank.
    assert_eq!(rows, vec![row(1, &["employee_number"])]);
    assert!(started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
}

#[test]
fn a_workbook_that_unpacks_too_large_is_a_sheet_error() {
    let workbook = xlsx(|sheet| {
        sheet.write_string(0, 0, "employee_number").unwrap();
        sheet.write_string(1, 0, "E-001").unwrap();
    });
    // The same workbook with one more part: well under 1 MB packed, 60 MB unpacked.
    let mut source = ZipArchive::new(Cursor::new(workbook)).unwrap();
    let mut packed = ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..source.len() {
        packed.raw_copy_file(source.by_index_raw(index).unwrap()).unwrap();
    }
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    packed.start_file("xl/media/padding.bin", options).unwrap();
    let block = vec![0_u8; 1024 * 1024];
    for _ in 0..60 {
        packed.write_all(&block).unwrap();
    }
    let bytes = packed.finish().unwrap().into_inner();
    assert!(bytes.len() < 1024 * 1024, "{} bytes", bytes.len());

    let error = spreadsheet::read_rows(&bytes, "karyawan.xlsx").unwrap_err();

    assert!(error.to_string().contains("terlalu besar"), "{error}");
}

#[test]
fn a_long_file_is_read_only_as_far_as_the_import_needs() {
    // A million tiny rows: the reader stops once it has the header and one row too many.
    let mut text = String::from("employee_number\n");
    for _ in 0..1_000_000 {
        text.push_str("E\n");
    }
    let rows = spreadsheet::read_rows(text.as_bytes(), "karyawan.csv").unwrap();
    assert_eq!(rows.len(), MAX_ROWS + 2);
    assert_eq!(rows.last().unwrap().number, MAX_ROWS + 2);

    let workbook = xlsx(|sheet| {
        for index in 0..8_000 {
            sheet.write_string(index, 0, "E").unwrap();
        }
    });
    let rows = spreadsheet::read_rows(&workbook, "karyawan.xlsx").unwrap();
    assert_eq!(rows.len(), MAX_ROWS + 2);
    assert_eq!(rows.last().unwrap().number, MAX_ROWS + 2);
}

#[test]
fn an_apostrophe_is_dropped_only_where_the_export_put_it() {
    let bytes = "a,b,c,d,e,f,g,h\n'=SUM(A1),'+62812,'-,'@lead,'abc,O'Brien,'',''=x\n";

    assert_eq!(
        spreadsheet::read_rows(bytes.as_bytes(), "karyawan.csv").unwrap()[1],
        row(
            2,
            &["=SUM(A1)", "+62812", "-", "@lead", "'abc", "O'Brien", "''", "''=x"]
        )
    );
}

/// A NUL character is nothing anyone typed, and PostgreSQL refuses to store one in text.
#[test]
fn a_nul_character_is_dropped_wherever_it_is_in_a_cell() {
    let bytes = "a,b,c,d\nA\0B,\0A\0B\0, \0x\0 ,'\0=1\n";

    assert_eq!(
        spreadsheet::read_rows(bytes.as_bytes(), "karyawan.csv").unwrap()[1],
        row(2, &["AB", "AB", "x", "=1"])
    );
}

#[laravel::test(app = create)]
async fn an_imported_cell_with_a_nul_character_is_saved_without_it(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;

        let rows = sheet(&["E-001,A\0B,a@example.test,,,,,,,,"]);
        let outcome = import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap();

        assert_eq!(outcome, Outcome::Imported { created: 1, updated: 0 });
        assert_eq!(find("maju-jaya", "E-001").await.unwrap().full_name, "AB");
    })
    .await;
}

#[laravel::test(app = create)]
async fn exported_files_import_back_unchanged(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        create!(Employee {
            tenant_id: tenant.id,
            employee_number: "E-001",
            full_name: "=SUM(A1)",
            email: "andi@example.test",
            phone: "+6281234567",
            birth_date: Some(date(1990, 5, 17)),
            gender: "male",
            department: "-",
            position: "@lead",
            hire_date: Some(date(2024, 1, 2)),
            status: EmployeeStatus::Inactive,
            address: "Jl. Merdeka 1\nJakarta",
        })
        .await
        .unwrap();
        create!(Employee {
            tenant_id: tenant.id,
            employee_number: "1002",
            full_name: "O'Brien",
            email: "obrien@example.test",
            address: "'abc",
        })
        .await
        .unwrap();
        let employees = Employee::query()
            .filter(Employee::tenant_id.eq(tenant.id))
            .order_by(Employee::employee_number.asc())
            .get()
            .await
            .unwrap();
        let exported = employee_export::rows(&common::entities(employees), &Default::default());

        let expected = vec![
            row(1, &COLUMNS),
            row(
                2,
                &[
                    "1002",
                    "O'Brien",
                    "obrien@example.test",
                    "",
                    "",
                    "",
                    "",
                    "",
                    "",
                    "active",
                    "'abc",
                    "",
                    "",
                ],
            ),
            row(
                3,
                &[
                    "E-001",
                    "=SUM(A1)",
                    "andi@example.test",
                    "+6281234567",
                    "1990-05-17",
                    "male",
                    "-",
                    "@lead",
                    "2024-01-02",
                    "inactive",
                    "Jl. Merdeka 1\nJakarta",
                    "",
                    "",
                ],
            ),
        ];
        let files = [
            (spreadsheet::csv_bytes(&exported).unwrap(), "karyawan.csv"),
            (spreadsheet::xlsx_bytes(&exported).unwrap(), "karyawan.xlsx"),
        ];
        for (bytes, name) in files {
            let rows = spreadsheet::read_rows(&bytes, name).unwrap();
            assert_eq!(rows, expected, "{name}");

            let outcome = import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap();
            assert_eq!(outcome, Outcome::Imported { created: 0, updated: 0 }, "{name}");
        }

        let after = Employee::query()
            .filter(Employee::tenant_id.eq(tenant.id))
            .order_by(Employee::employee_number.asc())
            .get()
            .await
            .unwrap();
        assert_eq!(
            employee_export::rows(&common::entities(after), &Default::default()),
            exported
        );
    })
    .await;
}

// --- Importing rows ---

#[laravel::test(app = create)]
async fn a_valid_file_creates_and_updates_in_one_transaction(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        let existing = create!(Employee {
            tenant_id: tenant.id,
            employee_number: "E-001",
            full_name: "Andi Lama",
            phone: "0811",
            department: "Gudang",
            status: EmployeeStatus::Active,
        })
        .await
        .unwrap();

        let rows = sheet(&[
            "E-001,Andi Pratama,e-001@example.test,,,,Keuangan,,,terminated,",
            "E-002,Budi Santoso,BUDI.S@Example.test,+62812,1990-05-17,male,Keuangan,Akuntan,2024-01-02,inactive,Jl. Merdeka 1",
            "E-003,Citra,e-003@example.test,,,female,,,,,",
        ]);
        let outcome = import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap();

        assert_eq!(outcome, Outcome::Imported { created: 2, updated: 1 });
        assert_eq!(count_in("maju-jaya").await, 3);

        // An update replaces the whole record: a blank cell clears what was there.
        let updated = Employee::find_or_fail(existing.id).await.unwrap();
        assert_eq!(updated.full_name, "Andi Pratama");
        assert_eq!(updated.phone, None);
        assert_eq!(updated.department.as_deref(), Some("Keuangan"));
        assert_eq!(updated.status, EmployeeStatus::Terminated);

        let budi = find("maju-jaya", "E-002").await.unwrap();
        assert_eq!(budi.full_name, "Budi Santoso");
        assert_eq!(budi.email.as_deref(), Some("budi.s@example.test"));
        assert_eq!(budi.phone.as_deref(), Some("+62812"));
        assert_eq!(budi.birth_date, Some(date(1990, 5, 17)));
        assert_eq!(budi.gender.as_deref(), Some("male"));
        assert_eq!(budi.position.as_deref(), Some("Akuntan"));
        assert_eq!(budi.hire_date, Some(date(2024, 1, 2)));
        assert_eq!(budi.status, EmployeeStatus::Inactive);
        assert_eq!(budi.address.as_deref(), Some("Jl. Merdeka 1"));
        assert_eq!(budi.tenant_id, tenant.id);

        // A blank status is `active`, and blank optional cells are empty.
        let citra = find("maju-jaya", "E-003").await.unwrap();
        assert_eq!(citra.status, EmployeeStatus::Active);
        assert_eq!(citra.email.as_deref(), Some("e-003@example.test"));
        assert_eq!(citra.department, None);
    })
    .await;
}

/// An employee already on file with this email, and an invitation they have not used.
async fn invited(tenant: &Tenant, number: &str, email: &str) -> Employee {
    let employee = create!(Employee {
        tenant_id: tenant.id,
        employee_number: number,
        full_name: "Andi",
        email: Some(email.to_owned()),
    })
    .await
    .unwrap();
    create!(EmployeeAccess {
        tenant_id: tenant.id,
        employee_id: employee.id,
        email: email,
        status: AccessStatus::Invited,
    })
    .await
    .unwrap();

    employee
}

async fn access_of(employee: &Employee) -> Option<AccessStatus> {
    EmployeeAccess::first_where(EmployeeAccess::employee_id.eq(employee.id))
        .await
        .unwrap()
        .map(|row| row.status)
}

#[laravel::test(app = create)]
async fn every_row_needs_an_email_no_one_else_holds(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        for (number, email, status) in [
            ("E-100", "dipakai@example.test", EmployeeStatus::Active),
            ("E-101", "bekas@example.test", EmployeeStatus::Terminated),
        ] {
            create!(Employee {
                tenant_id: tenant.id,
                employee_number: number,
                full_name: "Lama",
                email: Some(email.to_owned()),
                status: status,
            })
            .await
            .unwrap();
        }

        let rows = sheet(&[
            "E-001,Ani,ani@example.test,,,,,,,,",
            "E-002,Ana,ANI@example.test,,,,,,,,",
            "E-003,Budi,dipakai@example.test,,,,,,,,",
            "E-004,Citra,bekas@example.test,,,,,,,,",
            "E-005,Dedi,ani@example.test,,,,,,,terminated,",
            "E-006,Eka,,,,,,,,,",
        ]);
        let errors = rejected(import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap());

        assert_eq!(places(&errors), vec![(3, "email"), (4, "email"), (7, "email")]);
        assert_eq!(errors[0].message, "Email sudah dipakai di baris 2.");
        assert_eq!(errors[1].message, "Email sudah dipakai karyawan lain.");
        assert_eq!(count_in("maju-jaya").await, 2);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_file_that_hands_an_email_to_someone_else_is_accepted(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        invited(&tenant, "E-001", "satu@example.test").await;
        let _queued = queue::fake();

        let rows = sheet(&[
            "E-001,Andi,baru@example.test,,,,,,,,",
            "E-002,Budi,satu@example.test,,,,,,,,",
        ]);
        let outcome = import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap();

        assert_eq!(outcome, Outcome::Imported { created: 1, updated: 1 });
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_import_that_marks_someone_as_left_revokes_their_access(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        let andi = invited(&tenant, "E-001", "andi@example.test").await;
        let queued = queue::fake();

        let rows = sheet(&["E-001,Andi,andi@example.test,,,,,,,terminated,"]);
        import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap();

        queued.assert_pushed::<RevokeAccess>();
        assert_eq!(access_of(&andi).await, Some(AccessStatus::Revoking));
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_import_that_corrects_an_unused_invitation_withdraws_it(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        let andi = invited(&tenant, "E-001", "salah@example.test").await;
        let queued = queue::fake();

        let rows = sheet(&["E-001,Andi,benar@example.test,,,,,,,,"]);
        import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap();

        queued.assert_pushed::<RevokeAccess>();
        assert_eq!(access_of(&andi).await, None);
    })
    .await;
}

#[laravel::test(app = create)]
async fn one_bad_row_saves_nothing(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        let existing = employee("maju-jaya", "E-001", "Andi").await;

        let rows = sheet(&[
            "E-001,Andi Pratama,e-001@example.test,,,,,,,,",
            "E-002,,e-002@example.test,,,,,,,,",
            "E-003,Citra,e-003@example.test,,,,,,,,",
            "E-004,Dewi,e-004@example.test,,,,,,,retired,",
        ]);
        let errors = rejected(import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap());

        assert_eq!(places(&errors), vec![(3, "full_name"), (5, "status")]);
        assert_eq!(errors[0].message, "Nama lengkap wajib diisi.");
        assert!(errors[1].message.contains("active, inactive"), "{}", errors[1].message);
        assert_eq!(count_in("maju-jaya").await, 1);
        assert_eq!(Employee::find_or_fail(existing.id).await.unwrap().full_name, "Andi");
        assert!(events().await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn every_row_is_checked_with_the_rules_of_the_employee_form(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        let long = |length: usize| "x".repeat(length);
        let lines = [
            ",Tanpa Nomor,nomor@example.test,,,,,,,,".to_owned(),
            format!("{},Nomor Panjang,panjang@example.test,,,,,,,,", long(33)),
            format!("E-3,{},e-3@example.test,,,,,,,,", long(161)),
            "E-4,Andi,bukan-email,,,,,,,,".to_owned(),
            format!("E-5,Andi,{}@example.test,,,,,,,,", long(150)),
            format!("E-6,Andi,e-6@example.test,{},,,,,,,", long(33)),
            "E-7,Andi,e-7@example.test,,17/05/1990,,,,,,".to_owned(),
            "E-8,Andi,e-8@example.test,,,other,,,,,".to_owned(),
            format!("E-9,Andi,e-9@example.test,,,,{},{},,,", long(121), long(121)),
            "E-10,Andi,e-10@example.test,,,,,,2024-13-45,,".to_owned(),
            format!("E-11,Andi,e-11@example.test,,,,,,,,{}", long(501)),
            "E-12,Andi,e-12@example.test,,,Male,,,,Active,".to_owned(),
            format!("{},{},batas@example.test,,,,,,,,", long(32), long(160)),
        ];
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();

        let errors = rejected(
            import_employees::run(&ports(), &tenant, &actor, sheet(&lines))
                .await
                .unwrap(),
        );

        assert_eq!(
            places(&errors),
            vec![
                (2, "employee_number"),
                (3, "employee_number"),
                (4, "full_name"),
                (5, "email"),
                (6, "email"),
                (7, "phone"),
                (8, "birth_date"),
                (9, "gender"),
                (10, "department"),
                (10, "position"),
                (11, "hire_date"),
                (12, "address"),
                (13, "gender"),
                (13, "status"),
            ]
        );
        let message = |row: usize, column: &str| {
            errors
                .iter()
                .find(|error| error.row == row && error.column == column)
                .map(|error| error.message.clone())
                .unwrap()
        };
        assert_eq!(message(2, "employee_number"), "Nomor karyawan wajib diisi.");
        assert_eq!(
            message(3, "employee_number"),
            "Nomor karyawan paling banyak 32 karakter."
        );
        assert_eq!(message(5, "email"), "Masukkan alamat email yang valid.");
        assert!(message(6, "email").contains("Email paling banyak 160 karakter."));
        assert_eq!(message(9, "gender"), "Jenis kelamin tidak valid.");
        assert!(message(8, "birth_date").contains("YYYY-MM-DD"));
        assert!(message(11, "hire_date").contains("YYYY-MM-DD"));
        assert_eq!(count_in("maju-jaya").await, 0);
    })
    .await;
}

#[laravel::test(app = create)]
async fn date_serials_in_date_columns_become_dates(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        let bytes = xlsx(|sheet| {
            for (column, name) in COLUMNS.iter().enumerate() {
                sheet.write_string(0, u16::try_from(column).unwrap(), *name).unwrap();
            }
            sheet.write_number(1, 0, 1001.0).unwrap();
            sheet.write_string(1, 1, "Andi").unwrap();
            sheet.write_string(1, 2, "andi@example.test").unwrap();
            // Typed as plain numbers, as when a column lost its date format.
            sheet.write_number(1, 4, 33010.0).unwrap();
            sheet.write_number(1, 8, 45658.0).unwrap();
        });

        let rows = spreadsheet::read_rows(&bytes, "karyawan.xlsx").unwrap();
        let outcome = import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap();

        assert_eq!(outcome, Outcome::Imported { created: 1, updated: 0 });
        let andi = find("maju-jaya", "1001").await.unwrap();
        assert_eq!(andi.birth_date, Some(date(1990, 5, 17)));
        assert_eq!(andi.hire_date, Some(date(2025, 1, 1)));
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_duplicate_number_inside_the_file_is_reported(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;

        let rows = sheet(&[
            "E-001,Andi,e-001@example.test,,,,,,,,",
            "E-002,Budi,e-002@example.test,,,,,,,,",
            " E-001 ,Andi Lagi,lagi@example.test,,,,,,,,",
        ]);
        let errors = rejected(import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap());

        assert_eq!(places(&errors), vec![(4, "employee_number")]);
        assert!(errors[0].message.contains("baris 2"), "{}", errors[0].message);
        assert_eq!(count_in("maju-jaya").await, 0);

        // Numbers are compared exactly as the employee form compares them: case matters.
        let rows = sheet(&[
            "E-001,Andi,e-001@example.test,,,,,,,,",
            "e-001,Andi Kecil,kecil@example.test,,,,,,,,",
        ]);
        let outcome = import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap();
        assert_eq!(outcome, Outcome::Imported { created: 2, updated: 0 });
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_soft_deleted_number_is_rejected(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        let mut gone = employee("maju-jaya", "E-001", "Andi").await;
        update!(gone {
            deleted_at: Some(laravel::now().timestamp())
        })
        .await
        .unwrap();

        let rows = sheet(&[
            "E-001,Andi Kembali,e-001@example.test,,,,,,,,",
            "E-002,Budi,e-002@example.test,,,,,,,,",
        ]);
        let errors = rejected(import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap());

        assert_eq!(places(&errors), vec![(2, "employee_number")]);
        assert_eq!(errors[0].message, DELETED_NUMBER);
        let still_gone = Employee::find_or_fail(gone.id).await.unwrap();
        assert!(still_gone.deleted_at.is_some());
        assert_eq!(still_gone.full_name, "Andi");
        assert_eq!(count_in("maju-jaya").await, 1);
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_unchanged_row_counts_as_neither(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        create!(Employee {
            tenant_id: tenant.id,
            employee_number: "E-001",
            full_name: "Andi",
            email: "andi@example.test",
            birth_date: Some(date(1990, 5, 17)),
        })
        .await
        .unwrap();
        employee("maju-jaya", "E-002", "Budi").await;

        let rows = sheet(&[
            "E-001, Andi ,ANDI@example.test,,1990-05-17,,,,,active,",
            "E-002,Budi Santoso,e-002@example.test,,,,,,,,",
        ]);
        let outcome = import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap();

        assert_eq!(outcome, Outcome::Imported { created: 0, updated: 1 });
        let event = &imported_events().await[0];
        assert_eq!(event.meta.0["unchanged"], json!(1));
        assert_eq!(event.meta.0["updated"], json!(1));
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_missing_column_rejects_the_file(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        let bytes = csv(&[
            "employee_number,full_name,phone,birth_date,gender,department,position,hire_date,address",
            "E-001,Andi,e-001@example.test,,,,,,",
        ]);

        let rows = spreadsheet::read_rows(&bytes, "karyawan.csv").unwrap();
        let errors = rejected(import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap());

        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].row, 1);
        assert!(errors[0].message.contains("email"), "{}", errors[0].message);
        assert!(errors[0].message.contains("status"), "{}", errors[0].message);
        assert_eq!(count_in("maju-jaya").await, 0);
    })
    .await;
}

#[laravel::test(app = create)]
async fn columns_are_matched_by_name_and_extra_ones_change_nothing(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let other = local_tenant("sentosa").await;
        let actor = hr_officer().await;
        let someone = member("maju-jaya", "sub-dewi", "dewi@example.test").await;
        let existing = employee("maju-jaya", "E-001", "Andi").await;

        // Any order and case, short rows, and columns that are not the employee's to set.
        let bytes = csv(&[
            "Status, FULL_NAME ,tenant_id,user_id,id,deleted_at,catatan,employee_number,email,phone,birth_date,gender,department,position,hire_date,address",
            &format!(",Andi Baru,{},{},999,2020-01-01,abaikan,E-001,andi@example.test", other.id, someone.id),
            &format!("inactive,Budi,{},{},,2020-01-01,abaikan,E-002,budi@example.test", other.id, someone.id),
        ]);
        let rows = spreadsheet::read_rows(&bytes, "karyawan.csv").unwrap();
        let outcome = import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap();

        assert_eq!(outcome, Outcome::Imported { created: 1, updated: 1 });
        let andi = Employee::find_or_fail(existing.id).await.unwrap();
        assert_eq!(andi.full_name, "Andi Baru");
        assert_eq!(andi.tenant_id, tenant.id);
        assert_eq!(andi.user_id, None);
        assert!(andi.deleted_at.is_none());
        let budi = find("maju-jaya", "E-002").await.unwrap();
        assert_eq!(budi.status, EmployeeStatus::Inactive);
        assert_eq!(budi.user_id, None);
        assert!(budi.deleted_at.is_none());
        assert_eq!(count_in("sentosa").await, 0);
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_same_number_in_another_tenant_is_not_touched(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        let theirs = employee("sentosa", "E-001", "Orang Sentosa").await;
        let mut their_deleted = employee("sentosa", "E-002", "Mantan Sentosa").await;
        common::in_tenant("sentosa", async || {
            update!(their_deleted {
                deleted_at: Some(laravel::now().timestamp())
            })
            .await
            .unwrap();
        })
        .await;

        let rows = sheet(&[
            "E-001,Andi,e-001@example.test,,,,,,,,",
            "E-002,Budi,e-002@example.test,,,,,,,,",
        ]);
        let outcome = import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap();

        assert_eq!(outcome, Outcome::Imported { created: 2, updated: 0 });
        assert_eq!(find("maju-jaya", "E-001").await.unwrap().full_name, "Andi");
        assert_eq!(find("maju-jaya", "E-002").await.unwrap().full_name, "Budi");
        let untouched = common::in_tenant("sentosa", async || Employee::find_or_fail(theirs.id).await.unwrap()).await;
        assert_eq!(untouched.full_name, "Orang Sentosa");
        assert_eq!(untouched.updated_at, theirs.updated_at);
        assert_eq!(count_in("sentosa").await, 2);
    })
    .await;
}

#[laravel::test(app = create)]
async fn imported_employees_link_to_existing_accounts(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        let budi = member("maju-jaya", "sub-budi-x", "budi.x@example.test").await;
        let eka = member("maju-jaya", "sub-eka", "eka@example.test").await;
        let dewi = member("maju-jaya", "sub-dewi", "dewi@example.test").await;
        let mut membership = TenantUser::first_where(TenantUser::user_id.eq(dewi.id))
            .await
            .unwrap()
            .unwrap();
        update!(membership {
            revoked_at: Some(laravel::now().timestamp())
        })
        .await
        .unwrap();
        member("sentosa", "sub-rina", "rina@example.test").await;
        let unchanged = create!(Employee {
            tenant_id: tenant.id,
            employee_number: "E-010",
            full_name: "Tanpa Email",
        })
        .await
        .unwrap();

        let rows = sheet(&[
            "E-001,Budi,BUDI.X@Example.Test,,,,,,,,",
            "E-002,Dewi,dewi@example.test,,,,,,,,",
            "E-003,Rina,rina@example.test,,,,,,,,",
            "E-004,Siapa,tidak.ada@example.test,,,,,,,,",
            "E-010,Tanpa Email,eka@example.test,,,,,,,,",
        ]);
        let outcome = import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap();

        assert_eq!(outcome, Outcome::Imported { created: 4, updated: 1 });
        assert_eq!(find("maju-jaya", "E-001").await.unwrap().user_id, Some(budi.id));
        // Someone the platform no longer lets in is not linked, nor someone of another tenant.
        assert_eq!(find("maju-jaya", "E-002").await.unwrap().user_id, None);
        assert_eq!(find("maju-jaya", "E-003").await.unwrap().user_id, None);
        assert_eq!(find("maju-jaya", "E-004").await.unwrap().user_id, None);
        // An email set on an existing employee links it, as editing the employee does.
        assert_eq!(
            Employee::find_or_fail(unchanged.id).await.unwrap().user_id,
            Some(eka.id)
        );

        let linked: Vec<u64> = events()
            .await
            .into_iter()
            .filter(|event| event.action == "employee.account_linked")
            .map(|event| event.meta.0["user_id"].as_u64().unwrap())
            .collect();
        assert_eq!(linked, vec![budi.id, eka.id]);
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_imported_terminated_employee_is_not_linked(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        member("maju-jaya", "sub-eka", "eka@example.test").await;

        let rows = sheet(&["E-001,Eka,eka@example.test,,,,,,,terminated,"]);
        let outcome = import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap();

        assert_eq!(outcome, Outcome::Imported { created: 1, updated: 0 });
        let leaver = find("maju-jaya", "E-001").await.unwrap();
        assert_eq!(leaver.status, EmployeeStatus::Terminated);
        assert_eq!(leaver.user_id, None);
        assert!(
            events()
                .await
                .iter()
                .all(|event| event.action != "employee.account_linked")
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn more_than_5000_rows_is_rejected(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        // Every row also lacks a name, which no one is told about: the count is checked first.
        let lines: Vec<String> = (1..=MAX_ROWS + 1)
            .map(|i| format!("E-{i},,e-{i}@example.test,,,,,,,,"))
            .collect();
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();

        let errors = rejected(
            import_employees::run(&ports(), &tenant, &actor, sheet(&lines))
                .await
                .unwrap(),
        );

        assert_eq!(places(&errors), vec![(0, "file")]);
        assert!(errors[0].message.contains("5000") || errors[0].message.contains("5.000"));
        assert_eq!(count_in("maju-jaya").await, 0);
    })
    .await;
}

#[laravel::test(app = create)]
async fn import_is_audited_with_counts(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        employee("maju-jaya", "E-001", "Andi").await;
        let mut budi = employee("maju-jaya", "E-002", "Budi").await;
        update!(budi {
            email: Some("e-002@example.test".to_owned())
        })
        .await
        .unwrap();

        let rows = sheet(&[
            "E-001,Andi Baru,e-001@example.test,,,,,,,,",
            "",
            "E-002,Budi,e-002@example.test,,,,,,,,",
            "E-003,Citra,e-003@example.test,,,,,,,,",
        ]);
        import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap();

        let events = events().await;
        assert_eq!(events.len(), 1, "one event for the whole import");
        assert_eq!(events[0].action, "employee.imported");
        assert_eq!(events[0].tenant_id, tenant.id);
        assert_eq!(events[0].actor_user_id, Some(actor.id));
        assert_eq!(events[0].subject.as_deref(), Some("employees"));
        assert_eq!(
            events[0].meta.0,
            json!({ "created": 1, "updated": 1, "unchanged": 1, "rows": 3 })
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_failed_audit_rolls_back_every_row(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        let existing = employee("maju-jaya", "E-001", "Andi").await;
        common::break_audit("maju-jaya", true);

        let rows = sheet(&[
            "E-001,Andi Baru,e-001@example.test,,,,,,,,",
            "E-002,Budi,e-002@example.test,,,,,,,,",
        ]);
        assert!(import_employees::run(&ports(), &tenant, &actor, rows).await.is_err());

        assert_eq!(count_in("maju-jaya").await, 1);
        assert_eq!(Employee::find_or_fail(existing.id).await.unwrap().full_name, "Andi");
    })
    .await;
}

#[laravel::test(app = create)]
async fn five_thousand_rows_import_in_one_go(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        let budi = member("maju-jaya", "sub-budi-x", "karyawan4999@example.test").await;
        for i in 1..=1_000 {
            employee("maju-jaya", &format!("E-{i:05}"), "Lama").await;
        }
        let lines: Vec<String> = (1..=MAX_ROWS)
            .map(|i| {
                format!(
                    "E-{i:05},Karyawan {i},karyawan{i}@example.test,+62812{i:05},1990-05-17,female,Produksi,Operator,2024-01-02,active,Jl. Industri {i}"
                )
            })
            .collect();
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let rows = sheet(&lines);

        let started = Instant::now();
        let outcome = import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap();
        let took = started.elapsed();

        assert_eq!(
            outcome,
            Outcome::Imported {
                created: 4_000,
                updated: 1_000
            }
        );
        assert_eq!(count_in("maju-jaya").await, 5_000);
        assert_eq!(find("maju-jaya", "E-04999").await.unwrap().user_id, Some(budi.id));
        assert!(took < Duration::from_secs(30), "took {took:?}");
    })
    .await;
}

// --- Over HTTP ---

#[laravel::test(app = create)]
async fn a_guest_is_sent_to_sign_in(app: Application) {
    common::in_tenant("maju-jaya", async || {
        app.get("/employee-imports/create")
            .await
            .assert_redirect_contains("/login");
        app.get("/employee-import-templates")
            .await
            .assert_redirect_contains("/login");
        app.post("/employee-imports")
            .attach(
                "file",
                Attachment::from_data(csv(&[HEADER, "E-1,Andi,e-1@example.test,,,,,,,,"]), "k.csv"),
            )
            .await
            .assert_redirect_contains("/login");
        assert_eq!(count_in("maju-jaya").await, 0);
    })
    .await;
}

#[laravel::test(app = create)]
async fn import_requires_permission(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        let file = || csv(&[HEADER, "E-001,Andi,e-001@example.test,,,,,,,,"]);

        budi.get(&app, "/employee-imports/create").await.assert_forbidden();
        budi.get(&app, "/employee-import-templates").await.assert_forbidden();
        budi.upload(&app, tenant_id("maju-jaya"), "k.csv", file())
            .await
            .assert_forbidden();

        // Adding employees one by one is not importing them.
        grant(&budi, "maju-jaya", &[CREATE, VIEW]).await;
        budi.get(&app, "/employee-imports/create").await.assert_forbidden();
        budi.upload(&app, tenant_id("maju-jaya"), "k.csv", file())
            .await
            .assert_forbidden();
        assert_eq!(count_in("maju-jaya").await, 0);
        assert!(events().await.is_empty());

        grant(&budi, "maju-jaya", &[IMPORT, VIEW]).await;
        budi.get(&app, "/employee-imports/create").await.assert_ok();
        budi.upload(&app, tenant_id("maju-jaya"), "k.csv", file())
            .await
            .assert_redirect_to("/employees");
        assert_eq!(count_in("maju-jaya").await, 1);
    })
    .await;
}

#[laravel::test(app = create)]
async fn permission_in_one_tenant_gives_nothing_in_the_other(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[IMPORT, VIEW]).await;
        app.post("/workspace")
            .with_cookies_from(&sari.cookies)
            .form([("tenant", tenant_id("sentosa"))])
            .await
            .assert_redirect();
        app.get("/dashboard").with_cookies_from(&sari.cookies).await.assert_ok();

        sari.get(&app, "/employee-imports/create").await.assert_forbidden();
        sari.upload(
            &app,
            tenant_id("sentosa"),
            "k.csv",
            csv(&[HEADER, "E-001,Andi,e-001@example.test,,,,,,,,"]),
        )
        .await
        .assert_forbidden();
        assert_eq!(count_in("sentosa").await, 0);
        assert_eq!(count_in("maju-jaya").await, 0);
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_page_tells_what_the_file_must_be(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = importer(&app, &platform).await;

        budi.get(&app, "/employee-imports/create")
            .await
            .assert_ok()
            .assert_inertia()
            .component("employee-imports/Create")
            .equals("tenant", tenant_id("maju-jaya"))
            .equals("columns", json!(COLUMNS))
            .equals("max_rows", 5_000)
            .equals("max_bytes", 5 * 1024 * 1024)
            .equals("row_errors", json!([]))
            .equals("total_errors", 0)
            .satisfies("errors", |errors: serde_json::Value| errors.is_object());
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_upload_creates_updates_and_says_so(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = importer(&app, &platform).await;
        employee("maju-jaya", "E-001", "Andi").await;
        let file = csv(&[
            HEADER,
            "E-001,Andi Baru,e-001@example.test,,,,,,,,",
            "E-002,Budi,e-002@example.test,,,,,,,,",
            "E-003,Citra,e-003@example.test,,,,,,,,",
        ]);

        budi.upload(&app, tenant_id("maju-jaya"), "karyawan.csv", file.clone())
            .await
            .assert_status(303)
            .assert_redirect_to("/employees");
        assert_eq!(count_in("maju-jaya").await, 3);

        let workbook = xlsx(|sheet| {
            for (column, name) in COLUMNS.iter().enumerate() {
                sheet.write_string(0, u16::try_from(column).unwrap(), *name).unwrap();
            }
            sheet.write_string(1, 0, "E-004").unwrap();
            sheet.write_string(1, 1, "Dewi").unwrap();
            sheet.write_string(1, 2, "dewi.n@example.test").unwrap();
            sheet.write_string(2, 0, "E-001").unwrap();
            sheet.write_string(2, 1, "Andi Lagi").unwrap();
            sheet.write_string(2, 2, "andi.lagi@example.test").unwrap();
        });
        budi.upload(&app, tenant_id("maju-jaya"), "karyawan.xlsx", workbook)
            .follow_redirects()
            .await
            .assert_ok()
            .assert_inertia()
            .component("employees/Index")
            .flash("toast", "1 karyawan ditambahkan, 1 diperbarui.");
        assert_eq!(count_in("maju-jaya").await, 4);
        assert_eq!(find("maju-jaya", "E-001").await.unwrap().full_name, "Andi Lagi");
    })
    .await;
}

/// The page lists the first 100 problems and offers every one of them as a file to download, so
/// all of them are sent.
#[laravel::test(app = create)]
async fn a_rejected_file_sends_all_its_errors_to_the_page(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = importer(&app, &platform).await;
        let lines: Vec<String> = (1..=150)
            .map(|i| format!("E-{i},,e-{i}@example.test,,,,,,,,"))
            .collect();
        let mut all = vec![HEADER];
        all.extend(lines.iter().map(String::as_str));

        let response = budi
            .upload(&app, tenant_id("maju-jaya"), "karyawan.csv", csv(&all))
            .await;

        response.assert_unprocessable();
        response
            .assert_inertia()
            .component("employee-imports/Create")
            .equals("tenant", tenant_id("maju-jaya"))
            .equals("columns", json!(COLUMNS))
            .equals("max_rows", 5_000)
            .equals("max_bytes", 5 * 1024 * 1024)
            .has_count("row_errors", 150)
            .equals("total_errors", 150)
            .equals(
                "row_errors.0",
                json!({ "row": 2, "column": "full_name", "message": "Nama lengkap wajib diisi." }),
            )
            .equals("row_errors.99.row", 101)
            .equals(
                "row_errors.149",
                json!({ "row": 151, "column": "full_name", "message": "Nama lengkap wajib diisi." }),
            )
            // `errors` is Inertia's validation bag: rows of the file must never be put there.
            .satisfies("errors", |errors: serde_json::Value| errors.is_object());
        assert_eq!(count_in("maju-jaya").await, 0);
        assert!(events().await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_errors_sent_to_the_page_are_capped_at_ten_thousand(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = importer(&app, &platform).await;
        // Three problems on each row: no name, a birth date that is none, an unknown status.
        let lines: Vec<String> = (1..=MAX_ROWS)
            .map(|i| format!("E-{i},,e-{i}@example.test,,x,,,,,x,"))
            .collect();
        let mut all = vec![HEADER];
        all.extend(lines.iter().map(String::as_str));

        budi.upload(&app, tenant_id("maju-jaya"), "karyawan.csv", csv(&all))
            .await
            .assert_unprocessable()
            .assert_inertia()
            .has_count("row_errors", 10_000)
            .equals("total_errors", 3 * MAX_ROWS)
            .equals("row_errors.9999.row", 3_335)
            .equals("row_errors.9999.column", "full_name");
        assert_eq!(count_in("maju-jaya").await, 0);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_missing_wrong_or_broken_file_is_an_error_on_file(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = importer(&app, &platform).await;

        app.post("/employee-imports")
            .with_cookies_from(&budi.cookies)
            .from("/employee-imports/create")
            .form([("tenant", tenant_id("maju-jaya"))])
            .await
            .assert_redirect_back_with_errors(&["file"])
            .assert_invalid_messages(&[("file", "Pilih file yang akan diimpor.")]);
        budi.upload(
            &app,
            tenant_id("maju-jaya"),
            "karyawan.pdf",
            csv(&[HEADER, "E-1,Andi,e-1@example.test,,,,,,,,"]),
        )
        .await
        .assert_redirect_back_with_errors(&["file"])
        .assert_invalid_messages(&[("file", "Berkas harus berformat .xlsx atau .csv.")]);
        budi.upload(&app, tenant_id("maju-jaya"), "karyawan.xlsx", b"bukan excel".to_vec())
            .await
            .assert_redirect_back_with_errors(&["file"])
            .assert_invalid_messages(&[("file", "Berkas .xlsx tidak dapat dibaca.")]);
        budi.upload(
            &app,
            tenant_id("maju-jaya"),
            "karyawan.csv",
            b"employee_number\nJos\xe9\n".to_vec(),
        )
        .await
        .assert_redirect_back_with_errors(&["file"])
        .assert_invalid_messages(&[("file", "UTF-8")]);
        // A file that holds nothing to import is refused on the page, with nothing written.
        budi.upload(&app, tenant_id("maju-jaya"), "karyawan.csv", csv(&[HEADER]))
            .await
            .assert_unprocessable()
            .assert_inertia()
            .equals(
                "row_errors",
                json!([{ "row": 0, "column": "file", "message": "Berkas tidak berisi baris data." }]),
            )
            .equals("total_errors", 1);
        assert_eq!(count_in("maju-jaya").await, 0);
        assert!(events().await.is_empty());
    })
    .await;
}

/// A browser that sent a wrong file comes back to the page, which must show why.
#[laravel::test(app = create)]
async fn a_refused_file_shows_its_message_on_the_page(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = importer(&app, &platform).await;
        let mut big = csv(&[HEADER, "E-001,Andi,e-001@example.test,,,,,,,,"]);
        big.resize(5 * 1024 * 1024 + 1, b'\n');

        budi.upload(&app, tenant_id("maju-jaya"), "karyawan.csv", big)
            .follow_redirects()
            .await
            .assert_ok()
            .assert_inertia()
            .component("employee-imports/Create")
            .equals("errors.file", "Ukuran file paling besar 5 MB.")
            .equals("row_errors", json!([]));

        app.post("/employee-imports")
            .with_cookies_from(&budi.cookies)
            .from("/employee-imports/create")
            .form([("tenant", tenant_id("maju-jaya"))])
            .follow_redirects()
            .await
            .assert_ok()
            .assert_inertia()
            .component("employee-imports/Create")
            .equals("errors.file", "Pilih file yang akan diimpor.");
        assert_eq!(count_in("maju-jaya").await, 0);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_file_over_5_mb_is_rejected(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = importer(&app, &platform).await;
        let mut big = csv(&[HEADER, "E-001,Andi,e-001@example.test,,,,,,,,"]);
        big.resize(5 * 1024 * 1024 + 1, b'\n');

        budi.upload(&app, tenant_id("maju-jaya"), "karyawan.csv", big)
            .await
            .assert_redirect_back_with_errors(&["file"])
            .assert_invalid_messages(&[("file", "5 MB")]);
        assert_eq!(count_in("maju-jaya").await, 0);

        // Exactly 5 MB is still allowed.
        let mut limit = csv(&[HEADER, "E-001,Andi,e-001@example.test,,,,,,,,"]);
        limit.resize(5 * 1024 * 1024, b'\n');
        budi.upload(&app, tenant_id("maju-jaya"), "karyawan.csv", limit)
            .await
            .assert_redirect_to("/employees");
        assert_eq!(count_in("maju-jaya").await, 1);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_stale_tab_is_refused_and_nothing_is_written(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[IMPORT, VIEW]).await;
        let file = || csv(&[HEADER, "E-001,Andi,e-001@example.test,,,,,,,,"]);

        sari.upload(&app, tenant_id("sentosa"), "k.csv", file())
            .await
            .assert_status(409);
        sari.upload(&app, "", "k.csv", file()).await.assert_status(409);
        app.post("/employee-imports")
            .with_cookies_from(&sari.cookies)
            .attach("file", Attachment::from_data(file(), "k.csv"))
            .await
            .assert_status(409);
        // Even a file that would be refused anyway.
        sari.upload(&app, tenant_id("sentosa"), "k.pdf", b"x".to_vec())
            .await
            .assert_status(409);
        assert_eq!(count_in("maju-jaya").await, 0);
        assert_eq!(count_in("sentosa").await, 0);
        assert!(events().await.is_empty());

        sari.upload(&app, tenant_id("maju-jaya"), "k.csv", file())
            .await
            .assert_redirect_to("/employees");
        assert_eq!(count_in("maju-jaya").await, 1);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_forbidden_person_gets_403_before_the_stale_tab_check(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;

        budi.upload(&app, tenant_id("sentosa"), "k.csv", csv(&[HEADER]))
            .await
            .assert_forbidden();
        budi.upload(&app, "", "k.pdf", b"x".to_vec()).await.assert_forbidden();
    })
    .await;
}

#[laravel::test(app = create)]
async fn emails_are_normalised(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = importer(&app, &platform).await;

        budi.upload(
            &app,
            tenant_id("maju-jaya"),
            "k.csv",
            csv(&[HEADER, "E-001,Andi,  ANDI.Pratama@Example.TEST  ,,,,,,,,"]),
        )
        .await
        .assert_redirect_to("/employees");

        assert_eq!(
            find("maju-jaya", "E-001").await.unwrap().email.as_deref(),
            Some("andi.pratama@example.test")
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_failed_audit_over_http_keeps_nothing(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = importer(&app, &platform).await;
        common::break_audit("maju-jaya", true);

        budi.upload(
            &app,
            tenant_id("maju-jaya"),
            "k.csv",
            csv(&[HEADER, "E-001,Andi,e-001@example.test,,,,,,,,"]),
        )
        .await
        .assert_internal_server_error();
        assert_eq!(count_in("maju-jaya").await, 0);
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_template_lists_exactly_the_columns(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = importer(&app, &platform).await;

        let response = budi.get(&app, "/employee-import-templates").await;

        response.assert_ok();
        response.assert_download("template-karyawan.csv");
        response.assert_header_contains("content-type", "text/csv");
        assert_eq!(response.text(), format!("{BOM}{}\n", COLUMNS.join(",")));

        // The template is a file the import accepts: it only has no rows yet.
        let rows = spreadsheet::read_rows(response.text().as_bytes(), "template-karyawan.csv").unwrap();
        assert_eq!(rows, vec![row(1, &COLUMNS)]);
    })
    .await;
}

/// One event per employee the file adds or changes, so importing it again tells nobody anything.
#[laravel::test(app = create)]
async fn an_import_tells_the_platform_about_each_employee_it_changes(_app: Application) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        let told = async || {
            OutboxEvent::query()
                .order_by(OutboxEvent::id.asc())
                .get()
                .await
                .unwrap()
                .into_iter()
                .map(|event| (event.name, event.subject))
                .collect::<Vec<_>>()
        };
        let import = async |lines: &[&str]| {
            import_employees::run(&ports(), &tenant, &actor, sheet(lines))
                .await
                .unwrap();
        };
        let event = |name: &str, number: &str| (format!("hrms.employee.{name}.v1"), number.to_owned());

        let file = [
            "E-001,Andi,e-001@example.test,,,,,,,,",
            "E-002,Budi,e-002@example.test,,,,,,,,",
        ];
        import(&file).await;
        import(&file).await;
        assert_eq!(told().await, [event("created", "E-001"), event("created", "E-002")]);

        import(&[
            "E-001,Andi Baru,e-001@example.test,,,,,,,,",
            "E-002,Budi,e-002@example.test,,,,,,,terminated,",
        ])
        .await;
        assert_eq!(
            told().await[2..],
            [event("updated", "E-001"), event("terminated", "E-002")]
        );
    })
    .await;
}

/// Someone waiting for their first day is held to the form's rules by a file too.
#[laravel::test(app = create)]
async fn an_import_keeps_to_the_rules_for_someone_waiting_to_start(app: Application) {
    drop(app);
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = hr_officer().await;
        let working = employee("maju-jaya", "E-001", "Andi").await;
        let today = crate::shared::tenancy::today();
        let in_days = |days: i64| today.checked_add(days.days()).unwrap();
        let waiting = format!("E-002,Budi,budi@example.test,,,,,,{},incoming,", in_days(20));
        let outcome = import_employees::run(&ports(), &tenant, &actor, sheet(&[&waiting]))
            .await
            .unwrap();
        assert_eq!(outcome, Outcome::Imported { created: 1, updated: 0 });

        let past = format!("E-003,Citra,citra@example.test,,,,,,{},incoming,", in_days(-1));
        let rows = sheet(&[
            "E-001,Andi,andi@example.test,,,,,,,incoming,",
            &past,
            "E-004,Dewi,dewi@example.test,,,,,,,incoming,",
            "E-002,Budi,budi@example.test,,,,,,,incoming,",
        ]);
        let errors = rejected(import_employees::run(&ports(), &tenant, &actor, rows).await.unwrap());
        assert_eq!(
            places(&errors),
            [(2, "status"), (3, "hire_date"), (4, "hire_date"), (5, "hire_date")]
        );
        assert_eq!(count_in("maju-jaya").await, 2);
        let kept = find("maju-jaya", "E-001").await.unwrap();
        assert_eq!((kept.id, kept.status), (working.id, EmployeeStatus::Active));
        assert_eq!(find("maju-jaya", "E-002").await.unwrap().hire_date, Some(in_days(20)));

        // The same row again changes nothing and is not refused.
        let outcome = import_employees::run(&ports(), &tenant, &actor, sheet(&[&waiting]))
            .await
            .unwrap();
        assert_eq!(outcome, Outcome::Imported { created: 0, updated: 0 });
    })
    .await;
}
