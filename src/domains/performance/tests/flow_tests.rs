//! The goals of a cycle over HTTP: HR opens it, a person writes and sends their set, their manager
//! answers, and progress is recorded with evidence. And everyone who may not.

use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::organization::records::Department;
use crate::domains::organization::{self, DepartmentDetails, manage_structure};
use crate::domains::performance::{Viewer, manage_goals, ports};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::events::OutboxEvent;
use crate::shared::notifications::InAppNotification;
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, reports_to, tenant, works_in};
use crate::testing::fixtures::{create, in_tenant, platform, tenant_id};

pub(super) const PDF: &[u8] = b"%PDF-1.4\n1 0 obj\n<<>>\nendobj\ntrailer\n<<>>\n%%EOF\n";

const HR: [&str; 2] = [permission::PERFORMANCE_MANAGE, permission::SELF_VIEW];

/// Sari keeps performance; Budi, of operations, reports to Andi; Citra is a colleague of neither.
pub(super) struct Office {
    pub hr: Person,
    pub budi: Person,
    pub andi: Person,
    pub citra: Person,
    pub budi_id: u64,
    pub citra_id: u64,
}

/// Monday 14 December 2026.
///
/// Boxed wherever it is called: a debug build's test thread has no room for one future holding all
/// of a flow.
pub(super) async fn office(app: &Application, platform: &FakePlatform) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-andi", "Andi Pratama");
    joins(platform, "sub-citra", "Citra Ayu");
    let hr = Person::with(app, platform, "sub-sari", &HR).await;
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let andi = Person::with(app, platform, "sub-andi", &SELF).await;
    let citra = Person::with(app, platform, "sub-citra", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    let citra_id = employee("E-3", "Citra Ayu", "2023-07-03", Some("sub-citra")).await;
    works_in(budi_id, "Operasional").await;
    reports_to(budi_id, andi_id).await;

    Office {
        hr,
        budi,
        andi,
        citra,
        budi_id,
        citra_id,
    }
}

/// A form as the page posts it, which is JSON.
pub(super) fn posting(app: &Application, who: &Person, path: &str, mut body: Value) -> TestRequest {
    body["tenant"] = json!(tenant_id("maju-jaya"));
    app.post(path)
        .with_cookies_from(&who.cookies)
        .from("/dashboard")
        .json(body)
        .header("x-inertia", "true")
        .header("accept", "text/html, application/xhtml+xml")
}

pub(super) fn putting(app: &Application, who: &Person, path: &str, mut body: Value) -> TestRequest {
    body["tenant"] = json!(tenant_id("maju-jaya"));
    app.put(path)
        .with_cookies_from(&who.cookies)
        .from("/dashboard")
        .json(body)
        .header("x-inertia", "true")
        .header("accept", "text/html, application/xhtml+xml")
}

pub(super) async fn page(app: &Application, who: &Person, path: &str, prop: &str) -> Value {
    who.get(app, path)
        .await
        .assert_ok()
        .assert_inertia()
        .prop(prop)
        .cloned()
        .unwrap_or_else(|| panic!("no {prop} on {path}"))
}

/// What the next page says was wrong with the last thing sent.
async fn said(app: &Application, who: &Person, field: &str) -> String {
    let answer = who.get(app, "/performance/my-goals").await;
    let errors = answer.assert_inertia().prop("errors").cloned().unwrap_or_default();

    errors[field]
        .as_str()
        .unwrap_or_else(|| panic!("no error on {field}: {errors}"))
        .to_owned()
}

pub(super) fn cycle_fields(name: &str) -> Value {
    json!({
        "name": name,
        "starts_on": "2027-01-01",
        "ends_on": "2027-03-31",
        "join_until": "2026-12-31",
        "scope_kind": "all",
        "cadence": "biweekly",
        "kpi_weight": 70,
        "competency_weight": 30,
        "manager_weight": 50,
        "self_weight": 10,
        "peer_weight": 25,
        "subordinate_weight": 15,
        "anonymity_threshold": 3,
        "achievement_cap": 120,
    })
}

/// A draft cycle made by HR.
pub(super) async fn draft_cycle(app: &Application, office: &Office) -> u64 {
    posting(app, &office.hr, "/performance/cycles", cycle_fields("Semester 1 2027"))
        .await
        .assert_status(303);

    page(app, &office.hr, "/performance/cycles", "cycles").await[0]["id"]
        .as_u64()
        .expect("the cycle")
}

pub(super) async fn advance(app: &Application, office: &Office, cycle: u64, status: &str) {
    posting(
        app,
        &office.hr,
        &format!("/performance/cycles/{cycle}/advancements"),
        json!({ "status": status }),
    )
    .await
    .assert_redirect();
}

pub(super) async fn open_cycle(app: &Application, office: &Office) -> u64 {
    let cycle = draft_cycle(app, office).await;
    advance(app, office, cycle, "goal_setting").await;

    cycle
}

pub(super) fn kpi(cycle: u64, employee: u64, title: &str, weight: u32, target: &str) -> Value {
    json!({
        "cycle_id": cycle,
        "level": "individual",
        "employee_id": employee,
        "kind": "kpi",
        "title": title,
        "weight": weight,
        "measures": [{ "direction": "maximize", "target": target, "unit": "tiket" }],
    })
}

pub(super) async fn write(app: &Application, who: &Person, body: Value) {
    posting(app, who, "/performance/goals", body).await.assert_redirect();
}

pub(super) async fn plan(app: &Application, who: &Person) -> Value {
    page(app, who, "/performance/my-goals", "plan").await
}

pub(super) async fn submit(app: &Application, who: &Person, cycle: u64, employee: u64) {
    posting(
        app,
        who,
        &format!("/performance/cycles/{cycle}/submission"),
        json!({ "employee_id": employee }),
    )
    .await
    .assert_redirect();
}

pub(super) fn decision(cycle: u64, employee: u64) -> String {
    format!("/performance/cycles/{cycle}/plans/{employee}")
}

pub(super) async fn approve(app: &Application, who: &Person, cycle: u64, employee: u64) -> TestResponse {
    putting(app, who, &decision(cycle, employee), json!({ "approved": true })).await
}

/// Budi's set of two goals, sent to Andi.
async fn sent(app: &Application, office: &Office) -> u64 {
    let cycle = open_cycle(app, office).await;
    write(
        app,
        &office.budi,
        kpi(cycle, office.budi_id, "Tiket selesai", 60, "100"),
    )
    .await;
    write(
        app,
        &office.budi,
        kpi(cycle, office.budi_id, "Kepuasan pelanggan", 40, "90"),
    )
    .await;
    submit(app, &office.budi, cycle, office.budi_id).await;

    cycle
}

pub(super) async fn trail(action: &'static str) -> usize {
    in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq(action.to_owned()))
            .get()
            .await
            .unwrap()
            .len()
    })
    .await
}

pub(super) async fn published(name: &'static str) -> usize {
    in_tenant("maju-jaya", async || {
        OutboxEvent::query()
            .filter(OutboxEvent::name.eq(name.to_owned()))
            .get()
            .await
            .unwrap()
            .len()
    })
    .await
}

/// The titles of what waits in someone's bell.
pub(super) async fn told(sub: &'static str) -> Vec<String> {
    in_tenant("maju-jaya", async || {
        InAppNotification::query()
            .filter(InAppNotification::user_sub.eq(sub.to_owned()) & InAppNotification::read_at.is_null())
            .order_by(InAppNotification::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|one| one.title)
            .filter(|title| title.contains("Target") || title.contains("Siklus") || title.contains("check-in"))
            .collect()
    })
    .await
}

fn checkins_of(goal: &Value) -> String {
    format!("/performance/goals/{}/checkins", goal["id"])
}

#[laravel::test(app = create)]
async fn a_set_of_goals_is_written_sent_approved_and_its_progress_recorded(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;
    let cycle = Box::pin(sent(&app, &office)).await;

    assert!(
        told("sub-budi")
            .await
            .contains(&"Siklus Semester 1 2027 dibuka. Susun target Anda.".to_owned())
    );
    assert_eq!(
        told("sub-andi").await.last().unwrap(),
        "Target Budi Santoso menunggu persetujuan Anda"
    );
    let waiting = plan(&app, &office.budi).await;
    assert_eq!(waiting["status"], "submitted");
    assert_eq!(waiting["total_weight"], 100);
    assert_eq!(waiting["can_check_in"], false);

    // Andi finds Budi among his people.
    let team = page(
        &app,
        &office.andi,
        &format!("/performance/team-goals?cycle={cycle}&employee={}", office.budi_id),
        "team",
    )
    .await;
    assert_eq!(team.as_array().unwrap().len(), 1);
    assert_eq!(team[0]["name"], "Budi Santoso");
    let theirs = page(
        &app,
        &office.andi,
        &format!("/performance/team-goals?cycle={cycle}&employee={}", office.budi_id),
        "plan",
    )
    .await;
    assert_eq!(theirs["can_decide"], true);
    assert_eq!(theirs["can_edit"], false);
    approve(&app, &office.andi, cycle, office.budi_id)
        .await
        .assert_status(303);
    approve(&app, &office.andi, cycle, office.budi_id)
        .await
        .assert_status(303);

    let approved = plan(&app, &office.budi).await;
    assert_eq!(approved["status"], "approved");
    assert!(
        told("sub-budi")
            .await
            .contains(&"Target Anda di Semester 1 2027 disetujui".to_owned())
    );
    assert_eq!(trail("performance.plan_approved").await, 1);
    assert_eq!(published("hrms.performance.plan_approved.v1").await, 1);

    // Progress is recorded once the cycle runs.
    let goal = approved["goals"][0].clone();
    let value = json!({
        "note": "Separuh jalan",
        "values[0][measure_id]": goal["measures"][0]["id"],
        "values[0][value]": "80",
        "client_key": "cek-1",
    });
    office
        .budi
        .post(&app, &checkins_of(&goal), value.clone())
        .await
        .assert_status(302);
    assert_eq!(
        said(&app, &office.budi, "note").await,
        "Check-in dibuka saat siklus sedang berjalan."
    );
    advance(&app, &office, cycle, "in_progress").await;
    for _ in 0..2 {
        office
            .budi
            .upload(
                &app,
                &checkins_of(&goal),
                value.clone(),
                "evidence",
                Attachment::from_data(PDF.to_vec(), "laporan.pdf"),
            )
            .await
            .assert_status(303);
    }

    let recorded = plan(&app, &office.budi).await;
    let goal = &recorded["goals"][0];
    assert_eq!(goal["achievement"], "80", "{goal}");
    assert_eq!(goal["measures"][0]["actual"], "80");
    assert_eq!(goal["checkins"].as_array().unwrap().len(), 1, "the same form twice");
    assert_eq!(goal["checkins"][0]["note"], "Separuh jalan");
    assert_eq!(goal["checkins"][0]["evidence_name"], "laporan.pdf");
    // 60 of the weight reached 80, the other 40 nothing yet.
    assert_eq!(recorded["progress"], "48");

    let file = format!("/performance/checkins/{}/evidence", goal["checkins"][0]["id"]);
    office
        .andi
        .get(&app, &file)
        .await
        .assert_ok()
        .assert_download("laporan.pdf");
    office.citra.get(&app, &file).await.assert_not_found();
    assert_eq!(trail("performance.evidence_viewed").await, 1);
}

#[laravel::test(app = create)]
async fn only_the_manager_or_hr_sees_and_answers_a_persons_goals_and_never_the_person(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;
    let cycle = Box::pin(sent(&app, &office)).await;
    let goal = plan(&app, &office.budi).await["goals"][0]["id"].as_u64().unwrap();
    let look = format!("/performance/team-goals?cycle={cycle}&employee={}", office.budi_id);

    // To a colleague there is nothing there.
    office.citra.get(&app, &look).await.assert_not_found();
    approve(&app, &office.citra, cycle, office.budi_id)
        .await
        .assert_not_found();
    posting(
        &app,
        &office.citra,
        "/performance/goals",
        kpi(cycle, office.budi_id, "Sisipan", 10, "1"),
    )
    .await
    .assert_not_found();
    putting(
        &app,
        &office.citra,
        &format!("/performance/goals/{goal}"),
        kpi(cycle, office.budi_id, "Diganti", 60, "1"),
    )
    .await
    .assert_not_found();
    office
        .citra
        .delete(&app, &format!("/performance/goals/{goal}"))
        .await
        .assert_not_found();
    office
        .citra
        .post(
            &app,
            &format!("/performance/goals/{goal}/checkins"),
            json!({ "note": "halo" }),
        )
        .await
        .assert_not_found();

    // Nobody answers their own.
    approve(&app, &office.budi, cycle, office.budi_id)
        .await
        .assert_status(303);
    assert_eq!(
        said(&app, &office.budi, "decision").await,
        "Anda tidak bisa menyetujui target Anda sendiri."
    );
    // The manager reads but does not write.
    putting(
        &app,
        &office.andi,
        &format!("/performance/goals/{goal}"),
        kpi(cycle, office.budi_id, "Diganti", 60, "1"),
    )
    .await
    .assert_forbidden();
    assert_eq!(plan(&app, &office.budi).await["status"], "submitted");

    // HR may, on the manager's behalf.
    office.hr.get(&app, &look).await.assert_ok();
    approve(&app, &office.hr, cycle, office.budi_id)
        .await
        .assert_status(303);
    assert_eq!(plan(&app, &office.budi).await["status"], "approved");

    // Keeping performance is HR's alone.
    office.budi.get(&app, "/performance/cycles").await.assert_forbidden();
    office
        .budi
        .get(&app, "/performance/competencies")
        .await
        .assert_forbidden();
    office
        .budi
        .get(&app, &format!("/performance/cycles/{cycle}"))
        .await
        .assert_forbidden();
    posting(&app, &office.andi, "/performance/cycles", cycle_fields("Milik Andi"))
        .await
        .assert_forbidden();
    posting(
        &app,
        &office.andi,
        &format!("/performance/cycles/{cycle}/advancements"),
        json!({ "status": "in_progress" }),
    )
    .await
    .assert_forbidden();
    posting(
        &app,
        &office.budi,
        "/performance/goals",
        json!({
            "cycle_id": cycle,
            "level": "company",
            "kind": "kpi",
            "title": "Pendapatan",
            "measures": [{ "direction": "maximize", "target": "10" }],
        }),
    )
    .await
    .assert_forbidden();
}

#[laravel::test(app = create)]
async fn a_set_is_sent_only_at_a_hundred_and_sent_again_when_it_changes(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;
    let cycle = Box::pin(open_cycle(&app, &office)).await;
    let first = kpi(cycle, office.budi_id, "Tiket selesai", 60, "100");
    let mut keyed = first.clone();
    keyed["client_key"] = json!("sekali");
    write(&app, &office.budi, keyed.clone()).await;
    write(&app, &office.budi, keyed).await;
    assert_eq!(
        plan(&app, &office.budi).await["goals"].as_array().unwrap().len(),
        1,
        "a double click"
    );

    submit(&app, &office.budi, cycle, office.budi_id).await;
    assert_eq!(
        said(&app, &office.budi, "plan").await,
        "Jumlah bobot harus tepat 100. Sekarang 60."
    );
    assert_eq!(plan(&app, &office.budi).await["status"], "draft");

    write(&app, &office.budi, kpi(cycle, office.budi_id, "Kepuasan", 40, "90")).await;
    submit(&app, &office.budi, cycle, office.budi_id).await;
    submit(&app, &office.budi, cycle, office.budi_id).await;
    assert_eq!(trail("performance.plan_submitted").await, 1, "a double click");

    // Returning says why.
    putting(
        &app,
        &office.andi,
        &decision(cycle, office.budi_id),
        json!({ "approved": false }),
    )
    .await
    .assert_status(303);
    putting(
        &app,
        &office.andi,
        &decision(cycle, office.budi_id),
        json!({ "approved": false, "note": "Target tiket terlalu rendah." }),
    )
    .await
    .assert_status(303);
    let returned = plan(&app, &office.budi).await;
    assert_eq!(returned["status"], "returned");
    assert_eq!(returned["note"], "Target tiket terlalu rendah.");

    submit(&app, &office.budi, cycle, office.budi_id).await;
    approve(&app, &office.andi, cycle, office.budi_id)
        .await
        .assert_status(303);
    let approved = plan(&app, &office.budi).await;
    assert_eq!(approved["status"], "approved");
    assert_eq!(approved["reviews"].as_array().unwrap().len(), 4);
    assert_eq!(approved["reviews"][0]["actor"], "Andi Pratama");

    // Saying the same thing again changes nothing; changing it asks for approval again.
    let goal = approved["goals"][0].clone();
    let path = format!("/performance/goals/{}", goal["id"]);
    let same = json!({
        "kind": "kpi",
        "title": goal["title"],
        "weight": 60,
        "measures": [{ "id": goal["measures"][0]["id"], "direction": "maximize", "target": "100", "unit": "tiket" }],
    });
    putting(&app, &office.budi, &path, same.clone())
        .await
        .assert_status(303);
    assert_eq!(plan(&app, &office.budi).await["status"], "approved");
    let mut higher = same;
    higher["measures"][0]["target"] = json!("120,5");
    putting(&app, &office.budi, &path, higher).await.assert_status(303);
    let changed = plan(&app, &office.budi).await;
    assert_eq!(changed["status"], "draft");
    assert_eq!(changed["goals"][0]["measures"][0]["target"], "120.5");
    assert_eq!(changed["goals"][0]["measures"][0]["id"], goal["measures"][0]["id"]);
}

#[laravel::test(app = create)]
async fn goals_cascade_and_settings_stay_once_the_cycle_opens(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;
    let cycle = Box::pin(draft_cycle(&app, &office)).await;
    write(
        &app,
        &office.hr,
        json!({
            "cycle_id": cycle,
            "level": "company",
            "kind": "kpi",
            "title": "Pendapatan",
            "measures": [{ "direction": "maximize", "target": "5000000000", "unit": "rupiah" }],
        }),
    )
    .await;
    let show = format!("/performance/cycles/{cycle}");
    let company = page(&app, &office.hr, &show, "goals").await[0]["id"].clone();
    write(
        &app,
        &office.hr,
        json!({
            "cycle_id": cycle,
            "level": "department",
            "department": "Operasional",
            "parent_id": company,
            "kind": "okr",
            "title": "Layanan lebih cepat",
            "measures": [
                { "title": "Waktu respons", "direction": "minimize", "target": "4", "unit": "jam" },
                { "title": "Panduan terbit", "direction": "binary" },
            ],
        }),
    )
    .await;
    let goals = page(&app, &office.hr, &show, "goals").await;
    assert_eq!(goals[1]["parent_title"], "Pendapatan");
    assert_eq!(goals[0]["weight"], 0);

    advance(&app, &office, cycle, "goal_setting").await;
    advance(&app, &office, cycle, "goal_setting").await;
    assert_eq!(trail("performance.cycle_advanced").await, 1, "a double click");
    let members = page(&app, &office.hr, &show, "members").await;
    assert_eq!(members.as_array().unwrap().len(), 3);

    // Budi may hang a goal under the company's or his department's.
    let parents = page(&app, &office.budi, "/performance/my-goals", "parents").await;
    assert_eq!(parents.as_array().unwrap().len(), 2);
    let elsewhere = page(&app, &office.citra, "/performance/my-goals", "parents").await;
    assert_eq!(elsewhere.as_array().unwrap().len(), 1);
    let mut mine = kpi(cycle, office.budi_id, "Tiket", 100, "10");
    mine["parent_id"] = goals[1]["id"].clone();
    write(&app, &office.budi, mine.clone()).await;
    assert_eq!(
        plan(&app, &office.budi).await["goals"][0]["parent_title"],
        "Layanan lebih cepat"
    );
    let mut astray = mine;
    astray["employee_id"] = json!(office.citra_id);
    write(&app, &office.citra, astray).await;
    assert_eq!(
        said(&app, &office.citra, "parent_id").await,
        "Target induk itu tidak bisa dipakai. Pilih yang lain."
    );

    // The settings are fixed now; the name is not.
    let mut heavier = cycle_fields("Semester 1 2027");
    heavier["kpi_weight"] = json!(80);
    heavier["competency_weight"] = json!(20);
    putting(&app, &office.hr, &show, heavier).await.assert_status(303);
    assert_eq!(
        page(&app, &office.hr, &show, "cycle").await["settings"]["kpi_weight"],
        70
    );
    putting(&app, &office.hr, &show, cycle_fields("Semester Satu"))
        .await
        .assert_status(303);
    assert_eq!(page(&app, &office.hr, &show, "cycle").await["name"], "Semester Satu");
    office.hr.delete(&app, &show).await;
    office.hr.get(&app, &show).await.assert_ok();

    // Reviews come after the cycle has run.
    posting(
        &app,
        &office.hr,
        &format!("{show}/advancements"),
        json!({ "status": "review" }),
    )
    .await
    .assert_redirect();
    assert_eq!(page(&app, &office.hr, &show, "cycle").await["status"], "goal_setting");

    // A yes-or-no result reads as words in the history.
    advance(&app, &office, cycle, "in_progress").await;
    posting(
        &app,
        &office.hr,
        &checkins_of(&goals[1]),
        json!({ "values": [{ "measure_id": goals[1]["measures"][1]["id"], "value": "1" }] }),
    )
    .await
    .assert_redirect();
    let recorded = page(&app, &office.hr, &show, "goals").await;
    assert_eq!(
        recorded[1]["checkins"][0]["values"][0]["value"], "Selesai",
        "{recorded}"
    );
}

#[laravel::test(app = create)]
async fn competencies_are_kept_in_a_library_and_copied_into_a_cycle(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;
    let cycle = Box::pin(draft_cycle(&app, &office)).await;
    let rubric = json!({
        "name": "Kerja sama",
        "description": "Bekerja bersama orang lain.",
        "levels": ["Jarang", "Kadang", "Sesuai", "Sering", "Teladan"],
    });
    for _ in 0..2 {
        posting(&app, &office.hr, "/performance/competencies", rubric.clone())
            .await
            .assert_status(303);
    }
    let library = page(&app, &office.hr, "/performance/competencies", "competencies").await;
    assert_eq!(library.as_array().unwrap().len(), 1);
    let id = library[0]["id"].clone();
    let show = format!("/performance/cycles/{cycle}");
    putting(
        &app,
        &office.hr,
        &format!("{show}/competencies"),
        json!({ "items": [{ "competency_id": id, "target": "department", "target_name": "Operasional" }] }),
    )
    .await
    .assert_status(303);
    advance(&app, &office, cycle, "goal_setting").await;

    let mut rewritten = rubric;
    rewritten["name"] = json!("Kolaborasi");
    putting(&app, &office.hr, &format!("/performance/competencies/{id}"), rewritten)
        .await
        .assert_status(303);
    office
        .hr
        .delete(&app, &format!("/performance/competencies/{id}"))
        .await
        .assert_status(303);

    let held = page(&app, &office.hr, &show, "competencies").await;
    assert_eq!(held[0]["name"], "Kerja sama", "the copy taken when it was chosen");
    assert_eq!(held[0]["target_name"], "Operasional");
    assert_eq!(held[0]["levels"][4], "Teladan");
    assert!(
        page(&app, &office.hr, &show, "library")
            .await
            .as_array()
            .unwrap()
            .is_empty()
    );
    let kept = page(&app, &office.hr, "/performance/competencies", "competencies").await;
    assert_eq!(kept[0]["archived"], true);
}

#[laravel::test(app = create)]
async fn the_history_dates_an_answer_by_the_companys_day(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;
    let cycle = Box::pin(sent(&app, &office)).await;
    // 06.30 on the 15th in Jakarta, still the 14th in UTC.
    app.travel_to("2026-12-14T23:30:00Z".parse::<Timestamp>().unwrap());
    in_tenant("maju-jaya", async || {
        let tenant = crate::testing::fixtures::workforce::tenant().await;
        let hr = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        let viewer = Viewer {
            employee_id: None,
            manages: true,
        };
        manage_goals::decide(&ports(), &tenant, &hr, &viewer, cycle, office.budi_id, true, None)
            .await
            .unwrap()
            .unwrap();
    })
    .await;
    app.travel_to("2026-12-14T02:30:00Z".parse::<Timestamp>().unwrap());

    let on = plan(&app, &office.budi).await["reviews"][0]["on"].clone();

    assert_eq!(on, "2026-12-15");
}

#[laravel::test(app = create)]
async fn people_added_together_are_added_all_or_not_at_all(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;
    let cycle = Box::pin(open_cycle(&app, &office)).await;
    let taking_part = async || {
        in_tenant("maju-jaya", async || {
            laravel::db::query!("SELECT count(*) FROM performance_participants")
                .scalar::<i64>()
                .await
                .unwrap()
                .unwrap()
        })
        .await
    };
    let before = taking_part().await;
    let eligible = employee("E-7", "Gani Saputra", "2025-01-06", None).await;
    // Joins after the cycle's cut-off day.
    let late = employee("E-8", "Hana Kusuma", "2027-02-01", None).await;
    let path = format!("/performance/cycles/{cycle}/participants");

    posting(&app, &office.hr, &path, json!({ "employee_ids": [eligible, late] }))
        .await
        .assert_redirect();

    assert_eq!(taking_part().await, before);
    let errors = page(&app, &office.hr, &format!("/performance/cycles/{cycle}"), "errors").await;
    assert!(
        errors["employee_ids"].is_string() || errors["employee_id"].is_string(),
        "{errors}"
    );

    let other = employee("E-9", "Indah Sari", "2025-01-06", None).await;
    posting(&app, &office.hr, &path, json!({ "employee_ids": [eligible, other] }))
        .await
        .assert_status(303);
    assert_eq!(taking_part().await, before + 2);
}

async fn rename_operations(to: &str) {
    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        let actor = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        let id = create!(Department {
            tenant_id: tenant.id,
            code: "OPS",
            name: "Operasional"
        })
        .await
        .unwrap()
        .id;
        let details = DepartmentDetails {
            code: "OPS".to_owned(),
            name: to.to_owned(),
            parent_id: None,
            head_employee_id: None,
        };
        manage_structure::save_department(&organization::ports(), &tenant, &actor, Some(id), details)
            .await
            .unwrap()
            .unwrap();
    })
    .await;
}

/// What a running cycle keeps under a department's name goes with the department.
#[laravel::test(app = create)]
async fn a_renamed_department_keeps_its_place_in_cycles_still_running(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;

    let mut fields = cycle_fields("Operasional saja");
    fields["scope_kind"] = json!("departments");
    fields["scope_names"] = json!(["Operasional"]);
    posting(&app, &office.hr, "/performance/cycles", fields)
        .await
        .assert_status(303);
    let drafted = page(&app, &office.hr, "/performance/cycles", "cycles").await[0]["id"]
        .as_u64()
        .unwrap();
    let rubric = json!({
        "name": "Kerja sama",
        "description": "Bekerja bersama orang lain.",
        "levels": ["Jarang", "Kadang", "Sesuai", "Sering", "Teladan"],
    });
    posting(&app, &office.hr, "/performance/competencies", rubric)
        .await
        .assert_status(303);
    let library = page(&app, &office.hr, "/performance/competencies", "competencies").await;
    let show = format!("/performance/cycles/{drafted}");
    putting(
        &app,
        &office.hr,
        &format!("{show}/competencies"),
        json!({ "items": [{ "competency_id": library[0]["id"], "target": "department", "target_name": "Operasional" }] }),
    )
    .await
    .assert_status(303);
    posting(
        &app,
        &office.hr,
        &format!("{show}/committee"),
        json!({ "employee_id": office.citra_id, "departments": ["Operasional"] }),
    )
    .await
    .assert_redirect();

    posting(&app, &office.hr, "/performance/cycles", cycle_fields("Semua"))
        .await
        .assert_status(303);
    let listed = page(&app, &office.hr, "/performance/cycles", "cycles").await;
    let running = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == "Semua")
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    advance(&app, &office, running, "goal_setting").await;
    write(
        &app,
        &office.hr,
        json!({
            "cycle_id": running,
            "level": "department",
            "department": "Operasional",
            "kind": "okr",
            "title": "Layanan lebih cepat",
            "measures": [{ "title": "Panduan terbit", "direction": "binary" }],
        }),
    )
    .await;

    rename_operations("Operasi").await;

    let cycle = page(&app, &office.hr, &show, "cycle").await;
    assert_eq!(cycle["scope_names"], json!(["Operasi"]));
    let competencies = page(&app, &office.hr, &show, "competencies").await;
    assert_eq!(competencies[0]["target_name"], "Operasi");
    let committee = page(&app, &office.hr, &show, "committee").await;
    assert_eq!(committee[0]["departments"], json!(["Operasi"]));
    let kept = format!("/performance/cycles/{running}");
    let goals = page(&app, &office.hr, &kept, "goals").await;
    assert_eq!(goals[0]["department"], "Operasi");
    let members = page(&app, &office.hr, &kept, "members").await;
    let budi = members
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["employee_id"] == office.budi_id)
        .unwrap();
    assert_eq!(budi["department"], "Operasi");

    // Opened after the rename, it still takes in the people it was meant for.
    advance(&app, &office, drafted, "goal_setting").await;
    let members = page(&app, &office.hr, &show, "members").await;
    assert_eq!(members.as_array().map(Vec::len), Some(1), "{members}");
}
