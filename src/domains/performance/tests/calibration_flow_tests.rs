//! Calibration and publication over HTTP: the committee and what each member may touch, the reason
//! behind every change, that nobody sees a result before it is published, that a published result
//! never moves, and that no report gives away what a hidden group said.

use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::flow_tests::{Office, advance, page, posting, published, putting, trail};
use super::review_flow_tests::{Crew, crew, review, reviewing, words};
use crate::domains::employees::records::Employee;
use crate::domains::organization::{LineKind, NewLine, manage_reporting, ports as organization};
use crate::domains::performance::approved_results;
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::events::OutboxEvent;
use crate::shared::notifications::InAppNotification;
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::workforce::{Person, employee, tenant, works_in};
use crate::testing::fixtures::{create, in_tenant, platform};

const CALIBRATION: &str = "/performance/calibration";
const MY_RESULT: &str = "/performance/my-result";
const REPORTS: &str = "/performance/reports";

/// The seven reviews of Budi and the two of Andi, whose one subordinate is too few to be shown.
async fn answered(app: &Application, crew: &Crew, competency: u64) {
    let office = &crew.office;
    for (who, relation, score, comment) in [
        (&office.budi, "self", 4, "Sudah berusaha"),
        (&office.andi, "manager", 5, "Sangat baik"),
        (&office.citra, "peer", 3, "Citra: cukup"),
        (&crew.dewi, "peer", 3, "Membantu tim"),
        (&crew.eko, "peer", 4, "Bisa diandalkan"),
        (&crew.fina, "subordinate", 2, "Kurang waktu"),
        (&crew.gani, "subordinate", 2, "Arahan singkat"),
    ] {
        review(app, who, "Budi Santoso", relation, words(competency, score, comment)).await;
    }
    review(
        app,
        &office.andi,
        "Andi Pratama",
        "self",
        words(competency, 4, "Catatan Andi"),
    )
    .await;
    review(
        app,
        &office.budi,
        "Andi Pratama",
        "subordinate",
        words(competency, 1, "Rahasia Budi"),
    )
    .await;
}

async fn appoint(app: &Application, office: &Office, cycle: u64, employee: u64, departments: Value) {
    let path = format!("/performance/cycles/{cycle}/committee");
    let body = match departments {
        Value::Null => json!({ "employee_id": employee, "all_departments": true }),
        named => json!({ "employee_id": employee, "departments": named }),
    };
    posting(app, &office.hr, &path, body).await.assert_redirect();
}

fn adjusting(score: Option<&str>, potential: Option<&str>, reason: &str, revision: u32) -> Value {
    json!({
        "score": score,
        "potential": potential,
        "calibration_reason": reason,
        "revision": revision,
    })
}

fn of(cycle: u64, employee: u64) -> String {
    format!("/performance/cycles/{cycle}/calibrations/{employee}")
}

/// What the calibration page says was wrong with the last thing sent.
async fn said(app: &Application, who: &Person, page_path: &str, field: &str) -> String {
    let errors = page(app, who, page_path, "errors").await;

    errors[field]
        .as_str()
        .unwrap_or_else(|| panic!("no error on {field}: {errors}"))
        .to_owned()
}

/// The names in the rows of a list prop.
fn names(rows: &Value) -> Vec<String> {
    rows.as_array()
        .unwrap_or_else(|| panic!("not a list: {rows}"))
        .iter()
        .map(|one| one["name"].as_str().unwrap().to_owned())
        .collect()
}

fn row(rows: &Value, name: &str) -> Value {
    rows.as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == name)
        .unwrap_or_else(|| panic!("no {name} in {rows}"))
        .clone()
}

/// One number from the tenant's database. The statement is written out where it is asked.
macro_rules! number {
    ($sql:literal) => {
        in_tenant("maju-jaya", async || {
            laravel::db::query!($sql)
                .scalar::<i64>()
                .await
                .unwrap()
                .unwrap_or_default()
        })
        .await
    };
}

/// A change made behind the application's back.
macro_rules! run {
    ($sql:literal) => {
        in_tenant("maju-jaya", async || {
            laravel::db::query!($sql).statement().await.unwrap();
        })
        .await
    };
}

async fn approved(cycle: u64) -> Vec<(u64, String, Option<u8>, u32)> {
    in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&tenant().await);
        approved_results(scope, cycle)
            .await
            .unwrap()
            .into_iter()
            .map(|one| (one.employee_id, one.score.to_string(), one.box_number, one.version))
            .collect()
    })
    .await
}

async fn bell(sub: &'static str) -> Vec<String> {
    in_tenant("maju-jaya", async || {
        InAppNotification::query()
            .filter(InAppNotification::user_sub.eq(sub.to_owned()) & InAppNotification::read_at.is_null())
            .order_by(InAppNotification::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|one| one.title)
            .filter(|title| title.contains("Kalibrasi") || title.contains("Hasil kinerja"))
            .collect()
    })
    .await
}

/// Moves someone under another manager from the start of December.
async fn reassign(employee_id: u64, manager: u64) {
    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        let proposer = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        let line = NewLine {
            employee_id,
            manager_id: Some(manager),
            kind: LineKind::Primary,
            effective_from: "2026-12-01".parse().unwrap(),
            reason: "Pindah tim".to_owned(),
        };
        manage_reporting::propose(&organization(), &tenant, &proposer, line)
            .await
            .unwrap()
            .unwrap();
        let waiting = manage_reporting::pending(&organization(), TenantScope::of(&tenant))
            .await
            .unwrap();
        let decider = User {
            sub: "sub-penyetuju".to_owned(),
            ..proposer
        };
        manage_reporting::decide(&organization(), &tenant, &decider, waiting[0].id, true, None)
            .await
            .unwrap()
            .unwrap();
    })
    .await;
}

/// A participant record for the account that keeps performance.
async fn hr_employee() -> u64 {
    employee("E-9", "Sari Dewi", "2022-01-03", Some("sub-sari")).await
}

#[laravel::test(app = create)]
async fn the_committee_calibrates_only_its_departments_never_itself_and_always_says_why(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let crew = Box::pin(crew(&app, &platform)).await;
    let office = &crew.office;
    let (cycle, competency) = Box::pin(reviewing(&app, &crew)).await;
    Box::pin(answered(&app, &crew, competency)).await;
    let potentials = |employee: u64| format!("/performance/cycles/{cycle}/potentials/{employee}");

    // Only HR puts people on the committee, and only those who can sign in.
    let path = format!("/performance/cycles/{cycle}/committee");
    posting(
        &app,
        &office.andi,
        &path,
        json!({ "employee_id": office.citra_id, "all_departments": true }),
    )
    .await
    .assert_forbidden();
    let ghost = employee("E-8", "Tanpa Akun", "2023-01-02", None).await;
    appoint(&app, office, cycle, ghost, Value::Null).await;
    assert_eq!(
        said(&app, &office.hr, &format!("/performance/cycles/{cycle}"), "employee_id").await,
        "Anggota komite harus karyawan aktif yang sudah punya akun."
    );
    appoint(&app, office, cycle, office.citra_id, json!(["Operasional"])).await;
    appoint(&app, office, cycle, office.citra_id, json!(["Operasional"])).await;
    appoint(&app, office, cycle, crew.andi_id, Value::Null).await;
    assert_eq!(
        trail("performance.committee_appointed").await,
        2,
        "the same again is not written"
    );

    // The potential is the manager's alone, while reviews are open.
    office.hr.get(&app, "/performance/team-goals").await.assert_ok();
    for other in [&office.hr, &office.citra] {
        putting(&app, other, &potentials(office.budi_id), json!({ "potential": "low" }))
            .await
            .assert_not_found();
    }
    putting(
        &app,
        &office.andi,
        &potentials(crew.andi_id),
        json!({ "potential": "high" }),
    )
    .await
    .assert_not_found();
    let team = format!("/performance/team-goals?cycle={cycle}");
    putting(
        &app,
        &office.andi,
        &potentials(office.budi_id),
        json!({ "potential": "high" }),
    )
    .await
    .assert_status(303);
    assert_eq!(
        row(&page(&app, &office.andi, &team, "potentials").await, "Budi Santoso")["potential"],
        "high"
    );

    // Before calibration the committee has nothing to look at.
    assert_eq!(page(&app, &office.citra, CALIBRATION, "cycles").await, json!([]));
    office
        .citra
        .get(&app, &format!("{CALIBRATION}?cycle={cycle}"))
        .await
        .assert_not_found();
    putting(
        &app,
        &office.citra,
        &of(cycle, office.budi_id),
        adjusting(Some("3"), None, "Dini", 0),
    )
    .await
    .assert_not_found();

    advance(&app, office, cycle, "calibration").await;
    assert_eq!(number!("SELECT count(*) FROM performance_results"), 7);
    assert_eq!(bell("sub-citra").await, ["Kalibrasi Semester 1 2027 menunggu komite"]);
    assert_eq!(
        page(&app, &office.andi, &team, "potentials").await,
        json!([]),
        "no longer the manager's to change"
    );
    putting(
        &app,
        &office.andi,
        &potentials(office.budi_id),
        json!({ "potential": "low" }),
    )
    .await
    .assert_status(303);
    assert_eq!(
        number!("SELECT count(*) FROM performance_results WHERE potential = 'high'"),
        1
    );

    // Each member sees their departments, and never themselves.
    let board = format!("{CALIBRATION}?cycle={cycle}");
    assert_eq!(
        names(&page(&app, &office.citra, &board, "rows").await),
        ["Budi Santoso"]
    );
    let andis = names(&page(&app, &office.andi, &board, "rows").await);
    assert!(andis.contains(&"Budi Santoso".to_owned()) && andis.contains(&"Citra Ayu".to_owned()));
    assert!(!andis.contains(&"Andi Pratama".to_owned()), "{andis:?}");
    let distribution = page(&app, &office.andi, &board, "distribution").await;
    let counted: u64 = distribution
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["scored"].as_u64().unwrap() + one["unscored"].as_u64().unwrap())
        .sum();
    assert_eq!(counted, andis.len() as u64, "the spread is of the rows seen");

    // Not on the committee: not there.
    for outsider in [&crew.dewi, &office.budi, &office.hr] {
        assert_eq!(page(&app, outsider, CALIBRATION, "rows").await, json!([]));
        outsider.get(&app, &board).await.assert_not_found();
        putting(
            &app,
            outsider,
            &of(cycle, office.citra_id),
            adjusting(Some("3"), None, "Coba", 0),
        )
        .await
        .assert_not_found();
    }
    // Outside the departments, and one's own: not there either.
    for (who, subject) in [
        (&office.citra, crew.andi_id),
        (&office.citra, office.citra_id),
        (&office.andi, crew.andi_id),
    ] {
        putting(&app, who, &of(cycle, subject), adjusting(Some("3"), None, "Coba", 0))
            .await
            .assert_not_found();
        who.get(&app, &format!("{board}&employee={subject}"))
            .await
            .assert_not_found();
    }

    // Every change says why, and stays on the scale. What is refused is not kept in the session.
    for (body, field, message) in [
        (
            adjusting(Some("3"), None, "  ", 0),
            "calibration_reason",
            "Tulis alasan perubahannya.",
        ),
        (
            adjusting(Some("6"), None, "Terlalu rahasia", 0),
            "score",
            "Skor antara 1 dan 5.",
        ),
    ] {
        putting(&app, &office.citra, &of(cycle, office.budi_id), body)
            .await
            .assert_redirect()
            .assert_session_missing("_old_input.calibration_reason");
        assert_eq!(said(&app, &office.citra, &board, field).await, message);
    }
    assert_eq!(number!("SELECT count(*) FROM performance_calibrations"), 0);

    let first = adjusting(Some("3.4"), None, "Disetarakan antar tim", 0);
    putting(&app, &office.citra, &of(cycle, office.budi_id), first.clone())
        .await
        .assert_status(303);
    putting(&app, &office.citra, &of(cycle, office.budi_id), first)
        .await
        .assert_status(303);
    assert_eq!(
        number!("SELECT count(*) FROM performance_calibrations"),
        1,
        "a double click"
    );

    // A page opened before that change does not overwrite it.
    putting(
        &app,
        &office.andi,
        &of(cycle, office.budi_id),
        adjusting(Some("2"), None, "Basi", 0),
    )
    .await
    .assert_status(303);
    assert!(
        said(&app, &office.andi, &board, "calibration_reason")
            .await
            .starts_with("Anggota komite lain sudah mengubahnya")
    );
    putting(
        &app,
        &office.andi,
        &of(cycle, office.budi_id),
        adjusting(Some("3.4"), Some("medium"), "Potensi disepakati", 1),
    )
    .await
    .assert_status(303);

    // The computed score is as it was; the changes and their reasons are all kept, encrypted.
    let budi = row(&page(&app, &office.citra, &board, "rows").await, "Budi Santoso");
    assert_eq!(budi["raw_score"], "4.2393");
    assert_eq!(budi["calibrated_score"], "3.4");
    assert_eq!(budi["final_score"], "3.4");
    assert_eq!(budi["potential"], "high");
    assert_eq!(budi["final_potential"], "medium");
    assert_eq!(budi["box_number"], 5);
    assert_eq!(budi["revision"], 2);
    assert_eq!(
        number!("SELECT count(*) FROM performance_results WHERE raw_score = 42393 AND calibrated_score = 34000"),
        1
    );
    assert_eq!(
        number!("SELECT count(*) FROM performance_calibrations WHERE reason LIKE '%Disetarakan%'"),
        0
    );
    let person = page(
        &app,
        &office.citra,
        &format!("{board}&employee={}", office.budi_id),
        "person",
    )
    .await;
    let history: Vec<(&str, &str, &str)> = person["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| {
            (
                one["reason"].as_str().unwrap(),
                one["score_before"].as_str().unwrap(),
                one["score_after"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        history,
        [
            ("Potensi disepakati", "3.4", "3.4"),
            ("Disetarakan antar tim", "4.2393", "3.4")
        ]
    );
    // The committee weighs numbers; what was written is not for it.
    assert_eq!(person["competencies"][0]["comments"], json!([]));
    assert!(!person.to_string().contains("Membantu tim"), "{person}");

    assert_eq!(trail("performance.result_calibrated").await, 2);
    assert_eq!(published("hrms.performance.result_calibrated.v1").await, 2);
    in_tenant("maju-jaya", async || {
        for audit in AuditEvent::query()
            .filter(AuditEvent::action.eq("performance.result_calibrated".to_owned()))
            .get()
            .await
            .unwrap()
        {
            let meta = serde_json::to_string(&audit.meta.0).unwrap();
            assert!(!meta.contains("3.4") && !meta.contains("Disetarakan"), "{meta}");
        }
        for event in OutboxEvent::query()
            .filter(OutboxEvent::name.eq("hrms.performance.result_calibrated.v1".to_owned()))
            .get()
            .await
            .unwrap()
        {
            let payload = event.payload.0.to_string();
            assert!(
                !payload.contains("3.4") && !payload.contains("Disetarakan"),
                "{payload}"
            );
        }
    })
    .await;

    // HR reads the figures and the history on the results page.
    let results = format!("/performance/cycles/{cycle}/results");
    let sheet = page(
        &app,
        &office.hr,
        &format!("{results}?employee={}", office.budi_id),
        "sheet",
    )
    .await;
    assert_eq!(sheet["history"].as_array().unwrap().len(), 2);
    assert_eq!(sheet["employee"]["raw_score"], "4.2393");

    // Taken off the committee, the page is gone; and the record alone does not carry the place.
    office
        .hr
        .delete(&app, &format!("{path}/{}", office.citra_id))
        .await
        .assert_redirect();
    office.citra.get(&app, &board).await.assert_not_found();
    run!("UPDATE performance_committee_members SET member_sub = 'sub-orang-lain'");
    office.andi.get(&app, &board).await.assert_not_found();

    // A cycle whose figures were never kept gets them when they are first asked for.
    run!("DELETE FROM performance_results");
    office.hr.get(&app, &results).await.assert_ok();
    assert_eq!(number!("SELECT count(*) FROM performance_results"), 7);
}

#[laravel::test(app = create)]
async fn nothing_is_seen_before_publication_and_a_published_result_never_moves(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let crew = Box::pin(crew(&app, &platform)).await;
    let office = &crew.office;
    hr_employee().await;
    let (cycle, competency) = Box::pin(reviewing(&app, &crew)).await;
    Box::pin(answered(&app, &crew, competency)).await;
    appoint(&app, office, cycle, office.citra_id, Value::Null).await;
    let results = format!("/performance/cycles/{cycle}/results");
    let mine = format!("{MY_RESULT}?cycle={cycle}");
    let nine = format!("/performance/nine-box?cycle={cycle}");
    let reports = format!("{REPORTS}?cycle={cycle}");
    let csv = |section: &str| format!("{REPORTS}/{section}?cycle={cycle}");
    let acknowledgement = format!("{MY_RESULT}/{cycle}/acknowledgement");
    let potentials = format!("/performance/cycles/{cycle}/potentials/{}", office.budi_id);
    putting(&app, &office.andi, &potentials, json!({ "potential": "high" }))
        .await
        .assert_status(303);
    advance(&app, office, cycle, "calibration").await;
    putting(
        &app,
        &office.citra,
        &of(cycle, office.budi_id),
        adjusting(Some("3.4"), None, "Alasan untuk komite saja", 0),
    )
    .await
    .assert_status(303);

    // Neither the person nor their manager learns anything, by any way in.
    for who in [&office.budi, &office.andi] {
        assert_eq!(page(&app, who, MY_RESULT, "result").await, Value::Null);
        who.get(&app, &mine).await.assert_not_found();
        who.get(&app, &nine).await.assert_not_found();
        who.get(&app, &results).await.assert_forbidden();
        who.get(&app, &format!("{CALIBRATION}?cycle={cycle}"))
            .await
            .assert_not_found();
        who.get(&app, &csv("results")).await.assert_not_found();
        who.get(&app, &csv("distribution")).await.assert_not_found();
        posting(&app, who, &acknowledgement, json!({})).await.assert_not_found();
    }
    let andis = page(&app, &office.andi, &reports, "reports").await;
    assert_eq!(andis["results"], Value::Null);
    assert_eq!(andis["distribution"], Value::Null);
    assert!(!office.budi.get(&app, &reports).await.text().contains("3.4"));
    assert!(approved(cycle).await.is_empty(), "nothing is handed on yet");

    // HR keeps performance and takes part: their own stays out of every list.
    let listed = names(&page(&app, &office.hr, &results, "results").await);
    assert!(!listed.contains(&"Sari Dewi".to_owned()), "{listed:?}");
    let hr_reports = page(&app, &office.hr, &reports, "reports").await;
    assert!(!names(&hr_reports["results"]).contains(&"Sari Dewi".to_owned()));
    assert!(!names(&page(&app, &office.hr, &nine, "rows").await).contains(&"Sari Dewi".to_owned()));
    assert!(!office.hr.get(&app, &csv("results")).await.text().contains("Sari Dewi"));
    assert_eq!(page(&app, &office.hr, MY_RESULT, "result").await, Value::Null);

    advance(&app, office, cycle, "published").await;
    advance(&app, office, cycle, "published").await;
    assert_eq!(trail("performance.results_published").await, 1, "a double click");
    assert_eq!(published("hrms.performance.results_published.v1").await, 1);
    assert_eq!(
        bell("sub-budi").await,
        ["Hasil kinerja Semester 1 2027 sudah terbit. Baca dan akui."]
    );
    assert!(bell("sub-citra").await.iter().all(|one| !one.contains("Kalibrasi")));

    // The person sees the score and what may be quoted: no potential, box, or reason.
    let result = page(&app, &office.budi, &mine, "result").await;
    assert_eq!(result["final_score"], "3.4");
    assert_eq!(result["calibrated"], true);
    assert_eq!(result["kpi"], "4.3333");
    let groups: Vec<&str> = result["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["group"].as_str().unwrap())
        .collect();
    assert_eq!(groups, ["self", "manager", "colleagues"]);
    let mut keys: Vec<&String> = result.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "acknowledged_on",
            "calibrated",
            "competencies",
            "competency",
            "final_score",
            "groups",
            "kpi",
            "published_on",
            "response",
            "summaries",
        ]
    );
    let text = office.budi.get(&app, &mine).await.text();
    assert!(!text.contains("Alasan untuk komite"), "{text}");
    // Too few answered to Andi: their word is nowhere, for him or anyone.
    let andi = office.andi.get(&app, &mine).await.text();
    assert!(!andi.contains("Rahasia Budi"), "{andi}");
    let andi = page(&app, &office.andi, &mine, "result").await;
    assert_eq!(
        andi["groups"],
        json!([{ "group": "self", "responses": 1, "score": "4" }])
    );
    assert_eq!(andi["final_score"], Value::Null);

    assert_eq!(
        approved(cycle).await,
        [(office.budi_id, "3.4".to_owned(), Some(8), 2)],
        "only those with a score"
    );

    // Calibration is over.
    putting(
        &app,
        &office.citra,
        &of(cycle, office.budi_id),
        adjusting(Some("1"), None, "Terlambat", 1),
    )
    .await
    .assert_not_found();
    appoint(&app, office, cycle, crew.dewi_id, Value::Null).await;
    assert_eq!(number!("SELECT count(*) FROM performance_committee_members"), 1);

    // The person acknowledges once, and their answer is kept encrypted.
    let answer = json!({ "response_text": "Saya sudah membaca, terima kasih" });
    posting(&app, &office.budi, &acknowledgement, answer.clone())
        .await
        .assert_status(303);
    posting(&app, &office.budi, &acknowledgement, answer)
        .await
        .assert_status(303);
    posting(
        &app,
        &office.budi,
        &acknowledgement,
        json!({ "response_text": "Berubah pikiran" }),
    )
    .await
    .assert_redirect()
    .assert_session_missing("_old_input.response_text");
    assert_eq!(
        said(&app, &office.budi, &mine, "response_text").await,
        "Hasil ini sudah Anda akui."
    );
    assert_eq!(trail("performance.result_acknowledged").await, 1);
    assert!(bell("sub-budi").await.is_empty());
    assert_eq!(
        number!("SELECT count(*) FROM performance_results WHERE response LIKE '%terima kasih%'"),
        0
    );
    let sheet = page(
        &app,
        &office.hr,
        &format!("{results}?employee={}", office.budi_id),
        "sheet",
    )
    .await;
    assert_eq!(sheet["response"], "Saya sudah membaca, terima kasih");

    let before = page(&app, &office.budi, &mine, "result").await;
    let listed = page(&app, &office.hr, &results, "results").await;
    let boxes = approved(cycle).await;

    // Goals, check-ins, competencies, settings and the reporting line all change; nothing moves.
    run!("UPDATE performance_measures SET actual = 0");
    run!("UPDATE performance_goals SET weight = 1");
    run!("UPDATE performance_cycle_competencies SET name = 'Diganti'");
    run!("UPDATE performance_participants SET department = 'Keuangan', potential = 'low'");
    run!("UPDATE performance_cycles SET settings = jsonb_set(settings::jsonb, '{{kpi_weight}}', '10')::json");
    run!("DELETE FROM performance_anonymous_responses");
    reassign(office.budi_id, office.citra_id).await;

    assert_eq!(page(&app, &office.budi, &mine, "result").await, before);
    assert_eq!(page(&app, &office.hr, &results, "results").await, listed);
    assert_eq!(approved(cycle).await, boxes);

    // The team follows today's line: the new manager sees him, the old one no longer does.
    assert_eq!(names(&page(&app, &office.citra, &nine, "rows").await), ["Budi Santoso"]);
    office.andi.get(&app, &nine).await.assert_not_found();
    office.andi.get(&app, &csv("results")).await.assert_not_found();

    // A closed cycle stays readable.
    advance(&app, office, cycle, "closed").await;
    assert_eq!(page(&app, &office.budi, &mine, "result").await, before);
    assert_eq!(approved(cycle).await, boxes);
}

#[laravel::test(app = create)]
async fn reports_and_their_files_keep_to_the_team_and_hide_what_is_hidden(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let crew = Box::pin(crew(&app, &platform)).await;
    let office = &crew.office;
    let (cycle, competency) = Box::pin(reviewing(&app, &crew)).await;
    Box::pin(answered(&app, &crew, competency)).await;
    works_in(crew.andi_id, "Manajemen").await;
    in_tenant("maju-jaya", async || {
        update!(Employee::query().filter(Employee::id.eq(crew.eko_id)) {
            full_name: "=HYPERLINK(\"x\")".to_owned(),
        })
        .await
        .unwrap();
    })
    .await;
    let reports = format!("{REPORTS}?cycle={cycle}");
    let csv = |section: &str| format!("{REPORTS}/{section}?cycle={cycle}");

    // An action item between Andi and Budi, for the ageing of both sides.
    posting(
        &app,
        &office.andi,
        "/performance/one-on-ones",
        json!({ "with_employee_id": office.budi_id, "scheduled_on": "2026-12-14" }),
    )
    .await
    .assert_status(303);
    let meeting = page(&app, &office.andi, "/performance/one-on-ones", "meetings").await[0]["id"]
        .as_u64()
        .unwrap();
    posting(
        &app,
        &office.andi,
        &format!("/performance/one-on-ones/{meeting}/action-items"),
        json!({ "owner_employee_id": office.budi_id, "action_text": "Rahasia tindak lanjut", "due_on": "2026-12-14" }),
    )
    .await
    .assert_status(303);

    // Scores wait for reviews to close; counts do not.
    let running = page(&app, &office.hr, &reports, "reports").await;
    assert_eq!(running["results"], Value::Null);
    assert_eq!(running["distribution"], Value::Null);
    assert_eq!(running["gaps"], Value::Null);
    let rate = |reports: &Value, relation: &str| {
        let row = reports["responses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["relation"] == relation)
            .unwrap()
            .clone();
        (row["sent"].as_u64().unwrap(), row["asked"].as_u64().unwrap())
    };
    assert_eq!(rate(&running, "peer"), (3, 3));
    office.hr.get(&app, &csv("results")).await.assert_not_found();

    advance(&app, office, cycle, "calibration").await;
    let company = page(&app, &office.hr, &reports, "reports").await;
    let operasional = company["distribution"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["department"] == "Operasional")
        .unwrap();
    assert_eq!(operasional["average_final"], "4.2393");
    assert_eq!(operasional["high"], 1);
    // Andi gave 5 as manager; Budi gave himself 4.
    let gap = row(&company["gaps"], "Andi Pratama");
    assert_eq!(
        (gap["rated"].as_u64(), gap["average"].as_str(), gap["self_gap"].as_str()),
        (Some(1), Some("5"), Some("-1"))
    );
    let ageing = row(&page(&app, &office.hr, &reports, "actions").await, "Budi Santoso");
    assert_eq!((ageing["open"].as_u64(), ageing["done"].as_u64()), (Some(1), Some(0)));

    for section in [
        "goals",
        "reviews",
        "responses",
        "distribution",
        "gaps",
        "results",
        "actions",
    ] {
        let file = office.hr.get(&app, &csv(section)).await;
        file.assert_header_contains("content-type", "text/csv");
        file.assert_header_contains("content-disposition", &format!("kinerja-{section}"));
        let text = file.text();
        for hidden in [
            "Rahasia",
            "Membantu tim",
            "Citra: cukup",
            "Catatan Andi",
            "Sudah berusaha",
        ] {
            assert!(!text.contains(hidden), "{section}: {text}");
        }
        assert!(
            !text.contains(",=HYPERLINK") && !text.contains("\n=HYPERLINK"),
            "{text}"
        );
    }
    let listed = office.hr.get(&app, &csv("results")).await.text();
    assert!(listed.contains("\"'=HYPERLINK(\"\"x\"\")\""), "{listed}");
    assert_eq!(trail("performance.report_exported").await, 8);
    office.hr.get(&app, &csv("lain")).await.assert_not_found();

    // A manager: the team's progress and action items, and no score before publication.
    let team = page(&app, &office.andi, &reports, "reports").await;
    assert_eq!(team["goals"].as_array().unwrap().len(), 1);
    assert_eq!(team["goals"][0]["department"], "Operasional");
    assert_eq!(team["goals"][0]["participants"], 1);
    assert_eq!(team["responses"], Value::Null);
    assert_eq!(team["gaps"], Value::Null);
    assert_eq!(team["results"], Value::Null);
    assert_eq!(
        names(&page(&app, &office.andi, &reports, "actions").await),
        ["Budi Santoso"]
    );
    office.andi.get(&app, &csv("goals")).await.assert_ok();
    for hidden in ["results", "distribution", "gaps", "responses"] {
        office.andi.get(&app, &csv(hidden)).await.assert_not_found();
    }
    // Budi's own action item is his, not his team's.
    assert_eq!(page(&app, &office.budi, &reports, "actions").await, json!([]));

    // Nobody answers to Citra: there is nothing to report to her.
    assert_eq!(page(&app, &office.citra, REPORTS, "has_audience").await, false);
    assert_eq!(page(&app, &office.citra, REPORTS, "reports").await, Value::Null);
    office.citra.get(&app, &csv("goals")).await.assert_not_found();
    office.citra.get(&app, &csv("actions")).await.assert_not_found();
    office.citra.get(&app, &reports).await.assert_not_found();

    advance(&app, office, cycle, "published").await;
    let team = page(&app, &office.andi, &reports, "reports").await;
    assert_eq!(names(&team["results"]), ["Budi Santoso"]);
    assert_eq!(team["gaps"], Value::Null);
    assert_eq!(
        team["results"][0]["groups"],
        json!([]),
        "a team report holds the outcome, not what each kind of rater gave"
    );
    let file = office.andi.get(&app, &csv("results")).await.text();
    assert!(
        file.contains("Budi Santoso") && !file.contains("Andi Pratama"),
        "{file}"
    );
    let shown = page(&app, &office.hr, &reports, "reports").await;
    assert!(shown["reviews"].as_array().unwrap().len() > 1);
}

#[laravel::test(app = create)]
async fn a_member_put_back_on_the_committee_is_told_again(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let crew = Box::pin(crew(&app, &platform)).await;
    let office = &crew.office;
    let (cycle, _) = Box::pin(reviewing(&app, &crew)).await;
    advance(&app, office, cycle, "calibration").await;
    let told = ["Kalibrasi Semester 1 2027 menunggu komite"];
    let member = format!("/performance/cycles/{cycle}/committee/{}", office.citra_id);

    appoint(&app, office, cycle, office.citra_id, Value::Null).await;
    assert_eq!(bell("sub-citra").await, told);
    office.hr.delete(&app, &member).await.assert_redirect();
    assert!(bell("sub-citra").await.is_empty());
    appoint(&app, office, cycle, office.citra_id, Value::Null).await;
    assert_eq!(bell("sub-citra").await, told);
}
