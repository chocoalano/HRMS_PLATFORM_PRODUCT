//! What the audit trail keeps of a record before and after a change: a keyed fingerprint of each,
//! never the values.

use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;
use sso_sas::testing::FakePlatform;

use crate::domains::employees::records::Employee;
use crate::shared::audit::{self, AuditEvent};
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{self as common, create, platform, sign_in, tenant_id};

const HR: [&str; 7] = [
    permission::EMPLOYEES_VIEW,
    permission::EMPLOYEES_CREATE,
    permission::EMPLOYEES_UPDATE,
    permission::EMPLOYEES_DELETE,
    permission::EMPLOYEES_IMPORT,
    permission::EMPLOYEES_EXPORT,
    permission::EMPLOYEES_SENSITIVE,
];

async fn local_tenant(slug: &str) -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id(slug)),
        create!(Tenant { name: slug, .. }),
    )
    .await
    .unwrap()
}

/// Budi, working in Maju Jaya with every permission on employees.
async fn hr(app: &Application, platform: &FakePlatform) -> TestResponse {
    let cookies = sign_in(app, platform, "sub-budi").await;
    app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        let permissions: Vec<String> = HR.iter().map(|name| (*name).to_owned()).collect();
        access::sync_access(&user, &local_tenant("maju-jaya").await, &[], &permissions)
            .await
            .unwrap();
    })
    .await;

    cookies
}

fn form(number: &str, name: &str) -> Vec<(String, String)> {
    [
        ("tenant", tenant_id("maju-jaya")),
        ("employee_number", number),
        ("full_name", name),
        ("status", "active"),
        ("email", "andi@example.test"),
        ("reason", "Perbaikan data"),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value.to_owned()))
    .collect()
}

async fn id_of(number: &str) -> u64 {
    common::in_tenant("maju-jaya", async || {
        Employee::first_where(Employee::employee_number.eq(number))
            .await
            .unwrap()
            .unwrap()
            .id
    })
    .await
}

async fn entries(action: &str) -> Vec<AuditEvent> {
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

async fn only(action: &str) -> AuditEvent {
    let mut entries = entries(action).await;
    assert_eq!(entries.len(), 1, "{action}");

    entries.remove(0)
}

fn fingerprint(value: &Option<String>) -> &str {
    let value = value.as_deref().expect("a fingerprint");
    assert!(
        value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "{value} is not a fingerprint"
    );

    value
}

#[laravel::test(app = create)]
async fn a_change_to_an_employee_is_fingerprinted_before_and_after(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;

    app.post("/employees")
        .with_cookies_from(&hr)
        .form(form("E-001", "Andi"))
        .await
        .assert_redirect();
    let id = id_of("E-001").await;
    app.put(format!("/employees/{id}"))
        .with_cookies_from(&hr)
        .form(form("E-001", "Andi Pratama"))
        .await
        .assert_redirect();
    app.delete(format!("/employees/{id}"))
        .with_cookies_from(&hr)
        .form([("tenant", tenant_id("maju-jaya")), ("reason", "Data ganda")])
        .await
        .assert_redirect();

    let created = only("employee.created").await;
    let updated = only("employee.updated").await;
    let deleted = only("employee.deleted").await;
    assert_eq!(created.before_hash, None);
    assert_eq!(fingerprint(&updated.before_hash), fingerprint(&created.after_hash));
    assert_ne!(fingerprint(&updated.after_hash), fingerprint(&updated.before_hash));
    assert_eq!(fingerprint(&deleted.before_hash), fingerprint(&updated.after_hash));
    assert_eq!(deleted.after_hash, None);
    assert!(!format!("{:?}{:?}", *updated.meta, updated.after_hash).contains("Pratama"));
}

#[laravel::test(app = create)]
async fn an_import_fingerprints_the_records_it_changed(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    let upload = |name: &str| {
        let header =
            "employee_number,full_name,email,phone,birth_date,gender,department,position,hire_date,status,address";
        let file = format!("{header}\nE-001,{name},andi@example.test,,,,,,,active,\n").into_bytes();
        app.post("/employee-imports")
            .with_cookies_from(&hr)
            .from("/employee-imports/create")
            .attach("file", Attachment::from_data(file, "karyawan.csv"))
            .form([("tenant", tenant_id("maju-jaya"))])
    };

    upload("Andi").await.assert_redirect();
    upload("Andi Pratama").await.assert_redirect();

    let imports = entries("employee.imported").await;
    assert_eq!(imports.len(), 2);
    assert_eq!(imports[0].before_hash, None);
    fingerprint(&imports[0].after_hash);
    assert_ne!(
        fingerprint(&imports[1].before_hash),
        fingerprint(&imports[1].after_hash)
    );
}

#[laravel::test(app = create)]
async fn identity_and_access_changes_are_fingerprinted(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    app.post("/employees")
        .with_cookies_from(&hr)
        .form(form("E-001", "Andi"))
        .await
        .assert_redirect();
    let id = id_of("E-001").await;

    for nik in ["3201123456780004", "3201123456780005"] {
        app.put(format!("/employees/{id}/identity"))
            .with_cookies_from(&hr)
            .form([
                ("tenant", tenant_id("maju-jaya")),
                ("nik", nik),
                ("reason", "Melengkapi data"),
            ])
            .await
            .assert_redirect();
    }

    let identity = entries("employee.identity_updated").await;
    assert_eq!(identity.len(), 2);
    assert_eq!(identity[0].before_hash, None);
    assert_eq!(
        fingerprint(&identity[1].before_hash),
        fingerprint(&identity[0].after_hash)
    );
    assert_ne!(
        fingerprint(&identity[1].after_hash),
        fingerprint(&identity[1].before_hash)
    );

    app.get(format!("/employees/{id}/identity/edit"))
        .with_cookies_from(&hr)
        .await
        .assert_ok();
    let viewed = entries("employee.identity_viewed").await;
    assert!(!viewed.is_empty());
    assert!(
        viewed
            .iter()
            .all(|entry| entry.before_hash.is_none() && entry.after_hash.is_none())
    );
}

#[laravel::test(app = create)]
async fn the_same_change_leaves_another_fingerprint_in_another_tenant(_app: Application) {
    for slug in ["maju-jaya", "sentosa"] {
        common::in_tenant(slug, async || {
            let value = json!({ "full_name": "Andi" });
            audit::record_change(
                &local_tenant(slug).await,
                None,
                "employee.updated",
                "E-001",
                json!({}),
                Some(&value),
                Some(&value),
            )
            .await
            .unwrap();
        })
        .await;
    }

    let trails = common::audit_trails().await;
    assert_eq!(trails.len(), 2);
    assert_eq!(fingerprint(&trails[0].before_hash), fingerprint(&trails[0].after_hash));
    assert_ne!(fingerprint(&trails[0].after_hash), fingerprint(&trails[1].after_hash));
}
