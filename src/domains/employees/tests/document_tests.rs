//! An employee's papers: kept encrypted on a private disk, handed out only to who may read them.

use laravel::http::client::Attachment;
use laravel::model::{create, update};
use laravel::stream::TryStreamExt;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::civil::Date;
use laravel::{mail, storage};
use serde_json::Value;
use sso_sas::testing::FakePlatform;

use crate::domains::employees::records::{Employee, EmployeeDocument};
use crate::domains::employees::{EmployeeStatus, ReminderDigest};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{self as common, create, platform, sign_in, tenant_id};

/// Plain ASCII, so that a response's text is the file byte for byte.
const PDF: &[u8] = b"%PDF-1.4\n1 0 obj << /Type /Catalog >> endobj\nNIK 3174012345678901\n%%EOF\n";

const HR: [&str; 3] = [
    permission::EMPLOYEES_VIEW,
    permission::EMPLOYEES_UPDATE,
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

    fn get(&self, app: &Application, uri: String) -> TestRequest {
        app.get(uri).with_cookies_from(&self.cookies)
    }

    fn upload(
        &self,
        app: &Application,
        employee: &Employee,
        kind: &str,
        expires_on: &str,
        name: &str,
        bytes: &[u8],
    ) -> TestRequest {
        app.post(format!("/employees/{}/documents", employee.id))
            .with_cookies_from(&self.cookies)
            .from(&format!("/employees/{}", employee.id))
            .attach("file", Attachment::from_data(bytes.to_vec(), name))
            .form([
                ("tenant", tenant_id("maju-jaya")),
                ("kind", kind),
                ("expires_on", expires_on),
            ])
    }

    fn remove(&self, app: &Application, document: &EmployeeDocument) -> TestRequest {
        app.delete(download_path(document.employee_id, document.id))
            .with_cookies_from(&self.cookies)
            .from(&format!("/employees/{}", document.employee_id))
            .form([("tenant", tenant_id("maju-jaya"))])
    }
}

fn download_path(employee_id: u64, document_id: u64) -> String {
    format!("/employees/{employee_id}/documents/{document_id}")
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

async fn documents() -> Vec<EmployeeDocument> {
    common::in_tenant("maju-jaya", async || {
        EmployeeDocument::query()
            .order_by(EmployeeDocument::id.asc())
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

#[laravel::test(app = create)]
async fn a_file_is_kept_encrypted_and_comes_back_as_it_was(app: Application) {
    let disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = employee("E-001").await;

    hr.upload(&app, &sari, "ktp", "", "KTP Sari.pdf", PDF)
        .await
        .assert_redirect_to(format!("/employees/{}", sari.id));

    let kept = documents().await.remove(0);
    assert_eq!(
        (kept.name.as_str(), kept.mime.as_str()),
        ("KTP Sari.pdf", "application/pdf")
    );
    assert_eq!(kept.size, PDF.len() as u64);
    assert!(
        kept.path
            .starts_with(&format!("tenants/{}/documents/", tenant_id("maju-jaya")))
    );
    // The file's name says nothing of whom or what it is.
    assert!(!kept.path.contains("Sari") && !kept.path.ends_with(".pdf"));
    disk.assert_exists(&kept.path).await;
    let stored = storage::disk("local").unwrap().get(&kept.path).await.unwrap();
    assert!(!String::from_utf8_lossy(&stored).contains("3174012345678901"));

    let download = hr.get(&app, download_path(sari.id, kept.id)).await;
    download.assert_ok().assert_download("KTP Sari.pdf");
    download.assert_header("content-type", "application/pdf");
    download.assert_header_contains("cache-control", "no-store");
    assert_eq!(download.text().as_bytes(), PDF);

    assert_eq!(entries("employee.document_uploaded").await.len(), 1);
    assert_eq!(entries("employee.document_downloaded").await.len(), 1);

    hr.get(&app, format!("/employees/{}", sari.id))
        .await
        .assert_inertia()
        .satisfies("documents", |rows: Vec<Value>| {
            rows.len() == 1 && rows[0]["kind"] == "ktp" && rows[0].get("path").is_none()
        });
}

#[laravel::test(app = create)]
async fn what_a_file_is_is_read_from_its_content(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = employee("E-001").await;
    let mut large = PDF.to_vec();
    large.resize(5 * 1024 * 1024 + 1, b' ');

    for bytes in [b"<html><script>alert(1)</script></html>".as_slice(), &large] {
        hr.upload(&app, &sari, "ktp", "", "ktp.pdf", bytes)
            .await
            .assert_redirect_back_with_errors(&["file"]);
    }
    hr.upload(&app, &sari, "diary", "", "ktp.pdf", PDF)
        .await
        .assert_redirect_back_with_errors(&["kind"]);

    assert!(documents().await.is_empty());
}

#[laravel::test(app = create)]
async fn the_files_need_the_permission_for_sensitive_data(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let (sari, andi) = (employee("E-001").await, employee("E-002").await);
    hr.upload(&app, &sari, "ktp", "", "ktp.pdf", PDF)
        .await
        .assert_redirect_to(format!("/employees/{}", sari.id));
    let kept = documents().await.remove(0);

    hr.holds(&[permission::EMPLOYEES_VIEW, permission::EMPLOYEES_UPDATE])
        .await;
    hr.upload(&app, &sari, "kk", "", "kk.pdf", PDF).await.assert_forbidden();
    hr.get(&app, download_path(sari.id, kept.id)).await.assert_forbidden();
    hr.remove(&app, &kept).await.assert_forbidden();
    // What is there can be seen without being read.
    hr.get(&app, format!("/employees/{}", sari.id))
        .await
        .assert_inertia()
        .satisfies("documents", |rows: Vec<Value>| rows.len() == 1);

    hr.holds(&HR).await;
    hr.get(&app, download_path(andi.id, kept.id)).await.assert_not_found();
    assert_eq!(documents().await.len(), 1);
    assert!(entries("employee.document_downloaded").await.is_empty());
}

#[laravel::test(app = create)]
async fn a_person_reads_their_own_files_and_nobody_elses(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let budi = Hr::with(&app, &platform, &HR).await;
    let (own, other) = (employee("E-001").await, employee("E-002").await);
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        update!(Employee::query().filter(Employee::id.eq(own.id)) { user_id: Some(user.id) })
            .await
            .unwrap();
    })
    .await;
    for person in [&own, &other] {
        budi.upload(&app, person, "contract", "", "kontrak.pdf", PDF)
            .await
            .assert_redirect_to(format!("/employees/{}", person.id));
    }
    let both = documents().await;

    budi.holds(&[permission::SELF_VIEW]).await;
    budi.get(&app, "/profile".to_owned())
        .await
        .assert_inertia()
        .satisfies("documents", |rows: Vec<Value>| rows.len() == 1);
    // Whose papers these are comes from the session, so the address can only name a file.
    let mine = budi.get(&app, format!("/profile/documents/{}", both[0].id)).await;
    mine.assert_ok().assert_download("kontrak.pdf");
    budi.get(&app, format!("/profile/documents/{}", both[1].id))
        .await
        .assert_not_found();
    budi.get(&app, download_path(other.id, both[1].id))
        .await
        .assert_forbidden();
    assert_eq!(entries("employee.document_downloaded").await.len(), 1);

    budi.holds(&[]).await;
    budi.get(&app, format!("/profile/documents/{}", both[0].id))
        .await
        .assert_forbidden();
}

#[laravel::test(app = create)]
async fn a_removed_file_is_gone_from_the_pages_and_kept_on_disk(app: Application) {
    let disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = employee("E-001").await;
    hr.upload(&app, &sari, "sp1", "", "sp1.pdf", PDF)
        .await
        .assert_redirect_to(format!("/employees/{}", sari.id));
    let kept = documents().await.remove(0);

    hr.remove(&app, &kept)
        .await
        .assert_redirect_to(format!("/employees/{}", sari.id));

    assert!(documents().await[0].deleted_at.is_some());
    disk.assert_exists(&kept.path).await;
    hr.get(&app, download_path(sari.id, kept.id)).await.assert_not_found();
    hr.get(&app, format!("/employees/{}", sari.id))
        .await
        .assert_inertia()
        .satisfies("documents", |rows: Vec<Value>| rows.is_empty());
    assert_eq!(entries("employee.document_deleted").await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_file_about_to_expire_is_part_of_the_reminder(app: Application) {
    app.freeze_time();
    let _disk = storage::fake("local").unwrap();
    let mail = mail::fake();
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = employee("E-001").await;
    for (kind, expires) in [("kitas", day(30)), ("passport", day(10)), ("passport", day(200))] {
        hr.upload(&app, &sari, kind, &expires, "izin.pdf", PDF)
            .await
            .assert_redirect_to(format!("/employees/{}", sari.id));
    }

    app.command("hr:remind").await.assert_successful();
    app.command("hr:remind").await.assert_successful();

    mail.assert_queued_times::<ReminderDigest>(1);
    mail.assert_queued_where::<ReminderDigest>(|sent| {
        sent.html()
            .is_some_and(|html| html.contains("KITAS") && !html.contains("Paspor"))
    });
}

#[laravel::test(app = create)]
async fn a_paper_that_could_not_be_written_down_is_not_left_on_the_disk(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = employee("E-001").await;

    common::break_audit("maju-jaya", true);
    hr.upload(&app, &sari, "ktp", "", "ktp.pdf", PDF)
        .await
        .assert_status(500);
    common::break_audit("maju-jaya", false);

    assert!(documents().await.is_empty());
    let left: Vec<String> = storage::disk("local")
        .unwrap()
        .all_files("tenants")
        .try_collect()
        .await
        .unwrap();
    assert!(left.is_empty(), "{left:?}");
}
