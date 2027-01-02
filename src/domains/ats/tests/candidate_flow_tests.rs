//! Candidates over HTTP: registering, the consent and the CV, duplicates and merging, importing, who
//! may do any of it, and what never leaves the tenant's own tables.

use std::io::{Cursor, Write as _};

use laravel::db;
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::shared::audit::AuditEvent;
use crate::shared::auth::access::{self, permission};
use crate::shared::events::OutboxEvent;
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::workforce::{Person, SELF, joins, tenant};
use crate::testing::fixtures::{create, in_tenant, platform, tenant_id};

const RECRUITS: [&str; 2] = [permission::ATS_RECRUIT, permission::SELF_VIEW];
const PDF: &[u8] = b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n";

struct Office {
    recruiter: Person,
    /// Holds what keeps recruitment, but does not recruit.
    keeper: Person,
    /// Asks for people, and may not see candidates.
    asker: Person,
    /// Uploads go to a disk of the test's own, never into the project's storage.
    _disk: storage::FakeDisk,
}

/// Monday 14 December 2026.
async fn office(app: &Application, platform: &FakePlatform) -> Office {
    let _disk = storage::fake("local").unwrap();
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-rudi", "Rudi Hartono");
    joins(platform, "sub-andi", "Andi Pratama");
    let recruiter = Person::with(app, platform, "sub-rudi", &RECRUITS).await;
    let keeper = Person::with(
        app,
        platform,
        "sub-andi",
        &[permission::ATS_MANAGE, permission::SELF_VIEW],
    )
    .await;
    let asker = Person::with(
        app,
        platform,
        "sub-budi",
        &[permission::ATS_REQUEST, permission::SELF_VIEW],
    )
    .await;

    Office {
        recruiter,
        keeper,
        asker,
        _disk,
    }
}

fn form(name: &str, email: &str, phone: &str, key: &str) -> Value {
    json!({
        "full_name": name,
        "email": email,
        "phone": phone,
        "source": "job_board",
        "method": "written",
        "obtained_on": "2026-12-14",
        "client_key": key,
    })
}

fn with(mut body: Value, field: &str, value: Value) -> Value {
    body[field] = value;
    body
}

async fn listed(app: &Application, who: &Person) -> Vec<Value> {
    let page = who.get(app, "/ats/candidates").await;
    page.assert_ok().assert_inertia().prop("candidates").unwrap()["data"]
        .as_array()
        .cloned()
        .unwrap()
}

/// Registers one candidate and returns the id of the page it was sent to.
async fn registered(app: &Application, who: &Person, body: Value) -> u64 {
    let answer = who.post(app, "/ats/candidates", body).await;
    answer.assert_status(303);
    let to = answer.header("location").expect("sent to the record").to_owned();

    to.strip_prefix("/ats/candidates/")
        .expect("its own page")
        .parse()
        .unwrap()
}

async fn siti(app: &Application, who: &Person) -> u64 {
    registered(
        app,
        who,
        form("Siti Aminah", "Siti@Contoh.com", "0812-3456-7890", "k-siti"),
    )
    .await
}

async fn shown(app: &Application, who: &Person, id: u64) -> Value {
    who.get(app, &format!("/ats/candidates/{id}"))
        .await
        .assert_ok()
        .assert_inertia()
        .prop("candidate")
        .cloned()
        .expect("a candidate")
}

async fn errors(app: &Application, who: &Person) -> Value {
    let page = who.get(app, "/ats/candidates").await;

    page.assert_inertia().prop("errors").cloned().unwrap_or_default()
}

async fn trail(action: &'static str) -> Vec<AuditEvent> {
    in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq(action.to_owned()))
            .get()
            .await
            .unwrap()
    })
    .await
}

fn cv(app: &Application, who: &Person, id: u64, name: &str, bytes: &[u8]) -> TestRequest {
    who.upload(
        app,
        &format!("/ats/candidates/{id}/cv"),
        json!({}),
        "file",
        Attachment::from_data(bytes.to_vec(), name),
    )
}

fn docx() -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for name in ["[Content_Types].xml", "word/document.xml"] {
        writer.start_file(name, SimpleFileOptions::default()).unwrap();
        writer.write_all(b"<xml/>").unwrap();
    }

    writer.finish().unwrap().into_inner()
}

/// The text of one column of one candidate row, as the database holds it.
async fn stored(id: u64, column: &'static str) -> Option<String> {
    in_tenant("maju-jaya", async || {
        let statement = match column {
            "email" => db::query!("SELECT email AS value FROM ats_candidates WHERE id = {id}"),
            "email_hash" => db::query!("SELECT email_hash AS value FROM ats_candidates WHERE id = {id}"),
            "phone" => db::query!("SELECT phone AS value FROM ats_candidates WHERE id = {id}"),
            "cv_path" => db::query!("SELECT cv_path AS value FROM ats_candidates WHERE id = {id}"),
            _ => db::query!("SELECT full_name AS value FROM ats_candidates WHERE id = {id}"),
        };
        statement
            .select()
            .await
            .unwrap()
            .into_iter()
            .next()
            .and_then(|row| row.try_get::<Option<String>>("value").unwrap())
    })
    .await
}

#[laravel::test(app = create)]
async fn a_recruiter_registers_a_candidate_and_the_list_shows_no_contacts(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    let id = siti(&app, &office.recruiter).await;

    let rows = listed(&app, &office.recruiter).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["full_name"], "Siti Aminah");
    assert_eq!(rows[0]["consent_covers"], true);
    assert_eq!(rows[0]["consent_until"], "2027-12-14");
    assert!(
        rows[0].get("email").is_none() && rows[0].get("phone").is_none(),
        "{rows:?}"
    );

    let found = shown(&app, &office.recruiter, id).await;
    assert_eq!(found["email"], "siti@contoh.com");
    assert_eq!(found["phone"], "6281234567890");
    assert_eq!(found["consents"][0]["method"], "written");
    assert_eq!(found["consents"][0]["text_version"], "kandidat-v2");
    assert_eq!(found["consents"][0]["covers"], true);
    assert_eq!(found["consents"][0]["recorded_by"], "Rudi Hartono");
    // Looking at the contacts is noted, listing is not.
    assert_eq!(trail("ats.candidate_viewed").await.len(), 1);
    assert_eq!(trail("ats.candidate_created").await.len(), 1);
}

#[laravel::test(app = create)]
async fn the_same_person_is_not_kept_twice_unless_someone_says_they_differ(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let first = siti(&app, &office.recruiter).await;

    // The same email in other letters, then the same number written another way.
    for (body, reason) in [
        (form("Siti A", "SITI@contoh.com", "", "k-2"), "Email"),
        (form("Siti B", "lain@contoh.com", "+62 812 3456 7890", "k-3"), "Telepon"),
    ] {
        office
            .recruiter
            .post(&app, "/ats/candidates", body)
            .await
            .assert_redirect_back_with_errors(&["duplicate", "duplicate_id"]);
        let said = errors(&app, &office.recruiter).await;
        assert_eq!(said["duplicate_id"], first.to_string());
        assert!(said["duplicate"].as_str().unwrap().starts_with(reason), "{said}");
    }
    assert_eq!(listed(&app, &office.recruiter).await.len(), 1);

    let body = with(
        form("Siti B", "lain@contoh.com", "081234567890", "k-4"),
        "allow_duplicate",
        json!(true),
    );
    let second = registered(&app, &office.recruiter, body).await;
    let found = shown(&app, &office.recruiter, second).await;
    assert_eq!(
        found["duplicates"],
        json!([{ "id": first, "full_name": "Siti Aminah", "match": "phone" }])
    );
}

#[laravel::test(app = create)]
async fn pressing_twice_keeps_one_record_one_consent_and_one_cv(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let post = || {
        office
            .recruiter
            .post(&app, "/ats/candidates", form("Siti", "siti@contoh.com", "", "k-same"))
    };

    let (one, two) = tokio::join!(post(), post());
    one.assert_status(303);
    two.assert_status(303);
    assert_eq!(one.header("location"), two.header("location"));
    let rows = listed(&app, &office.recruiter).await;
    assert_eq!(rows.len(), 1);
    let id = rows[0]["id"].as_u64().unwrap();

    let consent = || {
        office.recruiter.post(
            &app,
            &format!("/ats/candidates/{id}/consents"),
            json!({ "method": "email", "obtained_on": "2026-12-14" }),
        )
    };
    let (a, b) = tokio::join!(consent(), consent());
    a.assert_redirect_back_without_errors();
    b.assert_redirect_back_without_errors();

    let (c, d) = tokio::join!(
        cv(&app, &office.recruiter, id, "cv.pdf", PDF),
        cv(&app, &office.recruiter, id, "cv.pdf", PDF)
    );
    c.assert_redirect_back_without_errors();
    d.assert_redirect_back_without_errors();

    let found = shown(&app, &office.recruiter, id).await;
    assert_eq!(found["consents"].as_array().unwrap().len(), 2);
    assert_eq!(trail("ats.candidate_consent_recorded").await.len(), 1);
    assert_eq!(trail("ats.candidate_cv_uploaded").await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_cv_is_judged_by_what_is_in_it_sealed_and_noted_when_taken(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = siti(&app, &office.recruiter).await;
    let path = format!("/ats/candidates/{id}/cv");

    office.recruiter.get(&app, &path).await.assert_status(404);
    for (name, bytes) in [
        ("cv.pdf", b"<!DOCTYPE html><script>alert(1)</script>".as_slice()),
        ("cv.docx", b"PK\x03\x04 not a zip".as_slice()),
        ("cv.pdf", b"MZ\x90\x00".as_slice()),
    ] {
        cv(&app, &office.recruiter, id, name, bytes)
            .await
            .assert_redirect_back_with_errors(&["file"]);
    }
    assert_eq!(shown(&app, &office.recruiter, id).await["cv"], Value::Null);

    cv(&app, &office.recruiter, id, "CV Siti.pdf", PDF)
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(shown(&app, &office.recruiter, id).await["cv"]["name"], "CV Siti.pdf");
    let taken = office.recruiter.get(&app, &path).await;
    taken.assert_ok();
    assert_eq!(taken.header("content-type"), Some("application/pdf"));
    assert_eq!(taken.header("cache-control"), Some("no-store"));
    assert!(taken.header("content-disposition").unwrap().contains("CV Siti.pdf"));
    assert_eq!(taken.text().as_bytes(), PDF);
    assert_eq!(trail("ats.candidate_cv_downloaded").await.len(), 1);

    // Sealed on disk: the file as kept does not read as the file.
    let first = stored(id, "cv_path").await.expect("kept");
    let sealed = storage::disk("local").unwrap().get(&first).await.unwrap();
    assert!(!sealed.windows(5).any(|part| part == b"%PDF-"));
    assert!(!first.to_lowercase().contains("siti"), "{first}");

    // Another file takes its place, and the old one is gone.
    cv(&app, &office.recruiter, id, "../../baru.html", &docx())
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(shown(&app, &office.recruiter, id).await["cv"]["name"], "baru.docx");
    assert!(!storage::disk("local").unwrap().exists(&first).await.unwrap());
}

#[laravel::test(app = create)]
async fn contacts_are_encrypted_at_rest_and_found_only_as_a_whole(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = siti(&app, &office.recruiter).await;

    for column in ["email", "phone"] {
        let kept = stored(id, column).await.expect("kept");
        assert!(
            !kept.contains("siti") && !kept.contains("81234567890"),
            "{column}: {kept}"
        );
    }
    // Not a hash anyone can compute from the address alone.
    let hash = stored(id, "email_hash").await.expect("hashed");
    let plain: String = <sha2::Sha256 as sha2::Digest>::digest(b"siti@contoh.com")
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(hash.len(), 64);
    assert_ne!(hash, plain);

    for (typed, expected) in [
        ("SITI@contoh.com", 1),
        ("0812 3456 7890", 1),
        ("+6281234567890", 1),
        ("aminah", 1),
        ("siti@contoh", 0),
        ("08123456789", 0),
        ("%", 0),
    ] {
        let page = office
            .recruiter
            .post(&app, "/ats/candidate-searches", json!({ "q": typed }))
            .await;
        let found = page.assert_ok().assert_inertia().prop("candidates").unwrap()["data"]
            .as_array()
            .unwrap()
            .len();
        assert_eq!(found, expected, "{typed}");
    }
}

#[laravel::test(app = create)]
async fn the_list_is_narrowed_by_source_status_and_talent_pool(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let siti = siti(&app, &office.recruiter).await;
    let body = with(form("Budi", "budi@contoh.com", "", "k-b"), "source", json!("agency"));
    registered(&app, &office.recruiter, body).await;

    let pool = format!("/ats/candidates/{siti}/talent-pool");
    for _ in 0..2 {
        office
            .recruiter
            .put(&app, &pool, json!({ "talent_pool": true }))
            .await
            .assert_redirect_back_without_errors();
    }
    assert_eq!(trail("ats.candidate_talent_pool_changed").await.len(), 1);

    let names = async |query: &str| -> Vec<String> {
        office
            .recruiter
            .get(&app, &format!("/ats/candidates?{query}"))
            .await
            .assert_ok()
            .assert_inertia()
            .prop("candidates")
            .unwrap()["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["full_name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(names("").await, ["Budi", "Siti Aminah"]);
    assert_eq!(names("source=agency").await, ["Budi"]);
    assert_eq!(names("talent_pool=true").await, ["Siti Aminah"]);
    assert_eq!(names("status=active").await.len(), 2);
    assert!(names("status=hired").await.is_empty());
}

#[laravel::test(app = create)]
async fn consent_has_to_be_current_and_a_signed_form_has_to_be_uploaded(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = siti(&app, &office.recruiter).await;
    let path = format!("/ats/candidates/{id}/consents");
    for (body, field) in [
        (
            json!({ "method": "verbal", "obtained_on": "2026-12-15" }),
            "obtained_on",
        ),
        (
            json!({ "method": "verbal", "obtained_on": "2025-12-13" }),
            "obtained_on",
        ),
        (
            json!({ "method": "uploaded_form", "obtained_on": "2026-12-14" }),
            "evidence",
        ),
        (json!({ "method": "telepati", "obtained_on": "2026-12-14" }), "method"),
    ] {
        office
            .recruiter
            .post(&app, &path, body.clone())
            .await
            .assert_redirect_back_with_errors(&[field]);
    }
    let paper = |bytes: &[u8]| {
        office.recruiter.upload(
            &app,
            &path,
            json!({ "method": "uploaded_form", "obtained_on": "2026-12-13" }),
            "evidence",
            Attachment::from_data(bytes.to_vec(), "formulir.pdf"),
        )
    };
    paper(b"<html></html>")
        .await
        .assert_redirect_back_with_errors(&["evidence"]);
    paper(PDF).await.assert_redirect_back_without_errors();

    let found = shown(&app, &office.recruiter, id).await;
    let newest = &found["consents"][0];
    assert_eq!(newest["has_evidence"], true);
    let evidence = format!("{path}/{}/evidence", newest["id"]);
    let taken = office.recruiter.get(&app, &evidence).await;
    taken.assert_ok();
    assert_eq!(taken.text().as_bytes(), PDF);
    assert_eq!(trail("ats.candidate_consent_evidence_viewed").await.len(), 1);
    office
        .recruiter
        .get(&app, &format!("{path}/999/evidence"))
        .await
        .assert_status(404);

    // Thirteen months on, the list says it has run out. The session did too, so sign in again.
    app.travel_to("2028-01-14T02:00:00Z".parse::<Timestamp>().unwrap());
    let later = Person::with(&app, &platform, "sub-rudi", &RECRUITS).await;
    let rows = listed(&app, &later).await;
    assert_eq!(rows[0]["consent_covers"], false);
}

#[laravel::test(app = create)]
async fn two_records_of_one_person_are_folded_keeping_both_histories(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let keep = registered(
        &app,
        &office.recruiter,
        form("Siti Aminah", "siti@contoh.com", "", "k-1"),
    )
    .await;
    let body = with(
        with(
            form("Siti A", "siti@contoh.com", "081234567890", "k-2"),
            "birth_date",
            json!("1998-05-04"),
        ),
        "allow_duplicate",
        json!(true),
    );
    let other = registered(&app, &office.recruiter, body).await;
    cv(&app, &office.recruiter, other, "cv.pdf", PDF)
        .await
        .assert_redirect_back_without_errors();
    let third = registered(&app, &office.recruiter, form("Budi", "budi@contoh.com", "", "k-3")).await;
    let merge = format!("/ats/candidates/{keep}/merges");

    // Records that share nothing are not folded, nor is one into itself.
    for wrong in [third, keep] {
        office
            .recruiter
            .post(&app, &merge, json!({ "duplicate_id": wrong }))
            .await
            .assert_redirect_back_with_errors(&["duplicate_id"]);
    }
    for _ in 0..2 {
        office
            .recruiter
            .post(&app, &merge, json!({ "duplicate_id": other }))
            .await
            .assert_redirect_back_without_errors();
    }

    let found = shown(&app, &office.recruiter, keep).await;
    assert_eq!(found["full_name"], "Siti Aminah");
    assert_eq!(found["phone"], "6281234567890");
    assert_eq!(found["birth_date"], "1998-05-04");
    assert_eq!(found["cv"]["name"], "cv.pdf");
    assert_eq!(found["consents"].as_array().unwrap().len(), 2);
    assert_eq!(found["duplicates"], json!([]));
    assert_eq!(listed(&app, &office.recruiter).await.len(), 2);
    assert_eq!(trail("ats.candidates_merged").await.len(), 1);
    // Nothing of the person is left behind, and the old address leads to the record kept.
    assert_eq!(stored(other, "full_name").await.as_deref(), Some(""));
    for column in ["email", "email_hash", "phone", "cv_path"] {
        assert_eq!(stored(other, column).await, None, "{column}");
    }
    office
        .recruiter
        .get(&app, &format!("/ats/candidates/{other}"))
        .await
        .assert_redirect_to(format!("/ats/candidates/{keep}"));
}

#[laravel::test(app = create)]
async fn what_is_wrong_is_said_in_indonesian_and_an_edit_is_checked_too(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let base = form("Siti", "siti@contoh.com", "", "k-1");
    for (body, field, message) in [
        (
            with(base.clone(), "full_name", json!("")),
            "full_name",
            "Isi nama lengkapnya.",
        ),
        (
            with(base.clone(), "full_name", json!("=1+1")),
            "full_name",
            "Nama paling banyak 150 karakter dan tidak diawali =, +, -, atau @.",
        ),
        (
            with(base.clone(), "email", json!("siti")),
            "email",
            "Email tidak valid.",
        ),
        (
            with(base.clone(), "phone", json!("12")),
            "phone",
            "Nomor telepon 9 sampai 15 angka.",
        ),
        (
            with(base.clone(), "email", json!("")),
            "email",
            "Isi email atau nomor telepon.",
        ),
        (
            with(base.clone(), "birth_date", json!("2026-12-14")),
            "birth_date",
            "Tanggal lahir harus sebelum hari ini.",
        ),
        (
            with(base.clone(), "source", json!("iklan")),
            "source",
            "Pilih sumbernya.",
        ),
        (
            with(base.clone(), "method", json!("")),
            "method",
            "Pilih cara persetujuan diperoleh.",
        ),
    ] {
        office
            .recruiter
            .post(&app, "/ats/candidates", body)
            .await
            .assert_redirect_back_with_errors(&[field]);
        assert_eq!(errors(&app, &office.recruiter).await[field], message, "{field}");
    }
    assert!(listed(&app, &office.recruiter).await.is_empty());

    let first = registered(&app, &office.recruiter, base).await;
    let second = registered(&app, &office.recruiter, form("Budi", "budi@contoh.com", "", "k-2")).await;
    let path = format!("/ats/candidates/{second}");
    office
        .recruiter
        .put(
            &app,
            &path,
            json!({ "full_name": "Budi", "email": "Siti@contoh.com", "source": "agency" }),
        )
        .await
        .assert_redirect_back_with_errors(&["duplicate_id"]);
    for _ in 0..2 {
        office
            .recruiter
            .put(
                &app,
                &path,
                json!({ "full_name": "Budi Santoso", "email": "budi@contoh.com", "source": "agency" }),
            )
            .await
            .assert_redirect_back_without_errors();
    }
    assert_eq!(
        shown(&app, &office.recruiter, second).await["full_name"],
        "Budi Santoso"
    );
    assert_eq!(shown(&app, &office.recruiter, first).await["full_name"], "Siti");
    let edits = trail("ats.candidate_updated").await;
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].meta.0, json!({ "fields": ["full_name", "source"] }));
}

#[laravel::test(app = create)]
async fn candidates_are_for_recruiters_only(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = siti(&app, &office.recruiter).await;
    let paths = [
        "/ats/candidates".to_owned(),
        format!("/ats/candidates/{id}"),
        format!("/ats/candidates/{id}/cv"),
        format!("/ats/candidates/{id}/consents/1/evidence"),
        "/ats/candidate-imports".to_owned(),
        "/ats/candidate-imports/template".to_owned(),
    ];

    for path in &paths {
        app.get(path.clone()).await.assert_redirect();
        for who in [&office.asker, &office.keeper] {
            who.get(&app, path).await.assert_status(403);
        }
    }
    for who in [&office.asker, &office.keeper] {
        who.post(&app, "/ats/candidates", form("X", "x@contoh.com", "", "k"))
            .await
            .assert_status(403);
        who.post(&app, "/ats/candidate-searches", json!({ "q": "siti" }))
            .await
            .assert_status(403);
        who.put(
            &app,
            &format!("/ats/candidates/{id}"),
            json!({ "full_name": "X", "email": "x@contoh.com", "source": "other" }),
        )
        .await
        .assert_status(403);
        who.put(
            &app,
            &format!("/ats/candidates/{id}/talent-pool"),
            json!({ "talent_pool": true }),
        )
        .await
        .assert_status(403);
        who.post(
            &app,
            &format!("/ats/candidates/{id}/consents"),
            json!({ "method": "verbal", "obtained_on": "2026-12-14" }),
        )
        .await
        .assert_status(403);
        who.post(
            &app,
            &format!("/ats/candidates/{id}/merges"),
            json!({ "duplicate_id": 2 }),
        )
        .await
        .assert_status(403);
        cv(&app, who, id, "cv.pdf", PDF).await.assert_status(403);
    }
}

#[laravel::test(app = create)]
async fn another_tenants_candidate_does_not_exist(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = siti(&app, &office.recruiter).await;
    cv(&app, &office.recruiter, id, "cv.pdf", PDF)
        .await
        .assert_redirect_back_without_errors();
    // Sari works for Sentosa too, and recruits there.
    let sari = Person::with(&app, &platform, "sub-sari", &SELF).await;
    app.post("/workspace")
        .with_cookies_from(&sari.cookies)
        .form([("tenant", tenant_id("sentosa"))])
        .await
        .assert_redirect();
    app.get("/dashboard").with_cookies_from(&sari.cookies).await.assert_ok();
    let maju = tenant().await;
    in_tenant("sentosa", async || {
        let sentosa = Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("sentosa")))
            .await
            .unwrap()
            .unwrap();
        assert_ne!(sentosa.id, maju.id);
        let user = crate::shared::auth::User::first_where(crate::shared::auth::User::sub.eq("sub-sari".to_owned()))
            .await
            .unwrap()
            .unwrap();
        access::sync_access(&user, &sentosa, &[], &[permission::ATS_RECRUIT.to_owned()])
            .await
            .unwrap();
    })
    .await;

    assert!(listed(&app, &sari).await.is_empty());
    for path in [
        format!("/ats/candidates/{id}"),
        format!("/ats/candidates/{id}/cv"),
        format!("/ats/candidates/{id}/consents/1/evidence"),
    ] {
        sari.get(&app, &path).await.assert_status(404);
    }
}

#[laravel::test(app = create)]
async fn nothing_of_a_person_reaches_the_trail_the_outbox_or_the_session(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = siti(&app, &office.recruiter).await;
    cv(&app, &office.recruiter, id, "CV Siti Aminah.pdf", PDF)
        .await
        .assert_redirect_back_without_errors();
    shown(&app, &office.recruiter, id).await;
    office
        .recruiter
        .get(&app, &format!("/ats/candidates/{id}/cv"))
        .await
        .assert_ok();
    let refused = office
        .recruiter
        .post(
            &app,
            "/ats/candidates",
            form("Budi Rahasia", "rahasia@contoh.com", "1", "k-9"),
        )
        .await;
    refused.assert_redirect_back_with_errors(&["phone"]);
    refused
        .assert_session_missing("_old_input.email")
        .assert_session_missing("_old_input.full_name")
        .assert_session_missing("_old_input.phone");

    let (audits, events) = in_tenant("maju-jaya", async || {
        (
            AuditEvent::query().get().await.unwrap(),
            OutboxEvent::query().get().await.unwrap(),
        )
    })
    .await;
    assert!(!events.is_empty());
    let said = format!(
        "{}{}",
        audits
            .iter()
            .map(|one| format!("{} {:?} {}", one.action, one.subject, one.meta.0))
            .collect::<String>(),
        events
            .iter()
            .map(|one| format!("{:?}", serde_json::to_value(one).unwrap()))
            .collect::<String>(),
    )
    .to_lowercase();
    for secret in ["siti", "contoh", "81234567890", "rahasia"] {
        assert!(!said.contains(secret), "{secret} in {said}");
    }
}

const HEADER: &str = "full_name,email,phone,birth_date,source,source_note\n";

fn file(app: &Application, who: &Person, csv: &str, body: Value) -> TestRequest {
    who.upload(
        app,
        "/ats/candidate-imports",
        body,
        "file",
        Attachment::from_data(csv.as_bytes().to_vec(), "kandidat.csv"),
    )
}

fn consented(confirm: bool) -> Value {
    json!({ "method": "written", "obtained_on": "2026-12-10", "confirm": confirm })
}

fn preview_of(page: &TestResponse) -> Value {
    page.assert_ok()
        .assert_inertia()
        .prop("preview")
        .cloned()
        .expect("a preview")
}

#[laravel::test(app = create)]
async fn an_import_shows_what_it_would_do_and_saves_nothing_while_a_row_is_wrong(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    siti(&app, &office.recruiter).await;
    let good = format!(
        "{HEADER}Budi,budi@contoh.com,81234000001,1995-01-02,agency,Agensi A\n\
         Siti Lain,SITI@contoh.com,,,,\n\
         Cici,,0812-3400-0002,,,\n\
         Cici Lagi,,+62 812 3400 0002,,,\n"
    );
    let bad = format!("{good}=HYPERLINK(1),x@contoh.com,,,,\nDodi,,,,,\n");

    let page = file(&app, &office.recruiter, &bad, consented(false)).await;
    let preview = preview_of(&page);
    assert_eq!(
        (
            preview["new"].as_u64(),
            preview["duplicate"].as_u64(),
            preview["error"].as_u64()
        ),
        (Some(2), Some(2), Some(2))
    );
    let row = |number: u64| {
        preview["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["row"] == number)
            .cloned()
            .unwrap()
    };
    assert_eq!(row(3)["message"], "Email sama dengan kandidat yang sudah ada.");
    assert_eq!(row(5)["message"], "Telepon sama dengan baris 4.");
    assert_eq!(row(6)["outcome"], "error");
    assert_eq!(row(7)["message"], "Isi email atau nomor telepon.");

    // Asking to save a file with wrong rows saves nothing.
    let refused = file(&app, &office.recruiter, &bad, consented(true)).await;
    assert_eq!(preview_of(&refused)["error"], 2);
    assert_eq!(listed(&app, &office.recruiter).await.len(), 1);

    let done = file(&app, &office.recruiter, &good, consented(true)).await;
    done.assert_redirect_to("/ats/candidates");
    let rows = listed(&app, &office.recruiter).await;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["full_name"], "Cici");
    assert_eq!(rows[0]["consent_until"], "2027-12-10");
    let budi = shown(&app, &office.recruiter, rows[1]["id"].as_u64().unwrap()).await;
    assert_eq!(budi["phone"], "6281234000001");
    assert_eq!(budi["source"], "agency");
    assert_eq!(budi["consents"][0]["method"], "written");

    // The same file again finds everyone there.
    let again = file(&app, &office.recruiter, &good, consented(true)).await;
    again.assert_redirect_to("/ats/candidates");
    assert_eq!(listed(&app, &office.recruiter).await.len(), 3);
    assert_eq!(trail("ats.candidates_imported").await.len(), 1);
}

#[laravel::test(app = create)]
async fn an_import_needs_its_columns_a_way_of_consenting_and_a_readable_file(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let one = format!("{HEADER}Budi,budi@contoh.com,,,,\n");

    for (csv, message) in [
        (
            "nama,email\nBudi,budi@contoh.com\n",
            "Kolom full_name tidak ada di baris judul.",
        ),
        ("full_name\nBudi\n", "Baris judul harus memuat kolom email atau phone."),
        (HEADER, "Berkas tidak berisi baris data."),
    ] {
        let page = file(&app, &office.recruiter, csv, consented(false)).await;
        assert_eq!(preview_of(&page)["rows"][0]["message"], message);
    }
    // A signed form is one person's paper, and cannot stand for a file.
    file(
        &app,
        &office.recruiter,
        &one,
        with(consented(true), "method", json!("uploaded_form")),
    )
    .await
    .assert_redirect_back_with_errors(&["method"]);
    file(
        &app,
        &office.recruiter,
        &one,
        with(consented(true), "obtained_on", json!("2025-01-01")),
    )
    .await
    .assert_redirect_back_with_errors(&["obtained_on"]);
    assert!(listed(&app, &office.recruiter).await.is_empty());

    let template = office.recruiter.get(&app, "/ats/candidate-imports/template").await;
    template.assert_ok();
    let text = template.text();
    assert!(
        text.trim_start_matches('\u{FEFF}')
            .starts_with("full_name,email,phone,birth_date,source,source_note"),
        "{text}"
    );
    // The example is nobody's real address.
    assert!(text.contains("contoh.com"), "{text}");
}

/// A consent typed in late for an earlier day does not hide the one that holds longer.
#[laravel::test(app = create)]
async fn the_page_and_the_list_agree_on_whether_a_consent_still_holds(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = siti(&app, &office.recruiter).await;
    office
        .recruiter
        .post(
            &app,
            &format!("/ats/candidates/{id}/consents"),
            json!({ "method": "verbal", "obtained_on": "2026-01-05" }),
        )
        .await
        .assert_redirect_back_without_errors();

    app.travel_to("2027-01-10T02:00:00Z".parse::<Timestamp>().unwrap());
    let recruiter = Person::with(&app, &platform, "sub-rudi", &RECRUITS).await;

    assert_eq!(listed(&app, &recruiter).await[0]["consent_covers"], true);
    assert_eq!(shown(&app, &recruiter, id).await["consent_covers"], true);
}
