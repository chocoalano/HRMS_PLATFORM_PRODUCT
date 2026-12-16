//! Requisitions over HTTP: who may see and do what, what is refused, and the whole run.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, reports_to, tenant};
use crate::testing::fixtures::{api, bearers, create, in_tenant, platform, tenant_id};

const ASKS: [&str; 2] = [permission::ATS_REQUEST, permission::SELF_VIEW];
const HR: [&str; 4] = [
    permission::ATS_MANAGE,
    permission::ATS_RECRUIT,
    permission::ATS_REQUEST,
    permission::SELF_VIEW,
];
const RECRUITS: [&str; 2] = [permission::ATS_RECRUIT, permission::SELF_VIEW];

struct Office {
    hr: Person,
    recruiter: Person,
    /// Asks, and reports to Andi.
    budi: Person,
    /// Answers for Budi, holding nothing of recruitment.
    andi: Person,
    /// Asks too, and sees only her own.
    rina: Person,
    fina: Person,
}

/// Monday 14 December 2026.
async fn office(app: &Application, platform: &FakePlatform) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-andi", "Andi Pratama");
    joins(platform, "sub-rina", "Rina Putri");
    joins(platform, "sub-rudi", "Rudi Hartono");
    joins(platform, "sub-fina", "Fina Rahma");
    let hr = Person::with(app, platform, "sub-sari", &HR).await;
    let recruiter = Person::with(app, platform, "sub-rudi", &RECRUITS).await;
    let budi = Person::with(app, platform, "sub-budi", &ASKS).await;
    let andi = Person::with(app, platform, "sub-andi", &SELF).await;
    let rina = Person::with(app, platform, "sub-rina", &ASKS).await;
    let fina = Person::with(app, platform, "sub-fina", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    employee("E-3", "Rina Putri", "2023-01-02", Some("sub-rina")).await;
    employee("E-4", "Sari Wijaya", "2019-01-07", Some("sub-sari")).await;
    reports_to(budi_id, andi_id).await;

    Office {
        hr,
        recruiter,
        budi,
        andi,
        rina,
        fina,
    }
}

fn form(title: &str, key: &str) -> Value {
    json!({
        "title": title,
        "position_title": "Kasir",
        "headcount": 2,
        "reason": "expansion",
        "salary_min": 5_000_000,
        "salary_max": 6_000_000,
        "target_date": "2027-02-01",
        "client_key": key,
    })
}

fn with(mut body: Value, field: &str, value: Value) -> Value {
    body[field] = value;
    body
}

async fn listed(app: &Application, who: &Person) -> Vec<Value> {
    who.list(app, "/ats/requisitions", "requisitions").await
}

async fn asked(app: &Application, who: &Person, title: &str, key: &str) -> u64 {
    who.post(app, "/ats/requisitions", form(title, key))
        .await
        .assert_redirect_back_without_errors();

    listed(app, who)
        .await
        .iter()
        .find(|one| one["title"] == title)
        .expect("listed")["id"]
        .as_u64()
        .unwrap()
}

async fn submit(app: &Application, who: &Person, id: u64) {
    who.post(app, &format!("/ats/requisitions/{id}/submission"), json!({}))
        .await
        .assert_redirect_back_without_errors();
}

async fn shown(app: &Application, who: &Person, id: u64) -> Value {
    who.get(app, &format!("/ats/requisitions/{id}"))
        .await
        .assert_ok()
        .assert_inertia()
        .prop("requisition")
        .cloned()
        .expect("a requisition")
}

fn status_path(id: u64) -> String {
    format!("/ats/requisition-status/{id}")
}

#[laravel::test(app = create)]
async fn a_requisition_is_asked_approved_in_the_inbox_opened_and_closed(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    let id = asked(&app, &office.budi, "Tambahan kasir", "k-1").await;
    let draft = shown(&app, &office.budi, id).await;
    assert_eq!(draft["status"], "draft");
    assert_eq!(draft["number"], "REQ-2026-0001");
    assert_eq!(draft["requester"], "Budi Santoso");
    submit(&app, &office.budi, id).await;

    let waiting = office.andi.list(&app, "/approvals", "waiting").await;
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0]["subject"], "requisition");
    assert_eq!(waiting[0]["title"], "REQ-2026-0001 Tambahan kasir");
    let detail = waiting[0]["detail"].as_str().unwrap();
    assert!(detail.contains("2 orang untuk Kasir"), "{detail}");
    assert!(detail.contains("Rp 5.000.000 sampai Rp 6.000.000"), "{detail}");
    assert!(detail.contains("target 01/02/2027"), "{detail}");
    let decide = waiting[0]["decide_url"].as_str().unwrap().to_owned();
    assert_eq!(decide, format!("/ats/requisition-decisions/{id}"));
    office
        .andi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_without_errors();
    // Answered once.
    office
        .andi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_with_errors(&["decision"]);
    assert_eq!(shown(&app, &office.budi, id).await["status"], "approved");

    let path = status_path(id);
    office
        .budi
        .post(&app, &path, json!({ "action": "open" }))
        .await
        .assert_status(403);
    office
        .recruiter
        .post(&app, &path, json!({ "action": "open" }))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(shown(&app, &office.budi, id).await["status"], "open");
    office
        .recruiter
        .post(&app, &path, json!({ "action": "headcount", "headcount": 1 }))
        .await
        .assert_status(403);
    office
        .hr
        .post(&app, &path, json!({ "action": "headcount", "headcount": 3 }))
        .await
        .assert_redirect_back_with_errors(&["headcount"]);
    office
        .hr
        .post(&app, &path, json!({ "action": "headcount", "headcount": 1 }))
        .await
        .assert_redirect_back_without_errors();
    office
        .recruiter
        .post(&app, &path, json!({ "action": "close" }))
        .await
        .assert_redirect_back_with_errors(&["reason"]);
    office
        .recruiter
        .post(&app, &path, json!({ "action": "close", "reason": "Sudah cukup" }))
        .await
        .assert_redirect_back_without_errors();
    let closed = shown(&app, &office.budi, id).await;
    assert_eq!(
        (closed["status"].as_str(), closed["headcount"].as_u64()),
        (Some("closed"), Some(1))
    );
    office
        .hr
        .post(&app, &path, json!({ "action": "resume" }))
        .await
        .assert_redirect_back_with_errors(&["action"]);
}

#[laravel::test(app = create)]
async fn rejecting_needs_a_reason_and_ends_the_request(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = asked(&app, &office.budi, "Tambahan kasir", "k-1").await;
    submit(&app, &office.budi, id).await;
    let path = format!("/ats/requisition-decisions/{id}");

    office
        .andi
        .put(&app, &path, json!({ "approved": false, "level": 1 }))
        .await
        .assert_redirect_back_with_errors(&["note"]);
    office
        .andi
        .put(
            &app,
            &path,
            json!({ "approved": false, "level": 1, "note": "Anggaran habis" }),
        )
        .await
        .assert_redirect_back_without_errors();
    let found = shown(&app, &office.budi, id).await;
    assert_eq!(
        (found["status"].as_str(), found["decision_note"].as_str()),
        (Some("rejected"), Some("Anggaran habis"))
    );
    office
        .hr
        .post(&app, &status_path(id), json!({ "action": "open" }))
        .await
        .assert_redirect_back_with_errors(&["action"]);
}

#[laravel::test(app = create)]
async fn nobody_approves_their_own_requisition(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = asked(&app, &office.hr, "Tambahan staf HR", "k-1").await;
    submit(&app, &office.hr, id).await;
    let path = format!("/ats/requisition-decisions/{id}");

    office
        .hr
        .put(&app, &path, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_with_errors(&["decision"]);
    assert_eq!(shown(&app, &office.hr, id).await["status"], "pending");
}

#[laravel::test(app = create)]
async fn someone_who_only_asks_sees_and_changes_their_own(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let budis = asked(&app, &office.budi, "Kasir Budi", "k-1").await;
    let rinas = asked(&app, &office.rina, "Kasir Rina", "k-2").await;

    let titles = |rows: Vec<Value>| -> Vec<String> {
        rows.iter()
            .map(|one| one["title"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(titles(listed(&app, &office.budi).await), ["Kasir Budi"]);
    assert_eq!(titles(listed(&app, &office.hr).await), ["Kasir Rina", "Kasir Budi"]);
    assert_eq!(listed(&app, &office.recruiter).await.len(), 2);

    let other = format!("/ats/requisitions/{rinas}");
    office.budi.get(&app, &other).await.assert_status(404);
    office
        .budi
        .put(&app, &other, form("Diubah", "x"))
        .await
        .assert_status(404);
    office
        .budi
        .post(&app, &format!("{other}/submission"), json!({}))
        .await
        .assert_status(404);
    office
        .budi
        .post(&app, &status_path(rinas), json!({ "action": "cancel" }))
        .await
        .assert_status(404);
    office
        .budi
        .put(
            &app,
            &format!("/ats/requisition-decisions/{rinas}"),
            json!({ "approved": true, "level": 1 }),
        )
        .await
        .assert_status(404);
    office.budi.get(&app, "/ats/requisitions/999").await.assert_status(404);

    // Seen by whoever keeps recruitment, who may still not rewrite another's.
    let budi_path = format!("/ats/requisitions/{budis}");
    office.hr.get(&app, &budi_path).await.assert_ok();
    office
        .hr
        .put(&app, &budi_path, form("Diubah HR", "x"))
        .await
        .assert_status(403);
    office
        .hr
        .post(&app, &status_path(budis), json!({ "action": "cancel" }))
        .await
        .assert_status(403);
    assert_eq!(titles(listed(&app, &office.rina).await), ["Kasir Rina"]);
}

#[laravel::test(app = create)]
async fn without_a_part_in_recruitment_the_pages_and_forms_are_forbidden(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = asked(&app, &office.budi, "Kasir", "k-1").await;

    app.get("/ats/requisitions").await.assert_redirect();
    app.get(format!("/ats/requisitions/{id}")).await.assert_redirect();

    office.fina.get(&app, "/ats/requisitions").await.assert_status(403);
    office
        .fina
        .get(&app, &format!("/ats/requisitions/{id}"))
        .await
        .assert_status(403);
    office
        .fina
        .post(&app, "/ats/requisitions", form("Kasir", "k-2"))
        .await
        .assert_status(403);
    office
        .fina
        .post(&app, &status_path(id), json!({ "action": "open" }))
        .await
        .assert_status(403);
    // Recruiting is not asking.
    office
        .recruiter
        .post(&app, "/ats/requisitions", form("Kasir", "k-3"))
        .await
        .assert_status(403);
}

#[laravel::test(app = create)]
async fn another_tenants_requisition_does_not_exist(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = asked(&app, &office.budi, "Kasir", "k-1").await;

    app.post("/workspace")
        .with_cookies_from(&office.hr.cookies)
        .form([("tenant", tenant_id("sentosa"))])
        .await
        .assert_redirect();
    office.hr.get(&app, "/dashboard").await.assert_ok();
    let maju: Tenant = tenant().await;
    in_tenant("sentosa", async || {
        let sentosa = Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("sentosa")))
            .await
            .unwrap()
            .unwrap();
        assert_ne!(sentosa.id, maju.id);
        let user = crate::shared::auth::User::first_where(crate::shared::auth::User::sub.eq("sub-sari"))
            .await
            .unwrap()
            .unwrap();
        access::sync_access(&user, &sentosa, &[], &[permission::ATS_MANAGE.to_owned()])
            .await
            .unwrap();
    })
    .await;

    office.hr.get(&app, "/ats/requisitions").await.assert_ok();
    assert!(listed(&app, &office.hr).await.is_empty());
    office
        .hr
        .get(&app, &format!("/ats/requisitions/{id}"))
        .await
        .assert_status(404);
}

#[laravel::test(app = create)]
async fn what_is_wrong_is_said_in_indonesian_under_its_field(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let refused = [
        ("title", json!(""), "Isi judul permintaannya."),
        ("headcount", json!(0), "Jumlah orang antara 1 dan 1000."),
        ("headcount", json!("dua"), "Jumlah orang harus berupa angka bulat."),
        ("salary_min", json!(-5), "Gaji terendah harus lebih dari nol."),
        ("salary_min", json!(0), "Gaji terendah harus lebih dari nol."),
        (
            "salary_max",
            json!(4_000_000),
            "Rentang gaji harus lebih dari nol, dan gaji tertinggi tidak di bawah gaji terendah.",
        ),
        (
            "target_date",
            json!("2026-12-13"),
            "Tanggal target tidak boleh sudah lewat.",
        ),
        ("reason", json!("karena"), "Pilih alasannya."),
        (
            "department_id",
            json!(999),
            "Departemen itu tidak ada atau sudah diarsipkan.",
        ),
    ];

    for (field, value, message) in refused {
        office
            .budi
            .post(&app, "/ats/requisitions", with(form("Kasir", "k"), field, value))
            .await
            .assert_redirect_back_with_errors(&[field]);
        let seen = office.budi.get(&app, "/ats/requisitions").await;
        assert_eq!(seen.assert_inertia().prop("errors").unwrap()[field], message, "{field}");
    }
    assert!(listed(&app, &office.budi).await.is_empty());
}

#[laravel::test(app = create)]
async fn an_account_without_an_employee_record_cannot_ask(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    let seen = office.recruiter.get(&app, "/ats/requisitions").await;
    assert_eq!(seen.assert_ok().assert_inertia().prop("linked").unwrap(), false);
    joins(&platform, "sub-eka", "Eka Putra");
    let eka = Person::with(&app, &platform, "sub-eka", &ASKS).await;
    eka.post(&app, "/ats/requisitions", form("Kasir", "k-1"))
        .await
        .assert_redirect_back_with_errors(&["title"]);
}

#[laravel::test(app = create)]
async fn pressing_twice_makes_one_requisition_and_each_new_one_takes_the_next_number(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let post = |key: &'static str| office.budi.post(&app, "/ats/requisitions", form("Kasir", key));

    let (one, two) = tokio::join!(post("same"), post("same"));
    one.assert_redirect_back_without_errors();
    two.assert_redirect_back_without_errors();
    assert_eq!(listed(&app, &office.budi).await.len(), 1);

    let (a, b, c) = tokio::join!(post("a"), post("b"), post("c"));
    for answer in [a, b, c] {
        answer.assert_redirect_back_without_errors();
    }
    let mut numbers: Vec<String> = listed(&app, &office.budi)
        .await
        .iter()
        .map(|one| one["number"].as_str().unwrap().to_owned())
        .collect();
    numbers.sort();
    assert_eq!(
        numbers,
        ["REQ-2026-0001", "REQ-2026-0002", "REQ-2026-0003", "REQ-2026-0004"]
    );
}

#[laravel::test(app = create)]
async fn a_requisition_is_not_offered_through_the_api(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = asked(&app, &office.budi, "Kasir", "k-1").await;
    submit(&app, &office.budi, id).await;
    assert_eq!(office.andi.list(&app, "/approvals", "waiting").await.len(), 1);

    let _api = bearers();
    let answered = api::get(&app, "sub-andi", "/approvals").await;
    let waiting = api::body(answered.assert_ok());
    assert_eq!(waiting["data"], json!([]));
}

/// Nothing carries out an approval that was given by the clock, so it may not be promised.
#[laravel::test(app = create)]
async fn a_requisition_is_never_agreed_to_because_its_time_ran_out(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let rule =
        |on_overdue: &str| json!({ "subject": "requisition", "levels": 1, "hours": 24, "on_overdue": on_overdue });

    office
        .hr
        .put(&app, "/approval-rules", rule("approve"))
        .await
        .assert_redirect_back_with_errors(&["on_overdue"]);
    office
        .hr
        .put(&app, "/approval-rules", rule("escalate"))
        .await
        .assert_redirect_back_without_errors();
}
