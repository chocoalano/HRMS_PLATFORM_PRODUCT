//! Quizzes, certificates, what the daily job chases and the reports, over HTTP.

use laravel::model::update;
use laravel::storage;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::flow_tests::{
    School, assign, at, chapter, course, done, editor, events, learning, page, publish, said, school, written,
};
use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::domains::lms::{
    AttemptStatus, Closing, CourseRepository as _, CourseSettings, Ports as _, QuizRepository as _, ports,
};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::workforce::{
    Person, SELF, employee, joins, leaves, reports_to, suspends, tenant, told_to,
};
use crate::testing::fixtures::{audit_trails, create, in_tenant, platform, tenant_id};

const DAY: i64 = 86_400;

/// The questions every quiz here is made of, with the answers as they are written; the first one
/// given is the right one.
const QUESTIONS: [(&str, &[&str]); 3] = [
    ("Warna APAR kelas A?", &["Jawab-satu", "Keliru-1a", "Keliru-1b"]),
    ("Nomor darurat?", &["Jawab-dua", "Keliru-2a"]),
    ("APAR diperiksa tiap bulan.", &["Benar", "Salah"]),
];

fn right(question: &str) -> &'static str {
    QUESTIONS
        .iter()
        .find(|(text, _)| *text == question)
        .unwrap_or_else(|| panic!("an unknown question: {question}"))
        .1[0]
}

/// A request as the pages send it: JSON, marked as Inertia's.
pub(super) fn posted(app: &Application, who: &Person, path: &str, mut body: Value) -> TestRequest {
    body["tenant"] = json!(tenant_id("maju-jaya"));
    app.post(path)
        .with_cookies_from(&who.cookies)
        .from("/dashboard")
        .json(body)
        // After `json`, which would ask for JSON back where a browser's visit asks for a page.
        .header("x-inertia", "true")
        .header("accept", "text/html, application/xhtml+xml")
}

async fn put(app: &Application, who: &Person, path: &str, body: Value) {
    who.put(app, path, body).await.assert_redirect();
    let answer = who.get(app, "/lms/my-learning").await;
    let errors = answer.assert_inertia().prop("errors").cloned().unwrap_or_default();
    assert!(
        errors.as_object().is_none_or(serde_json::Map::is_empty),
        "{path}: {errors}"
    );
}

async fn bank(app: &Application, school: &School) -> Vec<Value> {
    page(app, &school.hr, "/lms/question-bank", "questions")
        .await
        .as_array()
        .unwrap()
        .clone()
}

/// The three questions in the bank, the first option of each the right one.
async fn questions(app: &Application, school: &School) -> Vec<u64> {
    let mut ids = Vec::new();
    for (text, options) in QUESTIONS {
        let boolean = options == ["Benar", "Salah"];
        let body = json!({
            "kind": if boolean { "boolean" } else { "choice" },
            "topic": "K3",
            "question": text,
            "options": if boolean { json!([]) } else { json!(options) },
            "correct": 0,
            "client_key": text,
        });
        done(app, &school.hr, "/lms/question-bank", body.clone()).await;
        // The same form sent twice makes one question.
        done(app, &school.hr, "/lms/question-bank", body).await;
        let id = bank(app, school)
            .await
            .iter()
            .find(|row| row["question"] == text)
            .unwrap()["id"]
            .as_u64()
            .unwrap();
        ids.push(id);
    }
    assert_eq!(bank(app, school).await.len(), 3);

    ids
}

/// A published course of one text lesson with a quiz over the three questions.
pub(super) async fn examined(app: &Application, school: &School, title: &str, settings: Value) -> (u64, Vec<u64>) {
    let course = course(app, school, title).await;
    let only = chapter(app, school, course, "Bab").await;
    written(app, school, only, "Materi").await;
    let ids = questions(app, school).await;
    let mut quiz = settings;
    quiz["question_ids"] = json!(ids);
    put(app, &school.hr, &format!("/lms/courses/{course}/quiz"), quiz).await;
    publish(app, school, course).await;

    (course, ids)
}

pub(super) fn plain_quiz() -> Value {
    json!({ "pass_score": 100, "max_attempts": 3 })
}

/// The newest enrolment of the person on their list.
async fn enrolment(app: &Application, who: &Person) -> u64 {
    learning(app, who)
        .await
        .iter()
        .map(|row| row["id"].as_u64().unwrap())
        .max()
        .expect("an enrolment")
}

/// Opens and marks done every lesson of the enrolment's one-lesson course.
pub(super) async fn studied(app: &Application, who: &Person, enrolment: u64) {
    let player = page(app, who, &format!("/lms/learning/{enrolment}"), "enrollment").await;
    let lesson = player["lesson"]["id"].as_u64().expect("a lesson");
    // The player's first beat is what notes the lesson as opened.
    let beat = format!("/lms/learning/{enrolment}/lessons/{lesson}/heartbeats");
    who.post(app, &beat, json!({})).await.assert_ok();
    done(
        app,
        who,
        &format!("/lms/learning/{enrolment}/lessons/{lesson}/completion"),
        json!({}),
    )
    .await;
}

pub(super) async fn sitting(app: &Application, who: &Person, enrolment: u64) -> Value {
    page(app, who, &format!("/lms/learning/{enrolment}/quiz"), "quiz").await
}

pub(super) fn attempts(enrolment: u64) -> String {
    format!("/lms/learning/{enrolment}/quiz/attempts")
}

pub(super) fn submission(enrolment: u64, attempt: &Value) -> String {
    format!("/lms/learning/{enrolment}/quiz/attempts/{}/submission", attempt["id"])
}

/// Answers to a running attempt, `rightly` of them right, chosen by the words on the screen.
pub(super) fn answers(running: &Value, rightly: usize) -> Value {
    let answers: Vec<Value> = running["questions"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(place, asked)| {
            let wanted = right(asked["question"].as_str().unwrap());
            let options = asked["options"].as_array().unwrap();
            let choice = options
                .iter()
                .position(|option| (option == wanted) == (place < rightly))
                .unwrap();

            json!({ "item": asked["item"], "choice": choice })
        })
        .collect();

    json!({ "answers": answers })
}

pub(super) async fn start(app: &Application, who: &Person, enrolment: u64) -> Value {
    done(app, who, &attempts(enrolment), json!({})).await;

    sitting(app, who, enrolment).await["running"].clone()
}

pub(super) async fn send(app: &Application, who: &Person, enrolment: u64, running: &Value, rightly: usize) {
    posted(app, who, &submission(enrolment, running), answers(running, rightly))
        .await
        .assert_redirect();
}

/// The whole page as it reaches the browser, props and all.
async fn source(app: &Application, who: &Person, path: &str) -> String {
    who.get(app, path).await.assert_ok().text()
}

/// Nothing in what the learner is sent names or marks a right answer.
async fn keyless(app: &Application, who: &Person, enrolment: u64) {
    for path in [
        format!("/lms/learning/{enrolment}"),
        format!("/lms/learning/{enrolment}/quiz"),
        "/lms/my-learning".to_owned(),
        "/lms/certificates".to_owned(),
    ] {
        let page = source(app, who, &path).await;
        for word in ["correct", "is_right", "answer_key", "kunci jawaban"] {
            assert!(!page.to_lowercase().contains(word), "{word} on {path}");
        }
    }
}

#[laravel::test(app = create)]
async fn the_answer_key_never_reaches_a_learner(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = storage::fake("local").unwrap();

    Box::pin(keys(&app, &platform)).await;
}

async fn keys(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    let (course, ids) = examined(app, &school, "K3", plain_quiz()).await;
    assign(app, &school, course, school.budi_id).await;
    let own = enrolment(app, &school.budi).await;

    // Before the lessons are done the quiz shows no question at all.
    keyless(app, &school.budi, own).await;
    let before = source(app, &school.budi, &format!("/lms/learning/{own}/quiz")).await;
    assert!(!before.contains("Nomor darurat"), "no question before an attempt");
    studied(app, &school.budi, own).await;
    keyless(app, &school.budi, own).await;

    let running = start(app, &school.budi, own).await;
    assert_eq!(running["questions"].as_array().unwrap().len(), 3);
    for asked in running["questions"].as_array().unwrap() {
        let mut fields: Vec<&String> = asked.as_object().unwrap().keys().collect();
        fields.sort_unstable();
        assert_eq!(fields, ["item", "kind", "options", "question"]);
    }
    keyless(app, &school.budi, own).await;

    // What is refused says nothing about the answers either.
    posted(
        app,
        &school.budi,
        &submission(own, &running),
        json!({ "answers": "semua" }),
    )
    .await
    .assert_redirect();
    keyless(app, &school.budi, own).await;

    // Not after a failed attempt, nor after passing.
    send(app, &school.budi, own, &running, 1).await;
    assert_eq!(sitting(app, &school.budi, own).await["past"][0]["passed"], false);
    keyless(app, &school.budi, own).await;
    let second = start(app, &school.budi, own).await;
    send(app, &school.budi, own, &second, 3).await;
    assert_eq!(sitting(app, &school.budi, own).await["past"][0]["passed"], true);
    keyless(app, &school.budi, own).await;

    // The bank and the editor, which hold the keys, are L&D's.
    for path in ["/lms/question-bank".to_owned(), format!("/lms/courses/{course}")] {
        school.budi.get(app, &path).await.assert_status(403);
    }
    school
        .budi
        .post(app, "/lms/question-bank", json!({}))
        .await
        .assert_status(403);
    school
        .budi
        .put(app, &format!("/lms/questions/{}", ids[0]), json!({}))
        .await
        .assert_status(403);
    school
        .budi
        .put(app, &format!("/lms/questions/{}/archival", ids[0]), json!({}))
        .await
        .assert_status(403);
    school
        .budi
        .put(app, &format!("/lms/courses/{course}/quiz"), json!({}))
        .await
        .assert_status(403);
    school
        .budi
        .delete(app, &format!("/lms/courses/{course}/quiz"))
        .await
        .assert_status(403);
    school
        .budi
        .post(
            app,
            &format!("/lms/enrollments/{own}/attempts"),
            json!({ "allowed": 3 }),
        )
        .await
        .assert_status(403);
    // Another person's quiz is as if there were none.
    school
        .citra
        .get(app, &format!("/lms/learning/{own}/quiz"))
        .await
        .assert_status(404);
    school
        .citra
        .post(app, &attempts(own), json!({}))
        .await
        .assert_status(404);
    posted(app, &school.citra, &submission(own, &second), json!({}))
        .await
        .assert_status(404);
}

#[laravel::test(app = create)]
async fn the_server_keeps_the_time_and_counts_the_attempts(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = storage::fake("local").unwrap();

    Box::pin(limits(&app, &platform)).await;
}

async fn limits(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    let settings = json!({ "pass_score": 50, "max_attempts": 2, "time_limit_minutes": 10, "draw": 2 });
    let (course, _) = examined(app, &school, "Api", settings).await;
    assign(app, &school, course, school.budi_id).await;
    let own = enrolment(app, &school.budi).await;

    school.budi.post(app, &attempts(own), json!({})).await.assert_redirect();
    assert!(said(app, &school.budi, "quiz").await.contains("materi"));
    studied(app, &school.budi, own).await;

    // Pressed twice at once, one attempt runs.
    let (first, again) = tokio::join!(
        school.budi.post(app, &attempts(own), json!({})),
        school.budi.post(app, &attempts(own), json!({}))
    );
    first.assert_redirect();
    again.assert_redirect();
    let page = sitting(app, &school.budi, own).await;
    assert_eq!(page["standing"]["used"], 1);
    let running = page["running"].clone();
    assert_eq!(running["remaining_seconds"], 600);
    assert_eq!(running["questions"].as_array().unwrap().len(), 2);

    // Answers after the time ran out are refused, and the attempt is spent.
    at(app, 611);
    send(app, &school.budi, own, &running, 2).await;
    assert!(said(app, &school.budi, "quiz").await.contains("habis"));
    let page = sitting(app, &school.budi, own).await;
    assert_eq!(page["running"], Value::Null);
    assert_eq!(
        (page["past"][0]["expired"].clone(), page["past"][0]["percent"].clone()),
        (json!(true), json!(0))
    );

    // Within the few seconds answers take to arrive they are taken; sent twice, one result.
    let second = start(app, &school.budi, own).await;
    assert_eq!(second["number"], 2);
    at(app, 611 + 605);
    let (one, two) = tokio::join!(
        posted(app, &school.budi, &submission(own, &second), answers(&second, 0)),
        posted(app, &school.budi, &submission(own, &second), answers(&second, 0))
    );
    one.assert_redirect();
    two.assert_redirect();
    send(app, &school.budi, own, &second, 2).await;
    let page = sitting(app, &school.budi, own).await;
    assert_eq!(page["past"].as_array().unwrap().len(), 2);
    assert_eq!(
        (page["past"][0]["percent"].clone(), page["past"][0]["passed"].clone()),
        (json!(0), json!(false)),
        "the first answers stand"
    );

    // No attempt left: refused, and L&D told once.
    school.budi.post(app, &attempts(own), json!({})).await.assert_redirect();
    assert!(said(app, &school.budi, "quiz").await.contains("sudah habis"));
    let told: Vec<String> = told_to("sub-sari")
        .await
        .into_iter()
        .map(|(title, _)| title)
        .filter(|title| title.contains("kehabisan"))
        .collect();
    assert_eq!(told.len(), 1, "{told:?}");

    // One more, however often the button is pressed.
    let grant = format!("/lms/enrollments/{own}/attempts");
    done(app, &school.hr, &grant, json!({ "allowed": 2 })).await;
    done(app, &school.hr, &grant, json!({ "allowed": 2 })).await;
    let row = enrollee(app, &school, course, "Budi Santoso").await;
    assert_eq!(
        (row["quiz"]["used"].clone(), row["quiz"]["allowed"].clone()),
        (json!(2), json!(3))
    );
    school
        .hr
        .post(app, &grant, json!({ "allowed": 3 }))
        .await
        .assert_redirect();
    assert!(said(app, &school.hr, "status").await.contains("Percobaan tambahan"));

    // Exactly the pass score passes: one of two is fifty percent.
    let third = start(app, &school.budi, own).await;
    send(app, &school.budi, own, &third, 1).await;
    let page = sitting(app, &school.budi, own).await;
    assert_eq!(
        (page["past"][0]["percent"].clone(), page["past"][0]["passed"].clone()),
        (json!(50), json!(true))
    );
    assert_eq!(page["completed_on"], "2026-12-14");
    school.budi.post(app, &attempts(own), json!({})).await.assert_redirect();
    assert!(said(app, &school.budi, "quiz").await.contains("lulusi"));
    assert_eq!(events("hrms.lms.course_completed.v1").await, 1);
    assert_eq!(events("hrms.lms.certificate_issued.v1").await, 1);
    let trail = audit_trails().await;
    for (action, times) in [
        ("lms.quiz_started", 3),
        ("lms.quiz_submitted", 2),
        ("lms.quiz_expired", 1),
        ("lms.attempt_granted", 1),
    ] {
        let found = trail.iter().filter(|one| one.action == action).count();
        assert_eq!(found, times, "{action}");
    }
}

pub(super) async fn enrollee(app: &Application, school: &School, course: u64, name: &str) -> Value {
    page(app, &school.hr, &format!("/lms/courses/{course}"), "enrollees")
        .await
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["name"] == name)
        .max_by_key(|row| row["round"].as_u64())
        .unwrap_or_else(|| panic!("{name} is not enrolled"))
        .clone()
}

#[laravel::test(app = create)]
async fn an_attempt_left_open_ends_with_the_daily_job(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    Box::pin(abandoned(&app, &platform)).await;
}

async fn abandoned(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    let settings = json!({ "pass_score": 50, "max_attempts": 1, "time_limit_minutes": 5 });
    let (course, _) = examined(app, &school, "Ditinggal", settings).await;
    assign(app, &school, course, school.budi_id).await;
    let own = enrolment(app, &school.budi).await;
    studied(app, &school.budi, own).await;
    start(app, &school.budi, own).await;

    app.command("lms:daily").await.assert_successful();
    assert_eq!(sitting(app, &school.budi, own).await["standing"]["used"], 1);
    at(app, 5 * 60 + 11);
    app.command("lms:daily").await.assert_successful();
    app.command("lms:daily").await.assert_successful();
    let trail = audit_trails().await;
    assert_eq!(trail.iter().filter(|one| one.action == "lms.quiz_expired").count(), 1);
    assert_eq!(about("sub-sari", "kehabisan").await, 1);
    let row = enrollee(app, &school, course, "Budi Santoso").await;
    assert_eq!(
        (row["quiz"]["exhausted"].clone(), row["completed_on"].clone()),
        (json!(true), Value::Null)
    );
}

#[laravel::test(app = create)]
async fn the_bank_changes_no_quiz_being_taken_or_taken(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = storage::fake("local").unwrap();

    Box::pin(snapshots(&app, &platform)).await;
}

async fn snapshots(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    let (course, ids) = examined(app, &school, "Versi", plain_quiz()).await;
    assign(app, &school, course, school.budi_id).await;
    let own = enrolment(app, &school.budi).await;
    studied(app, &school.budi, own).await;
    let running = start(app, &school.budi, own).await;

    // A published version's quiz is not rewritten.
    school
        .hr
        .put(
            app,
            &format!("/lms/courses/{course}/quiz"),
            json!({ "pass_score": 1, "max_attempts": 9, "question_ids": [ids[0]] }),
        )
        .await
        .assert_redirect();
    assert!(said(app, &school.hr, "status").await.contains("sudah terbit"));

    // The bank moves on: new words, another right answer, one archived.
    let changed = json!({
        "kind": "choice",
        "question": "Warna APAR kelas B?",
        "options": ["Keliru-baru", "Jawab-baru"],
        "correct": 1,
    });
    put(app, &school.hr, &format!("/lms/questions/{}", ids[0]), changed).await;
    let archival = format!("/lms/questions/{}/archival", ids[1]);
    put(app, &school.hr, &archival, json!({ "archived": true })).await;

    assert_eq!(sitting(app, &school.budi, own).await["running"], running);
    send(app, &school.budi, own, &running, 3).await;
    let page = sitting(app, &school.budi, own).await;
    assert_eq!(page["past"][0]["percent"], 100);
    // Someone assigned now still gets the version as it was published.
    assign(app, &school, course, school.citra_id).await;
    let hers = enrolment(app, &school.citra).await;
    studied(app, &school.citra, hers).await;
    let asked = start(app, &school.citra, hers).await;
    let words: Vec<&str> = asked["questions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["question"].as_str().unwrap())
        .collect();
    assert!(words.contains(&"Warna APAR kelas A?"), "{words:?}");
    assert!(words.contains(&"Nomor darurat?"), "{words:?}");

    // A new version takes the bank as it is, and refuses what was archived.
    done(app, &school.hr, &format!("/lms/courses/{course}/versions"), json!({})).await;
    let draft = editor(app, &school, course).await;
    assert_eq!(draft["draft_quiz"]["question_ids"], json!(ids));
    school
        .hr
        .post(app, &format!("/lms/courses/{course}/publication"), json!({}))
        .await
        .assert_redirect();
    assert!(said(app, &school.hr, "status").await.contains("diarsipkan"));
    put(app, &school.hr, &archival, json!({ "archived": false })).await;
    publish(app, &school, course).await;
    let published = editor(app, &school, course).await;
    let words: Vec<&str> = published["published_quiz"]["questions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["question"].as_str().unwrap())
        .collect();
    assert!(words.contains(&"Warna APAR kelas B?"), "{words:?}");
    // What was taken stays as it was taken.
    assert_eq!(sitting(app, &school.budi, own).await["past"][0]["percent"], 100);
}

#[laravel::test(app = create)]
async fn quiz_settings_that_cannot_be_kept_are_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    Box::pin(refusals(&app, &platform)).await;
}

async fn refusals(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    let course = course(app, &school, "Aturan").await;
    let ids = questions(app, &school).await;
    let path = format!("/lms/courses/{course}/quiz");
    for (body, field) in [
        (
            json!({ "pass_score": 0, "max_attempts": 1, "question_ids": ids }),
            "pass_score",
        ),
        (
            json!({ "pass_score": 101, "max_attempts": 1, "question_ids": ids }),
            "pass_score",
        ),
        (
            json!({ "pass_score": 70, "max_attempts": 0, "question_ids": ids }),
            "max_attempts",
        ),
        (
            json!({ "pass_score": 70, "max_attempts": 1, "time_limit_minutes": -5, "question_ids": ids }),
            "time_limit_minutes",
        ),
        (
            json!({ "pass_score": 70, "max_attempts": 1, "question_ids": [] }),
            "question_ids",
        ),
        (
            json!({ "pass_score": 70, "max_attempts": 1, "question_ids": [999] }),
            "question_ids",
        ),
        (
            json!({ "pass_score": 70, "max_attempts": 1, "draw": 4, "question_ids": ids }),
            "draw",
        ),
    ] {
        school.hr.put(app, &path, body).await.assert_redirect();
        said(app, &school.hr, field).await;
    }
    assert_eq!(editor(app, &school, course).await["draft_quiz"], Value::Null);

    for (body, field) in [
        (
            json!({ "kind": "choice", "question": "?", "options": ["a"], "correct": 0 }),
            "options",
        ),
        (
            json!({ "kind": "choice", "question": "?", "options": ["a", "b"], "correct": 2 }),
            "correct",
        ),
        (
            json!({ "kind": "choice", "question": "?", "options": ["a", "b"] }),
            "correct",
        ),
        (json!({ "kind": "esai", "question": "?", "correct": 0 }), "kind"),
    ] {
        school.hr.post(app, "/lms/question-bank", body).await.assert_redirect();
        said(app, &school.hr, field).await;
    }
    assert_eq!(bank(app, &school).await.len(), 3);

    let settings = format!("/lms/courses/{course}/settings");
    for (body, field) in [
        (json!({ "validity_months": 0 }), "validity_months"),
        (json!({ "validity_months": 121 }), "validity_months"),
        (json!({ "renew_days": 181 }), "renew_days"),
    ] {
        school.hr.put(app, &settings, body).await.assert_redirect();
        said(app, &school.hr, field).await;
    }
}

#[laravel::test(app = create)]
async fn a_certificate_is_its_owners_and_is_renewed_once(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = storage::fake("local").unwrap();

    Box::pin(certificates(&app, &platform)).await;
}

/// The certificates page's own list and what a search found.
async fn held(app: &Application, who: &Person, query: &str) -> (Vec<Value>, Value) {
    let path = format!("/lms/certificates{query}");
    let mine = page(app, who, &path, "certificates").await.as_array().unwrap().clone();

    (mine, page(app, who, &path, "found").await)
}

async fn certificates(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    let course = course(app, &school, "Sertifikasi").await;
    let only = chapter(app, &school, course, "Bab").await;
    written(app, &school, only, "Materi").await;
    put(
        app,
        &school.hr,
        &format!("/lms/courses/{course}/settings"),
        json!({ "certificate": true, "validity_months": 12, "renew_days": 30 }),
    )
    .await;
    publish(app, &school, course).await;
    assign(app, &school, course, school.budi_id).await;
    assign(app, &school, course, school.citra_id).await;
    let own = enrolment(app, &school.budi).await;
    assert_eq!(held(app, &school.budi, "").await.0.len(), 0);
    studied(app, &school.budi, own).await;
    let hers = enrolment(app, &school.citra).await;
    studied(app, &school.citra, hers).await;

    let (mine, _) = held(app, &school.budi, "").await;
    assert_eq!(mine.len(), 1);
    let certificate = mine[0].clone();
    let serial = certificate["serial"].as_str().unwrap().to_owned();
    assert_eq!(serial.len(), 19, "{serial}");
    assert!(
        serial
            .split('-')
            .all(|group| group.len() == 4 && group.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())),
        "{serial}"
    );
    assert_eq!(certificate["issued_on"], "2026-12-14");
    assert_eq!(certificate["expires_on"], "2027-12-14");

    // Its owner and L&D have it; to anyone else there is none.
    let file = format!("/lms/certificates/{}/file", certificate["id"]);
    for who in [&school.budi, &school.hr] {
        let answer = who.get(app, &file).await;
        answer.assert_ok().assert_download(&format!("sertifikat-{serial}.pdf"));
        assert_eq!(answer.header("cache-control"), Some("no-store"));
        let contents = answer.text();
        assert!(contents.starts_with("%PDF"));
        for text in [serial.as_str(), "Budi Santoso", "Sertifikasi", "14 Desember 2027"] {
            assert!(contents.contains(text), "{text}");
        }
    }
    school.citra.get(app, &file).await.assert_status(404);
    assert_ne!(held(app, &school.citra, "").await.0[0]["serial"], serial);
    let search = format!("?serial={}", serial.to_lowercase().replace('-', ""));
    assert_eq!(held(app, &school.hr, &search).await.1["employee_name"], "Budi Santoso");
    assert_eq!(held(app, &school.budi, &search).await.1["serial"], serial);
    assert_eq!(held(app, &school.citra, &search).await.1, Value::Null);
    assert_eq!(
        held(app, &school.hr, "?serial=ABCD-ABCD-ABCD-ABCD").await.1,
        Value::Null
    );

    let trail = audit_trails().await;
    let downloads = trail
        .iter()
        .filter(|one| one.action == "lms.certificate_downloaded")
        .count();
    assert_eq!(downloads, 2);
    for one in &trail {
        assert!(!format!("{:?}", one.meta).contains(&serial), "{}", one.action);
    }
    let told = |all: Vec<(String, bool)>, word: &str| all.into_iter().filter(|(title, _)| title.contains(word)).count();
    assert_eq!(told(told_to("sub-budi").await, "Sertifikat"), 1);

    // A day before the renewal window nothing happens; in it, the course is assigned again, once.
    // The certificate runs out on 14 December 2027, 365 days on.
    // Citra has left by then: she is not assigned again.
    leaves(school.citra_id).await;
    at(app, (365 - 31) * DAY);
    app.command("lms:daily").await.assert_successful();
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    assert_eq!(learning(app, &budi).await.len(), 1);
    at(app, (365 - 30) * DAY);
    app.command("lms:daily").await.assert_successful();
    app.command("lms:daily").await.assert_successful();
    at(app, (365 - 29) * DAY);
    app.command("lms:daily").await.assert_successful();
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let rows = learning(app, &budi).await;
    assert_eq!(rows.len(), 2);
    let again = rows.iter().find(|row| row["round"] == 2).expect("a second round");
    assert_eq!(again["renewal"], true);
    assert_eq!(again["due_on"], "2027-12-14");
    assert_eq!(told(told_to("sub-budi").await, "ditugaskan"), 2, "once for each round");

    let hr = Person::with(
        app,
        platform,
        "sub-sari",
        &[permission::LMS_MANAGE, permission::SELF_VIEW],
    )
    .await;
    let report = page(app, &hr, "/lms/reports", "report").await;
    let expiring = report["expiring"].as_array().unwrap();
    assert_eq!(expiring.len(), 1, "whoever left is not listed: {expiring:?}");
    assert_eq!(
        (
            expiring[0]["name"].clone(),
            expiring[0]["days"].clone(),
            expiring[0]["reassigned"].clone()
        ),
        (json!("Budi Santoso"), json!(29), json!(true))
    );
    assert_eq!(report["records"].as_array().unwrap().len(), 3);

    studied(app, &budi, again["id"].as_u64().unwrap()).await;
    let (mine, _) = held(app, &budi, "").await;
    assert_eq!(mine.len(), 2);
    assert_ne!(mine[0]["serial"], mine[1]["serial"]);
    at(app, 366 * DAY);
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let (mine, _) = held(app, &budi, "").await;
    let expired: Vec<&Value> = mine.iter().filter(|one| one["expired"] == true).collect();
    assert_eq!(expired.len(), 1);
    assert_eq!(expired[0]["serial"], serial);
}

#[laravel::test(app = create)]
async fn what_is_due_is_reminded_and_what_is_late_escalated_once(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    Box::pin(chasing(&app, &platform)).await;
}

async fn about(sub: &str, word: &str) -> usize {
    told_to(sub)
        .await
        .into_iter()
        .filter(|(title, _)| title.contains(word))
        .count()
}

async fn chasing(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    joins(platform, "sub-dewi", "Dewi");
    joins(platform, "sub-eko", "Eko");
    Person::with(app, platform, "sub-dewi", &SELF).await;
    Person::with(app, platform, "sub-eko", &SELF).await;
    let dewi = employee("E-4", "Dewi Gone", "2020-01-06", Some("sub-dewi")).await;
    let eko = employee("E-5", "Eko Suspended", "2020-01-06", Some("sub-eko")).await;
    joins(platform, "sub-fani", "Fani");
    Person::with(app, platform, "sub-fani", &SELF).await;
    let fani = employee("E-6", "Fani Incoming", "2020-01-06", Some("sub-fani")).await;
    // Citra is Budi's manager.
    reports_to(school.budi_id, school.citra_id).await;
    let course = course(app, &school, "Tenggat").await;
    let only = chapter(app, &school, course, "Bab").await;
    written(app, &school, only, "Materi").await;
    publish(app, &school, course).await;
    done(
        app,
        &school.hr,
        &format!("/lms/courses/{course}/enrollments"),
        json!({ "employee_ids": [school.budi_id, dewi, eko, fani], "due_on": "2026-12-19" }),
    )
    .await;
    leaves(dewi).await;
    suspends("sub-eko").await;
    in_tenant("maju-jaya", async || {
        update!(Employee::query().filter(Employee::id.eq(fani)) { status: EmployeeStatus::Incoming })
            .await
            .unwrap();
    })
    .await;
    let daily = async || {
        app.command("lms:daily").await.assert_successful();
        app.command("lms:daily").await.assert_successful();
    };

    daily().await;
    assert_eq!(about("sub-budi", "harus selesai").await, 0, "five days before");
    at(app, 2 * DAY);
    daily().await;
    at(app, 3 * DAY);
    daily().await;
    assert_eq!(about("sub-budi", "harus selesai").await, 1);
    assert_eq!(about("sub-budi", "lewat tenggat").await, 0);

    // The due date itself is not late; the day after is.
    at(app, 5 * DAY);
    daily().await;
    assert_eq!(about("sub-budi", "lewat tenggat").await, 0);
    at(app, 6 * DAY);
    daily().await;
    at(app, 7 * DAY);
    daily().await;
    assert_eq!(about("sub-budi", "lewat tenggat").await, 1);
    assert_eq!(about("sub-citra", "Budi Santoso belum menyelesaikan").await, 1);
    assert_eq!(about("sub-sari", "Budi Santoso belum menyelesaikan").await, 1);
    for sub in ["sub-dewi", "sub-eko", "sub-fani"] {
        assert_eq!(about(sub, "lewat tenggat").await, 0, "{sub}");
        assert_eq!(about(sub, "harus selesai").await, 0, "{sub}");
    }
    for name in ["Dewi Gone", "Eko Suspended", "Fani Incoming"] {
        assert_eq!(about("sub-sari", name).await, 0, "{name}");
        assert_eq!(about("sub-citra", name).await, 0, "{name}");
    }
    let trail = audit_trails().await;
    for (action, times) in [("lms.deadline_reminded", 1), ("lms.overdue_escalated", 1)] {
        let found = trail.iter().filter(|one| one.action == action).count();
        assert_eq!(found, times, "{action}");
    }
}

#[laravel::test(app = create)]
async fn reports_show_a_manager_their_team_and_export_safely(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = storage::fake("local").unwrap();

    Box::pin(reporting(&app, &platform)).await;
}

fn names(rows: &Value) -> Vec<&str> {
    rows.as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap())
        .collect()
}

async fn reporting(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    let formula = employee("E-4", "=HYPERLINK(\"x\")", "2020-01-06", None).await;
    let other = employee("E-5", "Gita Lain", "2020-01-06", None).await;
    reports_to(school.budi_id, school.citra_id).await;
    reports_to(formula, school.citra_id).await;
    let (course, _) = examined(app, &school, "@Laporan", plain_quiz()).await;
    for person in [school.budi_id, formula, other] {
        assign(app, &school, course, person).await;
    }
    let own = enrolment(app, &school.budi).await;
    studied(app, &school.budi, own).await;
    let running = start(app, &school.budi, own).await;
    send(app, &school.budi, own, &running, 3).await;

    // The company, to whoever keeps learning.
    let all = page(app, &school.hr, "/lms/reports", "report").await;
    assert_eq!(page(app, &school.hr, "/lms/reports", "company").await, true);
    assert_eq!(
        names(&all["people"]),
        ["=HYPERLINK(\"x\")", "Budi Santoso", "Gita Lain"]
    );
    assert_eq!(
        (
            all["courses"][0]["assigned"].clone(),
            all["courses"][0]["completed"].clone()
        ),
        (json!(3), json!(1))
    );
    assert_eq!(
        (
            all["quizzes"][0]["takers"].clone(),
            all["quizzes"][0]["average"].clone()
        ),
        (json!(1), json!(100))
    );
    let serial = all["records"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|row| row["serial"].as_str())
        .expect("the company sees serials")
        .to_owned();

    // A manager sees those who answer to them, and no serial number.
    let team = page(app, &school.citra, "/lms/reports", "report").await;
    assert_eq!(page(app, &school.citra, "/lms/reports", "company").await, false);
    assert_eq!(names(&team["people"]), ["=HYPERLINK(\"x\")", "Budi Santoso"]);
    assert_eq!(names(&team["records"]), ["=HYPERLINK(\"x\")", "Budi Santoso"]);
    assert_eq!(team["courses"][0]["assigned"], 2);
    assert!(!team.to_string().contains(&serial));
    for section in ["courses", "quizzes", "people", "departments", "records", "certificates"] {
        let path = format!("/lms/reports/{section}");
        let answer = school.citra.get(app, &path).await;
        answer
            .assert_ok()
            .assert_download(&format!("pembelajaran-{section}.csv"));
        assert_eq!(answer.header("cache-control"), Some("no-store"));
        let csv = answer.text();
        assert!(!csv.contains("Gita"), "{section}: {csv}");
        assert!(!csv.contains(&serial), "{section}: {csv}");
    }
    let csv = school.citra.get(app, "/lms/reports/people").await.text();
    assert!(csv.contains("\"'=HYPERLINK(\"\"x\"\")\""), "{csv}");
    let csv = school.hr.get(app, "/lms/reports/courses").await.text();
    assert!(csv.contains("'@Laporan"), "{csv}");
    let csv = school.hr.get(app, "/lms/reports/records").await.text();
    assert!(csv.contains(&serial) && csv.contains("Gita"), "{csv}");
    school.hr.get(app, "/lms/reports/nilai").await.assert_status(404);

    let trail = audit_trails().await;
    let exported: Vec<String> = trail
        .iter()
        .filter(|one| one.action == "lms.report_exported")
        .map(|one| one.meta["scope"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(exported.iter().filter(|scope| *scope == "team").count(), 7);
    assert_eq!(exported.iter().filter(|scope| *scope == "company").count(), 2);

    // Without a team there is nothing to see or to download.
    joins(platform, "sub-fajar", "Fajar");
    let fajar = Person::with(app, platform, "sub-fajar", &[permission::SELF_VIEW]).await;
    employee("E-6", "Fajar Sendiri", "2020-01-06", Some("sub-fajar")).await;
    assert_eq!(page(app, &fajar, "/lms/reports", "has_audience").await, false);
    assert_eq!(page(app, &fajar, "/lms/reports", "report").await["people"], json!([]));
    fajar.get(app, "/lms/reports/people").await.assert_status(404);
}

/// A course saved before the limit on how far ahead it is renewed: a month's certificate, renewed
/// thirty days ahead.
#[laravel::test(app = create)]
async fn a_short_certificate_is_not_renewed_the_day_after_it_is_earned(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    Box::pin(short_certificate(&app, &platform)).await;
}

async fn short_certificate(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    let course = course(app, &school, "Sebulan").await;
    let only = chapter(app, &school, course, "Bab").await;
    written(app, &school, only, "Materi").await;
    publish(app, &school, course).await;
    let tenant = tenant().await;
    in_tenant("maju-jaya", async || {
        let settings = CourseSettings {
            mandatory: false,
            due_days: None,
            certificate: true,
            validity_months: Some(1),
            renew_days: 30,
        };
        let scope = TenantScope::of(&tenant);
        ports().courses().set_settings(scope, course, settings).await.unwrap();
    })
    .await;
    assign(app, &school, course, school.budi_id).await;
    let own = enrolment(app, &school.budi).await;
    studied(app, &school.budi, own).await;

    // It runs out on 14 January, 31 days on; the next round comes no earlier than half way.
    for day in [1, 15] {
        at(app, day * DAY);
        app.command("lms:daily").await.assert_successful();
        let budi = Person::with(app, platform, "sub-budi", &SELF).await;
        assert_eq!(learning(app, &budi).await.len(), 1, "day {day}");
    }
    at(app, 16 * DAY);
    app.command("lms:daily").await.assert_successful();
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    assert_eq!(learning(app, &budi).await.len(), 2);
}

/// Sent as L&D took the course back: the attempt closed as passed, and nothing completed it.
#[laravel::test(app = create)]
async fn a_course_assigned_again_with_everything_done_is_completed(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = storage::fake("local").unwrap();

    Box::pin(done_while_away(&app, &platform)).await;
}

async fn done_while_away(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    let (course, _) = examined(app, &school, "Tertinggal", plain_quiz()).await;
    assign(app, &school, course, school.budi_id).await;
    let own = enrolment(app, &school.budi).await;
    studied(app, &school.budi, own).await;
    let running = start(app, &school.budi, own).await;
    let taken_back = format!("/lms/enrollments/{own}");
    school.hr.delete(app, &taken_back).await.assert_redirect();
    assert!(learning(app, &school.budi).await.is_empty());
    let tenant = tenant().await;
    in_tenant("maju-jaya", async || {
        let closing = Closing {
            status: AttemptStatus::Submitted,
            at: laravel::now().timestamp(),
            answers: Vec::new(),
            correct: 3,
            passed: true,
        };
        let id = running["id"].as_u64().unwrap();
        let ports = ports();
        assert!(
            ports
                .quizzes()
                .close_attempt(TenantScope::of(&tenant), id, &closing)
                .await
                .unwrap()
        );
    })
    .await;

    assign(app, &school, course, school.budi_id).await;

    let rows = learning(app, &school.budi).await;
    assert_eq!(rows[0]["status"], "done", "{rows:?}");
    assert_eq!(rows[0]["completed_on"], "2026-12-14");
    let (mine, _) = held(app, &school.budi, "").await;
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0]["score"], 100);
    let told = |word: &'static str| async move {
        told_to("sub-budi")
            .await
            .into_iter()
            .filter(|(title, _)| title.contains(word))
            .count()
    };
    assert_eq!(told("ditugaskan").await, 1, "nothing is left to ask for");
    assert_eq!(told("Sertifikat").await, 1);
}

/// The record of an assignment is evidence: whoever has gone is not late, and has not started what
/// they never opened.
#[laravel::test(app = create)]
async fn whoever_left_without_opening_a_course_did_not_start_it(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    Box::pin(never_opened(&app, &platform)).await;
}

async fn never_opened(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    let course = course(app, &school, "Bukti").await;
    let only = chapter(app, &school, course, "Bab").await;
    written(app, &school, only, "Materi").await;
    publish(app, &school, course).await;
    done(
        app,
        &school.hr,
        &format!("/lms/courses/{course}/enrollments"),
        json!({ "employee_ids": [school.budi_id, school.citra_id], "due_on": "2026-12-15" }),
    )
    .await;
    // Citra opened the lesson; Budi never did.
    let own = enrolment(app, &school.citra).await;
    let player = page(app, &school.citra, &format!("/lms/learning/{own}"), "enrollment").await;
    let beat = format!("/lms/learning/{own}/lessons/{}/heartbeats", player["lesson"]["id"]);
    school.citra.post(app, &beat, json!({})).await.assert_ok();
    leaves(school.budi_id).await;
    leaves(school.citra_id).await;
    at(app, 7 * DAY);
    let hr = Person::with(
        app,
        platform,
        "sub-sari",
        &[permission::LMS_MANAGE, permission::SELF_VIEW],
    )
    .await;

    let statuses = |rows: &Value| {
        rows.as_array()
            .unwrap()
            .iter()
            .map(|row| (row["name"].clone(), row["status"].clone()))
            .collect::<Vec<_>>()
    };
    let expected = [
        (json!("Budi Santoso"), json!("not_started")),
        (json!("Citra Ayu"), json!("in_progress")),
    ];
    let report = page(app, &hr, "/lms/reports", "report").await;
    assert_eq!(statuses(&report["records"]), expected);
    let csv = hr.get(app, "/lms/reports/records").await.text();
    assert!(
        csv.lines()
            .any(|line| line.contains("Budi") && line.contains("Belum mulai")),
        "{csv}"
    );
    let mut enrollees = statuses(&page(app, &hr, &format!("/lms/courses/{course}"), "enrollees").await);
    enrollees.sort_by_key(|row| row.0.to_string());
    assert_eq!(enrollees, expected);

    // Nor is anyone late who has not started working.
    in_tenant("maju-jaya", async || {
        update!(Employee::query().filter(Employee::id.eq(school.budi_id)) { status: EmployeeStatus::Incoming })
            .await
            .unwrap();
    })
    .await;
    let mut enrollees = statuses(&page(app, &hr, &format!("/lms/courses/{course}"), "enrollees").await);
    enrollees.sort_by_key(|row| row.0.to_string());
    assert_eq!(enrollees, expected);
}
