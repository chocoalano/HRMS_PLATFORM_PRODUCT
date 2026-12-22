//! The pipeline over HTTP: taking candidates in, moving them, interviews and scorecards, who may see
//! what, and what a merge keeps.

use laravel::db;
use laravel::storage;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

/// The one that keeps the pipeline, whose backfill is run again on its own.
// Also in the harness's `migrations!`, which gives no way to run one migration by itself; the whole
// of it has run by then, so only the backfill is called here.
#[allow(clippy::duplicate_mod, dead_code)]
#[path = "../../../../database/tenant/2026_12_16_160000_create_ats_pipeline.rs"]
mod pipeline_migration;

use crate::domains::ats::DEFAULT_STAGES;
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::events::OutboxEvent;
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, reports_to, tenant, told_to};
use crate::testing::fixtures::{create, in_tenant, platform, tenant_id};

const RECRUITS: [&str; 2] = [permission::ATS_RECRUIT, permission::SELF_VIEW];
const SCORES: [&str; 2] = [permission::ATS_EVALUATE, permission::SELF_VIEW];

pub(super) struct Office {
    pub(super) recruiter: Person,
    pub(super) hr: Person,
    pub(super) asker: Person,
    pub(super) approver: Person,
    /// Evaluators with an employee record.
    pub(super) dewi: Person,
    pub(super) eko: Person,
    /// Holds the permission and is on no interview.
    fina: Person,
    pub(super) dewi_id: u64,
    eko_id: u64,
    _disk: storage::FakeDisk,
}

/// Monday 14 December 2026, 09:00 in Jakarta.
pub(super) async fn office(app: &Application, platform: &FakePlatform) -> Office {
    let _disk = storage::fake("local").unwrap();
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    for (sub, name) in [
        ("sub-rudi", "Rudi Hartono"),
        ("sub-andi", "Andi Pratama"),
        ("sub-dewi", "Dewi Lestari"),
        ("sub-eko", "Eko Saputra"),
        ("sub-fina", "Fina Rahma"),
    ] {
        joins(platform, sub, name);
    }
    let recruiter = Person::with(app, platform, "sub-rudi", &RECRUITS).await;
    let hr = Person::with(
        app,
        platform,
        "sub-sari",
        &[permission::ATS_MANAGE, permission::ATS_RECRUIT, permission::SELF_VIEW],
    )
    .await;
    let asker = Person::with(
        app,
        platform,
        "sub-budi",
        &[permission::ATS_REQUEST, permission::SELF_VIEW],
    )
    .await;
    let approver = Person::with(app, platform, "sub-andi", &SELF).await;
    let dewi = Person::with(app, platform, "sub-dewi", &SCORES).await;
    let eko = Person::with(app, platform, "sub-eko", &SCORES).await;
    let fina = Person::with(app, platform, "sub-fina", &SCORES).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    let dewi_id = employee("E-3", "Dewi Lestari", "2022-01-03", Some("sub-dewi")).await;
    let eko_id = employee("E-4", "Eko Saputra", "2022-01-03", Some("sub-eko")).await;
    employee("E-5", "Fina Rahma", "2022-01-03", Some("sub-fina")).await;
    reports_to(budi_id, andi_id).await;

    Office {
        recruiter,
        hr,
        asker,
        approver,
        dewi,
        eko,
        fina,
        dewi_id,
        eko_id,
        _disk,
    }
}

/// A requisition for `headcount` cashiers, asked for, agreed to and opened.
pub(super) async fn opened(app: &Application, office: &Office, headcount: u32, key: &str) -> u64 {
    let form = json!({
        "title": format!("Kasir {key}"),
        "position_title": "Kasir",
        "headcount": headcount,
        "reason": "expansion",
        "salary_min": 5_000_000,
        "salary_max": 6_000_000,
        "target_date": "2027-02-01",
        "client_key": key,
    });
    office
        .asker
        .post(app, "/ats/requisitions", form)
        .await
        .assert_redirect_back_without_errors();
    let id = office
        .asker
        .list(app, "/ats/requisitions", "requisitions")
        .await
        .iter()
        .find(|one| one["title"] == format!("Kasir {key}"))
        .expect("listed")["id"]
        .as_u64()
        .unwrap();
    office
        .asker
        .post(app, &format!("/ats/requisitions/{id}/submission"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    office
        .approver
        .put(
            app,
            &format!("/ats/requisition-decisions/{id}"),
            json!({ "approved": true, "level": 1 }),
        )
        .await
        .assert_redirect_back_without_errors();
    moved(app, &office.recruiter, id, "open").await;

    id
}

pub(super) async fn moved(app: &Application, who: &Person, requisition: u64, action: &str) {
    who.post(
        app,
        &format!("/ats/requisition-status/{requisition}"),
        json!({ "action": action, "reason": "Sudah cukup" }),
    )
    .await
    .assert_redirect_back_without_errors();
}

pub(super) async fn registered(app: &Application, who: &Person, name: &str, email: &str, obtained_on: &str) -> u64 {
    let answer = who
        .post(
            app,
            "/ats/candidates",
            json!({
                "full_name": name,
                "email": email,
                "phone": "",
                "source": "job_board",
                "method": "written",
                "obtained_on": obtained_on,
                "client_key": email,
            }),
        )
        .await;
    answer.assert_status(303);

    answer
        .header("location")
        .and_then(|to| to.strip_prefix("/ats/candidates/"))
        .expect("its own page")
        .parse()
        .unwrap()
}

pub(super) async fn siti(app: &Application, office: &Office) -> u64 {
    registered(app, &office.recruiter, "Siti Aminah", "siti@contoh.com", "2026-12-14").await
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

async fn board(app: &Application, who: &Person, requisition: u64, prop: &str) -> Value {
    page(app, who, &format!("/ats/pipelines/{requisition}"), prop).await
}

pub(super) async fn card(app: &Application, who: &Person, requisition: u64, candidate: u64) -> Value {
    board(app, who, requisition, "cards")
        .await
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["candidate_id"] == candidate)
        .expect("on the board")
        .clone()
}

async fn stage(app: &Application, who: &Person, requisition: u64, name: &str) -> u64 {
    board(app, who, requisition, "stages")
        .await
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == name)
        .unwrap_or_else(|| panic!("no stage {name}"))["id"]
        .as_u64()
        .unwrap()
}

async fn stage_names(app: &Application, who: &Person, requisition: u64) -> Vec<String> {
    board(app, who, requisition, "stages")
        .await
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["name"].as_str().unwrap().to_owned())
        .collect()
}

fn add(app: &Application, who: &Person, requisition: u64, candidate: u64) -> TestRequest {
    who.post(
        app,
        "/ats/applications",
        json!({ "requisition_id": requisition, "candidate_id": candidate }),
    )
}

pub(super) async fn added(app: &Application, who: &Person, requisition: u64, candidate: u64) -> u64 {
    add(app, who, requisition, candidate)
        .await
        .assert_redirect_back_without_errors();

    card(app, who, requisition, candidate).await["id"].as_u64().unwrap()
}

/// Moves the card from the version the board shows now.
pub(super) async fn move_card(
    app: &Application,
    who: &Person,
    requisition: u64,
    candidate: u64,
    to: &str,
    reason: &str,
) -> TestRequest {
    let card = card(app, who, requisition, candidate).await;
    let stage_id = stage(app, who, requisition, to).await;

    who.post(
        app,
        &format!("/ats/applications/{}/moves", card["id"]),
        json!({ "stage_id": stage_id, "version": card["version"], "reason": reason }),
    )
}

pub(super) async fn errors(app: &Application, who: &Person) -> Value {
    let page = who.get(app, "/ats/candidates").await;

    page.assert_inertia().prop("errors").cloned().unwrap_or_default()
}

async fn candidate(app: &Application, who: &Person, id: u64) -> Value {
    page(app, who, &format!("/ats/candidates/{id}"), "candidate").await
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

pub(super) async fn published(name: &'static str) -> Vec<OutboxEvent> {
    in_tenant("maju-jaya", async || {
        OutboxEvent::query()
            .filter(OutboxEvent::name.eq(name.to_owned()))
            .get()
            .await
            .unwrap()
    })
    .await
}

/// The interview form as the page posts it, which is JSON.
pub(super) fn interview(panel: &[u64], key: &str) -> Value {
    json!({
        "tenant": tenant_id("maju-jaya"),
        "date": "2026-12-16",
        "starts": "09:00",
        "ends": "10:00",
        "place": "Ruang rapat, lantai 2",
        "note": "Bawa portofolio",
        "criteria": [{ "name": "Teknis", "weight": 60 }, { "name": "Komunikasi", "weight": 40 }],
        "interviewers": panel,
        "client_key": key,
    })
}

fn schedule(app: &Application, who: &Person, application: u64, body: &Value) -> TestRequest {
    app.post(format!("/ats/applications/{application}/interviews"))
        .with_cookies_from(&who.cookies)
        .from("/dashboard")
        .json(body)
        .header("x-inertia", "true")
        .header("accept", "text/html, application/xhtml+xml")
}

pub(super) async fn file(app: &Application, who: &Person, application: u64, prop: &str) -> Value {
    page(app, who, &format!("/ats/applications/{application}"), prop).await
}

pub(super) async fn scheduled(app: &Application, who: &Person, application: u64, panel: &[u64], key: &str) -> u64 {
    schedule(app, who, application, &interview(panel, key))
        .await
        .assert_redirect_back_without_errors();

    file(app, who, application, "interviews")
        .await
        .as_array()
        .unwrap()
        .last()
        .expect("arranged")["id"]
        .as_u64()
        .unwrap()
}

fn score(app: &Application, who: &Person, interview: u64, scores: [u8; 2], note: &str) -> TestRequest {
    who.post(
        app,
        &format!("/ats/interviews/{interview}/scorecard"),
        json!({ "scores": scores, "note": note }),
    )
}

#[laravel::test(app = create)]
async fn opening_copies_the_stages_once_and_only_recruiters_see_the_board(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 2, "k-1").await;

    let usual = [
        "Applied",
        "Screening",
        "HR Interview",
        "User Interview",
        "Technical Test",
        "Offering",
        "Hired",
        "Rejected",
    ];
    assert_eq!(stage_names(&app, &office.recruiter, id).await, usual);
    moved(&app, &office.recruiter, id, "hold").await;
    moved(&app, &office.recruiter, id, "resume").await;
    assert_eq!(stage_names(&app, &office.recruiter, id).await, usual);

    let path = format!("/ats/pipelines/{id}");
    for who in [&office.asker, &office.dewi, &office.approver] {
        who.get(&app, &path).await.assert_status(403);
    }
    office
        .recruiter
        .get(&app, "/ats/pipelines/999")
        .await
        .assert_status(404);
}

#[laravel::test(app = create)]
async fn a_candidate_is_taken_in_moved_rejected_and_taken_up_again(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 2, "k-1").await;
    let person = siti(&app, &office).await;
    let recruiter = &office.recruiter;

    assert_eq!(board(&app, recruiter, id, "choices").await[0]["id"], person);
    let application = added(&app, recruiter, id, person).await;
    add(&app, recruiter, id, person)
        .await
        .assert_redirect_back_without_errors();
    let first = card(&app, recruiter, id, person).await;
    assert_eq!(first["stage_id"], stage(&app, recruiter, id, "Applied").await);
    assert_eq!(first["status"], "active");
    assert_eq!(first["version"], 1);
    assert_eq!(candidate(&app, recruiter, person).await["status"], "active");
    assert_eq!(board(&app, recruiter, id, "choices").await, json!([]));

    let screening = stage(&app, recruiter, id, "Screening").await;
    let path = format!("/ats/applications/{application}/moves");
    let body = json!({ "stage_id": screening, "version": 1 });
    recruiter
        .post(&app, &path, body.clone())
        .await
        .assert_redirect_back_without_errors();
    // Sent twice by the same person: already done.
    recruiter
        .post(&app, &path, body)
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(card(&app, recruiter, id, person).await["version"], 2);
    // Someone who was still looking at the old card.
    let hr_stage = stage(&app, recruiter, id, "HR Interview").await;
    office
        .hr
        .post(&app, &path, json!({ "stage_id": hr_stage, "version": 1 }))
        .await
        .assert_redirect_back_with_errors(&["action"]);

    move_card(&app, recruiter, id, person, "Rejected", "  ")
        .await
        .await
        .assert_redirect_back_with_errors(&["reason"]);
    move_card(&app, recruiter, id, person, "Rejected", "Belum berpengalaman")
        .await
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(card(&app, recruiter, id, person).await["status"], "rejected");
    assert_eq!(candidate(&app, recruiter, person).await["status"], "rejected");

    add(&app, recruiter, id, person)
        .await
        .assert_redirect_back_without_errors();
    let again = card(&app, recruiter, id, person).await;
    assert_eq!(again["id"], application);
    assert_eq!(again["status"], "active");
    assert_eq!(candidate(&app, recruiter, person).await["status"], "active");

    recruiter
        .post(
            &app,
            &format!("/ats/applications/{application}/withdrawals"),
            json!({ "version": again["version"], "reason": "Sudah diterima di tempat lain" }),
        )
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(card(&app, recruiter, id, person).await["status"], "withdrawn");
    assert_eq!(candidate(&app, recruiter, person).await["status"], "withdrawn");

    let history = file(&app, recruiter, application, "history").await;
    let events: Vec<&str> = history
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["event"].as_str().unwrap())
        .collect();
    assert_eq!(events, ["added", "moved", "moved", "reapplied", "withdrawn"]);
    assert_eq!(history[2]["reason"], "Belum berpengalaman");
    assert_eq!(history[2]["from"], "Screening");
    assert_eq!(history[2]["by"], "Rudi Hartono");

    assert_eq!(trail("ats.application_added").await, 2);
    assert_eq!(trail("ats.application_moved").await, 2);
    assert_eq!(trail("ats.application_withdrawn").await, 1);
    let events = published("hrms.ats.application_moved.v1").await;
    assert_eq!(events.len(), 2);
    for event in events {
        let text = serde_json::to_string(&event.payload).unwrap();
        assert!(!text.contains("Siti") && !text.contains("berpengalaman"), "{text}");
    }
}

#[laravel::test(app = create)]
async fn consent_and_the_requisitions_status_decide_what_may_move(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 1, "k-1").await;
    let recruiter = &office.recruiter;
    let person = siti(&app, &office).await;
    // Holds until 20 December.
    let brief = registered(&app, recruiter, "Bayu", "bayu@contoh.com", "2025-12-20").await;
    added(&app, recruiter, id, person).await;
    added(&app, recruiter, id, brief).await;
    let other = registered(&app, recruiter, "Cici", "cici@contoh.com", "2025-12-20").await;

    moved(&app, recruiter, id, "hold").await;
    for (to, reason) in [("Screening", ""), ("Rejected", "Tidak cocok")] {
        move_card(&app, recruiter, id, person, to, reason)
            .await
            .await
            .assert_redirect_back_with_errors(&["action"]);
    }
    add(&app, recruiter, id, other)
        .await
        .assert_redirect_back_with_errors(&["action"]);
    moved(&app, recruiter, id, "resume").await;

    app.travel_to("2026-12-22T02:00:00Z".parse::<Timestamp>().unwrap());
    // Signed in again: the session of eight days ago is over.
    let recruiter = &Person::with(&app, &platform, "sub-rudi", &RECRUITS).await;
    add(&app, recruiter, id, other)
        .await
        .assert_redirect_back_with_errors(&["action"]);
    assert!(
        errors(&app, recruiter).await["action"]
            .as_str()
            .unwrap()
            .contains("Persetujuan")
    );
    assert_eq!(card(&app, recruiter, id, brief).await["consent_covers"], false);
    move_card(&app, recruiter, id, brief, "Screening", "")
        .await
        .await
        .assert_redirect_back_with_errors(&["action"]);
    // They may still be let go, or their record would never be closed.
    move_card(&app, recruiter, id, brief, "Rejected", "Persetujuan habis")
        .await
        .await
        .assert_redirect_back_without_errors();

    moved(&app, recruiter, id, "close").await;
    move_card(&app, recruiter, id, person, "Screening", "")
        .await
        .await
        .assert_redirect_back_with_errors(&["action"]);
    move_card(&app, recruiter, id, person, "Rejected", "Lowongan ditutup")
        .await
        .await
        .assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn hired_takes_no_more_than_asked_for_and_the_count_does_not_go_below_it(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 2, "k-1").await;
    let recruiter = &office.recruiter;
    let mut people = Vec::new();
    for name in ["ani", "beni", "cici"] {
        let person = registered(&app, recruiter, name, &format!("{name}@contoh.com"), "2026-12-14").await;
        added(&app, recruiter, id, person).await;
        people.push(person);
    }
    for person in &people[..2] {
        move_card(&app, recruiter, id, *person, "Hired", "")
            .await
            .await
            .assert_redirect_back_without_errors();
    }
    move_card(&app, recruiter, id, people[2], "Hired", "")
        .await
        .await
        .assert_redirect_back_with_errors(&["action"]);
    // Becoming an employee is a later step.
    assert_eq!(candidate(&app, recruiter, people[0]).await["status"], "active");

    let lower = json!({ "action": "headcount", "headcount": 1 });
    office
        .hr
        .post(&app, &format!("/ats/requisition-status/{id}"), lower.clone())
        .await
        .assert_redirect_back_with_errors(&["headcount"]);
    move_card(&app, recruiter, id, people[0], "Offering", "")
        .await
        .await
        .assert_redirect_back_without_errors();
    office
        .hr
        .post(&app, &format!("/ats/requisition-status/{id}"), lower)
        .await
        .assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn two_people_moving_one_card_at_once_move_it_once(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 1, "k-1").await;
    let person = siti(&app, &office).await;
    let application = added(&app, &office.recruiter, id, person).await;
    let screening = stage(&app, &office.recruiter, id, "Screening").await;
    let offering = stage(&app, &office.recruiter, id, "Offering").await;
    let path = format!("/ats/applications/{application}/moves");

    let (one, two) = tokio::join!(
        office
            .recruiter
            .post(&app, &path, json!({ "stage_id": screening, "version": 1 })),
        office
            .hr
            .post(&app, &path, json!({ "stage_id": offering, "version": 1 })),
    );
    // One is done, the other told the card had moved.
    let mut answers = [one.status().as_u16(), two.status().as_u16()];
    answers.sort_unstable();
    assert_eq!(answers, [302, 303]);
    assert_eq!(card(&app, &office.recruiter, id, person).await["version"], 2);
    assert_eq!(trail("ats.application_moved").await, 1);
}

#[laravel::test(app = create)]
async fn stages_are_renamed_added_ordered_and_removed_without_losing_anyone(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 1, "k-1").await;
    let recruiter = &office.recruiter;
    let base = format!("/ats/pipelines/{id}");
    let stages = format!("{base}/stages");

    office
        .dewi
        .post(&app, &stages, json!({ "name": "Tes" }))
        .await
        .assert_status(403);
    recruiter
        .post(&app, &stages, json!({ "name": "screening" }))
        .await
        .assert_redirect_back_with_errors(&["name"]);
    recruiter
        .post(&app, &stages, json!({ "name": "  Tes   Kasir " }))
        .await
        .assert_redirect_back_without_errors();
    let added_stage = stage(&app, recruiter, id, "Tes Kasir").await;
    assert_eq!(
        stage_names(&app, recruiter, id).await[5..],
        ["Offering", "Tes Kasir", "Hired", "Rejected"]
    );
    recruiter
        .put(&app, &format!("{stages}/{added_stage}"), json!({ "name": "Simulasi" }))
        .await
        .assert_redirect_back_without_errors();

    let board_stages = board(&app, recruiter, id, "stages").await;
    let mut order: Vec<u64> = board_stages
        .as_array()
        .unwrap()
        .iter()
        .filter(|one| one["kind"] == "active")
        .map(|one| one["id"].as_u64().unwrap())
        .collect();
    let last = order.pop().unwrap();
    order.insert(1, last);
    let path = format!("{base}/stage-order");
    recruiter
        .put(&app, &path, json!({ "stage_ids": &order[1..] }))
        .await
        .assert_redirect_back_with_errors(&["action"]);
    recruiter
        .put(&app, &path, json!({ "stage_ids": order }))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(stage_names(&app, recruiter, id).await[1], "Simulasi");

    let person = siti(&app, &office).await;
    added(&app, recruiter, id, person).await;
    let applied = stage(&app, recruiter, id, "Applied").await;
    recruiter
        .delete(&app, &format!("{stages}/{applied}"))
        .await
        .assert_redirect_back_with_errors(&["action"]);
    let hired = stage(&app, recruiter, id, "Hired").await;
    recruiter
        .delete(&app, &format!("{stages}/{hired}"))
        .await
        .assert_redirect_back_with_errors(&["action"]);

    // Someone who withdrew does not keep a stage alive.
    move_card(&app, recruiter, id, person, "Simulasi", "")
        .await
        .await
        .assert_redirect_back_without_errors();
    let card_now = card(&app, recruiter, id, person).await;
    recruiter
        .post(
            &app,
            &format!("/ats/applications/{}/withdrawals", card_now["id"]),
            json!({ "version": card_now["version"] }),
        )
        .await
        .assert_redirect_back_without_errors();
    recruiter
        .delete(&app, &format!("{stages}/{added_stage}"))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(card(&app, recruiter, id, person).await["stage_id"], applied);
    assert_eq!(stage_names(&app, recruiter, id).await.len(), 8);
    assert_eq!(trail("ats.stage_removed").await, 1);
}

#[laravel::test(app = create)]
async fn evaluators_score_without_seeing_each_other_or_how_to_reach_the_candidate(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 1, "k-1").await;
    let person = siti(&app, &office).await;
    let recruiter = &office.recruiter;
    let application = added(&app, recruiter, id, person).await;
    move_card(&app, recruiter, id, person, "Screening", "catatan internal")
        .await
        .await
        .assert_redirect_back_without_errors();
    let path = format!("/ats/applications/{application}");
    // Holding the permission is not enough.
    office.dewi.get(&app, &path).await.assert_status(404);

    let panel = [office.dewi_id, office.eko_id];
    let interview_id = scheduled(&app, recruiter, application, &panel, "i-1").await;
    schedule(&app, recruiter, application, &interview(&panel, "i-1"))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(
        file(&app, recruiter, application, "interviews")
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let told = told_to("sub-dewi").await;
    assert_eq!(told.len(), 1);
    assert!(
        told[0].0.contains("Siti Aminah") && told[0].0.contains("16-12-2026 09:00 WIB"),
        "{told:?}"
    );

    let mine = page(&app, &office.dewi, "/ats/my-interviews", "interviews").await;
    assert_eq!(mine[0]["application_id"], application);
    assert_eq!(mine[0]["scored"], false);

    let shown = office.dewi.get(&app, &path).await;
    let body = shown.text();
    for hidden in ["siti@contoh.com", "catatan internal", "job_board"] {
        assert!(!body.contains(hidden), "{hidden} shown to an evaluator");
    }
    assert_eq!(
        file(&app, &office.dewi, application, "candidate").await["name"],
        "Siti Aminah"
    );
    assert_eq!(
        file(&app, &office.dewi, application, "candidate").await["id"],
        Value::Null
    );
    for who in [&office.fina, &office.hr] {
        let expected = if who.sub == "sub-fina" { 404 } else { 200 };
        who.get(&app, &path).await.assert_status(expected);
    }
    office.approver.get(&app, &path).await.assert_status(403);
    office
        .dewi
        .get(&app, &format!("/ats/candidates/{person}"))
        .await
        .assert_status(403);

    score(&app, &office.fina, interview_id, [5, 5], "")
        .await
        .assert_status(404);
    score(&app, &office.eko, interview_id, [6, 5], "")
        .await
        .assert_redirect_back_with_errors(&["scores"]);
    score(&app, &office.eko, interview_id, [5, 4], "Sangat baik")
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(file(&app, &office.dewi, application, "scorecards").await, json!([]));
    assert_eq!(file(&app, &office.dewi, application, "hidden_scores").await, 1);
    let seen = file(&app, recruiter, application, "scorecards").await;
    assert_eq!(seen[0]["total"], 92);
    assert_eq!(seen[0]["evaluator"], "Eko Saputra");
    assert_eq!(seen[0]["note"], "Sangat baik");

    score(&app, &office.dewi, interview_id, [3, 3], "Cukup")
        .await
        .assert_redirect_back_without_errors();
    score(&app, &office.dewi, interview_id, [3, 3], "Cukup")
        .await
        .assert_redirect_back_without_errors();
    score(&app, &office.dewi, interview_id, [5, 5], "Ubah pikiran")
        .await
        .assert_redirect_back_with_errors(&["scores"]);
    assert_eq!(
        file(&app, &office.dewi, application, "scorecards")
            .await
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(told_to("sub-dewi").await[0].1, "the notice is dealt with");
    assert_eq!(trail("ats.scorecard_submitted").await, 2);
    for event in published("hrms.ats.scorecard_submitted.v1").await {
        let text = serde_json::to_string(&event.payload).unwrap();
        assert!(!text.contains("baik") && !text.contains("total"), "{text}");
    }
    recruiter
        .delete(&app, &format!("/ats/interviews/{interview_id}"))
        .await
        .assert_redirect_back_with_errors(&["action"]);
}

#[laravel::test(app = create)]
async fn a_cancelled_interview_takes_its_access_with_it(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 1, "k-1").await;
    let person = siti(&app, &office).await;
    let recruiter = &office.recruiter;
    let application = added(&app, recruiter, id, person).await;
    let path = format!("/ats/applications/{application}");

    for (field, value) in [
        ("starts", json!("pagi")),
        ("ends", json!("08:00")),
        ("place", json!("  ")),
        ("interviewers", json!([])),
        ("criteria", json!([])),
    ] {
        let mut body = interview(&[office.dewi_id], "bad");
        body[field] = value;
        // Back to the form with the reason; a success is a 303.
        schedule(&app, recruiter, application, &body).await.assert_status(302);
    }
    assert_eq!(file(&app, recruiter, application, "interviews").await, json!([]));
    schedule(&app, &office.dewi, application, &interview(&[office.dewi_id], "i-0"))
        .await
        .assert_status(403);

    let interview_id = scheduled(&app, recruiter, application, &[office.dewi_id], "i-1").await;
    let calendar = format!("/ats/interviews/{interview_id}/calendar");
    let invite = office.dewi.get(&app, &calendar).await;
    invite.assert_ok();
    assert_eq!(invite.header("content-type"), Some("text/calendar; charset=utf-8"));
    let text = invite.text();
    // 09:00 in Jakarta, and the comma of the place escaped.
    assert!(text.contains("DTSTART:20261216T020000Z"), "{text}");
    assert!(text.contains("LOCATION:Ruang rapat\\, lantai 2"), "{text}");
    assert!(!text.contains("siti@"), "{text}");
    recruiter.get(&app, &calendar).await.assert_ok();
    office.fina.get(&app, &calendar).await.assert_status(404);
    office.approver.get(&app, &calendar).await.assert_status(403);

    office
        .dewi
        .delete(&app, &format!("/ats/interviews/{interview_id}"))
        .await
        .assert_status(403);
    recruiter
        .delete(&app, &format!("/ats/interviews/{interview_id}"))
        .await
        .assert_redirect_back_without_errors();
    office.dewi.get(&app, &path).await.assert_status(404);
    office.dewi.get(&app, &calendar).await.assert_status(404);
    score(&app, &office.dewi, interview_id, [3, 3], "")
        .await
        .assert_redirect_back_with_errors(&["scores"]);
    let told = told_to("sub-dewi").await;
    assert_eq!(told.len(), 2);
    assert!(told[0].1 && told[1].0.contains("dibatalkan"), "{told:?}");
    assert_eq!(
        page(&app, &office.dewi, "/ats/my-interviews", "interviews").await,
        json!([])
    );
}

#[laravel::test(app = create)]
async fn merging_two_records_of_one_applicant_keeps_every_scorecard(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 1, "k-1").await;
    let second_job = opened(&app, &office, 1, "k-2").await;
    let recruiter = &office.recruiter;
    let keep = siti(&app, &office).await;
    let answer = recruiter
        .post(
            &app,
            "/ats/candidates",
            json!({
                "full_name": "Siti A",
                "email": "siti@contoh.com",
                "source": "referral",
                "method": "email",
                "obtained_on": "2026-12-14",
                "allow_duplicate": true,
                "client_key": "twin",
            }),
        )
        .await;
    let twin: u64 = answer
        .header("location")
        .and_then(|to| to.strip_prefix("/ats/candidates/"))
        .unwrap()
        .parse()
        .unwrap();

    let kept = added(&app, recruiter, id, keep).await;
    let gone = added(&app, recruiter, id, twin).await;
    let elsewhere = added(&app, recruiter, second_job, twin).await;
    move_card(&app, recruiter, id, twin, "User Interview", "")
        .await
        .await
        .assert_redirect_back_without_errors();
    let interview_id = scheduled(&app, recruiter, gone, &[office.dewi_id], "i-1").await;
    score(&app, &office.dewi, interview_id, [4, 4], "Bagus")
        .await
        .assert_redirect_back_without_errors();

    recruiter
        .post(
            &app,
            &format!("/ats/candidates/{keep}/merges"),
            json!({ "duplicate_id": twin }),
        )
        .await
        .assert_redirect_back_without_errors();

    let one = card(&app, recruiter, id, keep).await;
    assert_eq!(one["id"], kept);
    assert_eq!(one["stage_id"], stage(&app, recruiter, id, "User Interview").await);
    assert_eq!(board(&app, recruiter, id, "cards").await.as_array().unwrap().len(), 1);
    assert_eq!(card(&app, recruiter, second_job, keep).await["id"], elsewhere);
    let scores = file(&app, recruiter, kept, "scorecards").await;
    assert_eq!(scores[0]["note"], "Bagus");
    assert_eq!(file(&app, recruiter, kept, "interviews").await[0]["id"], interview_id);
    let history = file(&app, recruiter, kept, "history").await;
    assert_eq!(history.as_array().unwrap().last().unwrap()["event"], "merged");
    // The evaluator still finds it.
    assert_eq!(
        page(&app, &office.dewi, "/ats/my-interviews", "interviews").await[0]["application_id"],
        kept
    );
}

#[laravel::test(app = create)]
async fn the_talent_pool_can_be_put_forward_for_another_opening(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let first = opened(&app, &office, 1, "k-1").await;
    let recruiter = &office.recruiter;
    let person = siti(&app, &office).await;
    added(&app, recruiter, first, person).await;
    move_card(&app, recruiter, first, person, "Rejected", "Posisi terisi")
        .await
        .await
        .assert_redirect_back_without_errors();
    recruiter
        .put(
            &app,
            &format!("/ats/candidates/{person}/talent-pool"),
            json!({ "talent_pool": true }),
        )
        .await
        .assert_redirect_back_without_errors();
    let second = opened(&app, &office, 1, "k-2").await;

    let pool = page(&app, recruiter, "/ats/talent-pool", "candidates").await;
    assert_eq!(pool["data"][0]["id"], person);
    assert_eq!(pool["data"][0]["applications"][0]["stage"], "Rejected");
    assert!(pool["data"][0].get("email").is_none(), "{pool}");
    let openings = page(&app, recruiter, "/ats/talent-pool", "openings").await;
    assert_eq!(openings.as_array().unwrap().len(), 2);
    office.dewi.get(&app, "/ats/talent-pool").await.assert_status(403);

    added(&app, recruiter, second, person).await;
    let applications = page(&app, recruiter, &format!("/ats/candidates/{person}"), "applications").await;
    assert_eq!(applications.as_array().unwrap().len(), 2);
    assert_eq!(applications[0]["requisition_id"], second);
    assert_eq!(applications[0]["status"], "active");
}

/// One column of one row, as the database keeps it.
async fn kept(candidate: u64) -> (String, Option<String>) {
    in_tenant("maju-jaya", async || {
        let row = db::query!("SELECT status, closed_on::text AS closed_on FROM ats_candidates WHERE id = {candidate}")
            .select()
            .await
            .unwrap()
            .remove(0);

        (
            row.try_get::<String>("status").unwrap(),
            row.try_get::<Option<String>>("closed_on").unwrap(),
        )
    })
    .await
}

#[laravel::test(app = create)]
async fn a_requisition_opened_before_the_pipeline_gets_the_usual_stages_once(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let opened_one = opened(&app, &office, 1, "k-1").await;
    let held_one = opened(&app, &office, 1, "k-2").await;
    moved(&app, &office.recruiter, held_one, "hold").await;
    // Never opened: a draft has no stages and gets none.
    office
        .asker
        .post(
            &app,
            "/ats/requisitions",
            json!({
                "title": "Belum dibuka",
                "position_title": "Kasir",
                "headcount": 1,
                "reason": "expansion",
                "salary_min": 5_000_000,
                "salary_max": 6_000_000,
                "target_date": "2027-02-01",
                "client_key": "k-3",
            }),
        )
        .await
        .assert_redirect_back_without_errors();

    in_tenant("maju-jaya", async || {
        db::query!("DELETE FROM ats_stages").statement().await.unwrap();
        // Twice, for giving them must not mind what is already there.
        let mut tx = db::begin().await.unwrap();
        pipeline_migration::give_stages(&mut tx).await.unwrap();
        pipeline_migration::give_stages(&mut tx).await.unwrap();
        tx.commit().await.unwrap();

        let made = db::query!("SELECT count(*) AS n, count(DISTINCT requisition_id) AS r FROM ats_stages")
            .select()
            .await
            .unwrap()
            .remove(0);
        assert_eq!(made.try_get::<i64>("n").unwrap(), 16);
        assert_eq!(made.try_get::<i64>("r").unwrap(), 2);
    })
    .await;

    // What the backfill gives is what opening gives.
    let usual: Vec<&str> = DEFAULT_STAGES.iter().map(|(name, _)| *name).collect();
    for id in [opened_one, held_one] {
        assert_eq!(stage_names(&app, &office.recruiter, id).await, usual);
        let kinds: Vec<Value> = board(&app, &office.recruiter, id, "stages")
            .await
            .as_array()
            .unwrap()
            .iter()
            .map(|one| one["kind"].clone())
            .collect();
        let expected: Vec<Value> = DEFAULT_STAGES.iter().map(|(_, kind)| json!(kind)).collect();
        assert_eq!(kinds, expected);
    }
}

#[laravel::test(app = create)]
async fn the_clock_of_a_record_starts_when_its_last_application_ends(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let first = opened(&app, &office, 1, "k-1").await;
    let second = opened(&app, &office, 1, "k-2").await;
    let recruiter = &office.recruiter;
    let person = siti(&app, &office).await;
    added(&app, recruiter, first, person).await;
    added(&app, recruiter, second, person).await;

    move_card(&app, recruiter, first, person, "Rejected", "Tidak cocok")
        .await
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(kept(person).await, ("active".to_owned(), None));
    move_card(&app, recruiter, second, person, "Rejected", "Tidak cocok")
        .await
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(
        kept(person).await,
        ("rejected".to_owned(), Some("2026-12-14".to_owned()))
    );
    move_card(&app, recruiter, second, person, "Screening", "")
        .await
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(kept(person).await, ("active".to_owned(), None));
}

#[laravel::test(app = create)]
async fn a_merged_record_keeps_the_later_of_the_two_ends(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 1, "k-1").await;
    let other_job = opened(&app, &office, 1, "k-2").await;
    let recruiter = &office.recruiter;
    let keep = siti(&app, &office).await;
    added(&app, recruiter, id, keep).await;
    move_card(&app, recruiter, id, keep, "Rejected", "Tidak cocok")
        .await
        .await
        .assert_redirect_back_without_errors();

    app.travel_to("2026-12-18T02:00:00Z".parse::<Timestamp>().unwrap());
    let recruiter = &Person::with(&app, &platform, "sub-rudi", &RECRUITS).await;
    let answer = recruiter
        .post(
            &app,
            "/ats/candidates",
            json!({
                "full_name": "Siti A",
                "email": "siti@contoh.com",
                "source": "referral",
                "method": "email",
                "obtained_on": "2026-12-18",
                "allow_duplicate": true,
                "client_key": "twin",
            }),
        )
        .await;
    let twin: u64 = answer
        .header("location")
        .and_then(|to| to.strip_prefix("/ats/candidates/"))
        .unwrap()
        .parse()
        .unwrap();
    added(&app, recruiter, other_job, twin).await;
    move_card(&app, recruiter, other_job, twin, "Rejected", "Tidak cocok")
        .await
        .await
        .assert_redirect_back_without_errors();

    recruiter
        .post(
            &app,
            &format!("/ats/candidates/{keep}/merges"),
            json!({ "duplicate_id": twin }),
        )
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(kept(keep).await, ("rejected".to_owned(), Some("2026-12-18".to_owned())));
}

#[laravel::test(app = create)]
async fn the_application_an_employee_was_made_from_is_not_ended_here(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 2, "k-1").await;
    let recruiter = &office.recruiter;
    let person = siti(&app, &office).await;
    let application = added(&app, recruiter, id, person).await;
    move_card(&app, recruiter, id, person, "Hired", "")
        .await
        .await
        .assert_redirect_back_without_errors();
    // What the conversion of a later phase will say.
    in_tenant("maju-jaya", async || {
        db::query!("UPDATE ats_candidates SET status = 'hired' WHERE id = {person}")
            .statement()
            .await
            .unwrap();
    })
    .await;

    for to in ["Rejected", "Screening"] {
        move_card(&app, recruiter, id, person, to, "Coba")
            .await
            .await
            .assert_redirect_back_with_errors(&["action"]);
    }
    let version = card(&app, recruiter, id, person).await["version"].clone();
    recruiter
        .post(
            &app,
            &format!("/ats/applications/{application}/withdrawals"),
            json!({ "version": version }),
        )
        .await
        .assert_redirect_back_with_errors(&["action"]);
    assert_eq!(card(&app, recruiter, id, person).await["status"], "hired");
}

#[laravel::test(app = create)]
async fn a_refused_move_keeps_nothing_typed_and_a_removed_stage_is_said(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 1, "k-1").await;
    let recruiter = &office.recruiter;
    let person = siti(&app, &office).await;
    let application = added(&app, recruiter, id, person).await;
    let path = format!("/ats/applications/{application}/moves");

    // A stage that is gone since the board was drawn.
    recruiter
        .post(&app, &path, json!({ "stage_id": 9999, "version": 1 }))
        .await
        .assert_redirect_back_with_errors(&["action"]);
    let screening = stage(&app, recruiter, id, "Screening").await;
    recruiter
        .post(
            &app,
            &path,
            json!({ "stage_id": screening, "version": 7, "reason": "Alasan yang peka" }),
        )
        .await
        .assert_redirect_back_with_errors(&["action"])
        .assert_session_missing("_old_input.reason");
}

#[laravel::test(app = create)]
async fn a_recruiter_who_interviews_hands_in_before_seeing_the_others(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 1, "k-1").await;
    let person = siti(&app, &office).await;
    let application = added(&app, &office.recruiter, id, person).await;
    // Fina recruits too, and is put on the interview with Eko.
    let fina = &Person::with(
        &app,
        &platform,
        "sub-fina",
        &[permission::ATS_RECRUIT, permission::ATS_EVALUATE, permission::SELF_VIEW],
    )
    .await;
    let fina_id = in_tenant("maju-jaya", async || {
        db::query!("SELECT id FROM employees WHERE employee_number = 'E-5'")
            .select()
            .await
            .unwrap()
            .remove(0)
            .try_get::<i64>("id")
            .unwrap() as u64
    })
    .await;
    let interview_id = scheduled(&app, fina, application, &[fina_id, office.eko_id], "i-1").await;
    score(&app, &office.eko, interview_id, [5, 4], "Sangat baik")
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(file(&app, fina, application, "scorecards").await, json!([]));
    assert_eq!(file(&app, fina, application, "hidden_scores").await, 1);
    let interviews = file(&app, fina, application, "interviews").await;
    assert_eq!(interviews[0]["mine"], true);
    assert_eq!(interviews[0]["can_score"], true);
    assert_eq!(interviews[0]["can_cancel"], false);
    assert!(
        interviews[0]["interviewers"]
            .as_array()
            .unwrap()
            .iter()
            .all(|one| one["scored"].is_null()),
        "{interviews}"
    );
    // Another recruiter, on no interview, sees it.
    assert_eq!(
        file(&app, &office.recruiter, application, "scorecards")
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );

    score(&app, fina, interview_id, [2, 2], "Kurang")
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(
        file(&app, fina, application, "scorecards")
            .await
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[laravel::test(app = create)]
async fn another_tenants_pipeline_does_not_exist(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 1, "k-1").await;
    let person = siti(&app, &office).await;
    let application = added(&app, &office.recruiter, id, person).await;
    let interview_id = scheduled(&app, &office.recruiter, application, &[office.dewi_id], "i-1").await;
    // Sari works for Sentosa too, and recruits and scores there.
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
        let user = User::first_where(User::sub.eq("sub-sari".to_owned()))
            .await
            .unwrap()
            .unwrap();
        let wanted = [permission::ATS_RECRUIT.to_owned(), permission::ATS_EVALUATE.to_owned()];
        access::sync_access(&user, &sentosa, &[], &wanted).await.unwrap();
    })
    .await;

    for path in [
        format!("/ats/pipelines/{id}"),
        format!("/ats/applications/{application}"),
        format!("/ats/interviews/{interview_id}/calendar"),
    ] {
        sari.get(&app, &path).await.assert_status(404);
    }
    app.post(format!("/ats/applications/{application}/moves"))
        .with_cookies_from(&sari.cookies)
        .form([("tenant", tenant_id("sentosa")), ("stage_id", "1"), ("version", "1")])
        .await
        .assert_status(404);
}

async fn called_off(app: &Application, who: &Person, application: u64) -> Value {
    file(app, who, application, "interviews").await[0]["cancelled"].clone()
}

#[laravel::test(app = create)]
async fn an_application_that_is_rejected_or_withdrawn_calls_off_the_interviews_to_come(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let first = opened(&app, &office, 1, "k-1").await;
    let second = opened(&app, &office, 1, "k-2").await;
    let person = siti(&app, &office).await;
    let recruiter = &office.recruiter;
    let rejected = added(&app, recruiter, first, person).await;
    let left = added(&app, recruiter, second, person).await;
    scheduled(&app, recruiter, rejected, &[office.dewi_id], "i-1").await;
    scheduled(&app, recruiter, left, &[office.dewi_id], "i-2").await;

    move_card(&app, recruiter, first, person, "Rejected", "Belum cocok")
        .await
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(called_off(&app, recruiter, rejected).await, true);
    assert_eq!(called_off(&app, recruiter, left).await, false);

    let version = file(&app, recruiter, left, "application").await["version"].clone();
    recruiter
        .post(
            &app,
            &format!("/ats/applications/{left}/withdrawals"),
            json!({ "version": version }),
        )
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(called_off(&app, recruiter, left).await, true);

    assert_eq!(
        page(&app, &office.dewi, "/ats/my-interviews", "interviews").await,
        json!([])
    );
    let told: Vec<String> = told_to("sub-dewi").await.into_iter().map(|one| one.0).collect();
    assert_eq!(
        told.iter().filter(|said| said.contains("dibatalkan")).count(),
        2,
        "{told:?}"
    );
}
