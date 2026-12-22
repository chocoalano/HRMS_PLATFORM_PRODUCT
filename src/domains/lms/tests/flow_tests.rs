//! Learning over HTTP: L&D writes and publishes a course, a person studies it, and everyone who
//! may not.

use std::io::{Cursor, Write as _};

use laravel::http::client::Attachment;
use laravel::storage;
use laravel::stream::TryStreamExt;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::shared::auth::access::permission;
use crate::shared::events::OutboxEvent;
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins};
use crate::testing::fixtures::{create, in_tenant, platform, tenant_id};

const HR: [&str; 2] = [permission::LMS_MANAGE, permission::SELF_VIEW];

/// Monday 14 December 2026, 09:00 in Jakarta.
const START: i64 = 1_797_213_600;

const MEGABYTE: usize = 1024 * 1024;

/// An MP4 header followed by bytes that can be told apart.
fn mp4() -> Vec<u8> {
    let mut bytes = b"\x00\x00\x00\x18ftypmp42\x00\x00\x00\x00isommp42".to_vec();
    bytes.extend_from_slice(b"0123456789ABCDEFGHIJ");

    bytes
}

fn pdf(size: usize) -> Vec<u8> {
    let mut bytes = b"%PDF-1.4\n%%EOF\n".to_vec();
    bytes.resize(size.max(bytes.len()), b' ');

    bytes
}

fn zipped(entry: &str, contents: &[u8]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    writer.start_file(entry, SimpleFileOptions::default()).unwrap();
    writer.write_all(contents).unwrap();

    writer.finish().unwrap().into_inner()
}

/// Sari keeps learning; Budi and Citra learn.
pub(super) struct School {
    pub(super) hr: Person,
    pub(super) budi: Person,
    pub(super) citra: Person,
    pub(super) budi_id: u64,
    pub(super) citra_id: u64,
}

pub(super) fn at(app: &Application, seconds: i64) {
    app.travel_to(Timestamp::from_second(START + seconds).unwrap());
}

pub(super) async fn school(app: &Application, platform: &FakePlatform) -> School {
    at(app, 0);
    joins(platform, "sub-citra", "Citra Ayu");
    let hr = Person::with(app, platform, "sub-sari", &HR).await;
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let citra = Person::with(app, platform, "sub-citra", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let citra_id = employee("E-3", "Citra Ayu", "2023-07-03", Some("sub-citra")).await;

    School {
        hr,
        budi,
        citra,
        budi_id,
        citra_id,
    }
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
pub(super) async fn said(app: &Application, who: &Person, field: &str) -> String {
    let answer = who.get(app, "/lms/my-learning").await;
    let errors = answer.assert_inertia().prop("errors").cloned().unwrap_or_default();

    errors[field]
        .as_str()
        .unwrap_or_else(|| panic!("no error on {field}: {errors}"))
        .to_owned()
}

pub(super) async fn done(app: &Application, who: &Person, path: &str, body: Value) {
    who.post(app, path, body).await.assert_redirect();
    let answer = who.get(app, "/lms/my-learning").await;
    let errors = answer.assert_inertia().prop("errors").cloned().unwrap_or_default();
    assert!(
        errors.as_object().is_none_or(serde_json::Map::is_empty),
        "{path}: {errors}"
    );
}

pub(super) async fn editor(app: &Application, school: &School, course: u64) -> Value {
    page(app, &school.hr, &format!("/lms/courses/{course}"), "course").await
}

pub(super) async fn course(app: &Application, school: &School, title: &str) -> u64 {
    done(
        app,
        &school.hr,
        "/lms/courses",
        json!({ "title": title, "description": "Untuk semua", "mandatory": false }),
    )
    .await;

    page(app, &school.hr, "/lms/courses", "courses").await[0]["id"]
        .as_u64()
        .expect("the course")
}

/// A new last chapter of the draft.
pub(super) async fn chapter(app: &Application, school: &School, course: u64, title: &str) -> u64 {
    done(
        app,
        &school.hr,
        &format!("/lms/courses/{course}/chapters"),
        json!({ "title": title }),
    )
    .await;
    let draft = editor(app, school, course).await["draft"].clone();

    draft["chapters"].as_array().unwrap().last().unwrap()["id"]
        .as_u64()
        .expect("the chapter")
}

fn upload(app: &Application, school: &School, chapter: u64, kind: &str, name: &str, bytes: Vec<u8>) -> TestRequest {
    school.hr.upload(
        app,
        &format!("/lms/chapters/{chapter}/lessons"),
        json!({ "kind": kind, "title": name }),
        "file",
        Attachment::from_data(bytes, name.to_owned()),
    )
}

pub(super) async fn written(app: &Application, school: &School, chapter: u64, title: &str) {
    done(
        app,
        &school.hr,
        &format!("/lms/chapters/{chapter}/lessons"),
        json!({ "kind": "text", "title": title, "body": "Isi materi." }),
    )
    .await;
}

pub(super) fn lessons(version: &Value) -> Vec<Value> {
    version["chapters"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|chapter| chapter["lessons"].as_array().unwrap().clone())
        .collect()
}

fn titles(version: &Value) -> Vec<String> {
    lessons(version)
        .iter()
        .map(|lesson| lesson["title"].as_str().unwrap().to_owned())
        .collect()
}

pub(super) fn id_of(version: &Value, title: &str) -> u64 {
    lessons(version)
        .iter()
        .find(|lesson| lesson["title"] == title)
        .unwrap_or_else(|| panic!("no lesson {title}: {version}"))["id"]
        .as_u64()
        .unwrap()
}

pub(super) async fn publish(app: &Application, school: &School, course: u64) {
    done(
        app,
        &school.hr,
        &format!("/lms/courses/{course}/publication"),
        json!({}),
    )
    .await;
}

pub(super) async fn assign(app: &Application, school: &School, course: u64, employee: u64) {
    done(
        app,
        &school.hr,
        &format!("/lms/courses/{course}/enrollments"),
        json!({ "employee_ids": [employee] }),
    )
    .await;
}

pub(super) async fn learning(app: &Application, who: &Person) -> Vec<Value> {
    who.list(app, "/lms/my-learning", "courses").await
}

async fn kept_files() -> usize {
    let files: Vec<String> = storage::disk("local")
        .unwrap()
        .all_files("tenants")
        .try_collect()
        .await
        .unwrap();

    files.len()
}

pub(super) async fn events(name: &str) -> usize {
    let name = name.to_owned();
    in_tenant("maju-jaya", async || {
        OutboxEvent::query()
            .filter(OutboxEvent::name.eq(name))
            .get()
            .await
            .unwrap()
            .len()
    })
    .await
}

#[laravel::test(app = create)]
async fn a_course_is_written_with_every_kind_of_lesson_and_published(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = storage::fake("local").unwrap();

    // Boxed: a debug build's test thread has no room for one future holding all of a flow.
    Box::pin(authoring(&app, &platform)).await;
}

async fn authoring(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    let fields = json!({ "title": "K3 Dasar", "mandatory": true, "due_days": 14, "client_key": "form-1" });
    done(app, &school.hr, "/lms/courses", fields.clone()).await;
    done(app, &school.hr, "/lms/courses", fields).await;
    let courses = page(app, &school.hr, "/lms/courses", "courses").await;
    assert_eq!(
        courses.as_array().unwrap().len(),
        1,
        "the same form twice makes one course"
    );
    let course = courses[0]["id"].as_u64().unwrap();
    assert_eq!(courses[0]["due_days"], 14);
    assert_eq!(courses[0]["published"], false);

    // A mandatory course has a due date.
    school
        .hr
        .post(app, "/lms/courses", json!({ "title": "Wajib", "mandatory": true }))
        .await
        .assert_redirect();
    assert!(said(app, &school.hr, "due_days").await.contains("tenggat"));

    let publication = format!("/lms/courses/{course}/publication");
    school.hr.post(app, &publication, json!({})).await.assert_redirect();
    assert!(
        said(app, &school.hr, "status")
            .await
            .contains("sekurangnya satu materi")
    );

    let first = chapter(app, &school, course, "Pengantar").await;
    let second = chapter(app, &school, course, "Lanjutan").await;
    upload(app, &school, first, "video", "Video K3", mp4())
        .await
        .assert_redirect();
    // What it is comes from the contents: the name said a web page, and it is kept as a PDF.
    upload(app, &school, first, "pdf", "Kebijakan.html", pdf(100))
        .await
        .assert_redirect();
    upload(
        app,
        &school,
        first,
        "presentation",
        "Paparan.pptx",
        zipped("ppt/presentation.xml", b"<p/>"),
    )
    .await
    .assert_redirect();
    upload(
        app,
        &school,
        first,
        "presentation",
        "Paparan.odp",
        zipped("mimetype", b"application/vnd.oasis.opendocument.presentation"),
    )
    .await
    .assert_redirect();
    let lessons_of = format!("/lms/chapters/{first}/lessons");
    done(
        app,
        &school.hr,
        &lessons_of,
        json!({ "kind": "link", "title": "Peraturan", "url": "https://example.com/aturan" }),
    )
    .await;
    done(
        app,
        &school.hr,
        &lessons_of,
        json!({ "kind": "text", "title": "Ringkasan", "body": "<script>alert(1)</script>" }),
    )
    .await;
    assert_eq!(kept_files().await, 4);

    // An empty chapter is not published.
    school.hr.post(app, &publication, json!({})).await.assert_redirect();
    assert!(said(app, &school.hr, "status").await.contains("tanpa materi"));

    for address in ["javascript:alert(1)", "data:text/html,x", "ftp://example.com"] {
        school
            .hr
            .post(
                app,
                &lessons_of,
                json!({ "kind": "link", "title": "x", "url": address }),
            )
            .await
            .assert_redirect();
        assert!(said(app, &school.hr, "url").await.contains("http://"), "{address}");
    }
    for (kind, name, bytes) in [
        ("video", "palsu.mp4", b"<html>".to_vec()),
        ("video", "palsu.mp4", pdf(100)),
        ("pdf", "palsu.pdf", b"<html><script>alert(1)</script>".to_vec()),
        ("presentation", "arsip.pptx", zipped("isi.txt", b"x")),
    ] {
        upload(app, &school, first, kind, name, bytes).await.assert_redirect();
        assert!(
            said(app, &school.hr, "file").await.contains("tidak cocok"),
            "{kind} {name}"
        );
    }
    school
        .hr
        .post(app, &lessons_of, json!({ "kind": "video", "title": "x" }))
        .await
        .assert_redirect();
    assert!(said(app, &school.hr, "file").await.contains("Pilih berkas"));
    upload(app, &school, first, "pdf", "besar.pdf", pdf(25 * MEGABYTE + 1))
        .await
        .assert_redirect();
    assert!(said(app, &school.hr, "file").await.contains("melebihi batas"));
    assert_eq!(kept_files().await, 4, "nothing refused is kept");

    // Over the framework's 16 MB for an upload: this route allows more.
    upload(app, &school, second, "pdf", "Manual.pdf", pdf(17 * MEGABYTE))
        .await
        .assert_redirect();
    let draft = editor(app, &school, course).await["draft"].clone();
    assert_eq!(
        titles(&draft),
        [
            "Video K3",
            "Kebijakan.html",
            "Paparan.pptx",
            "Paparan.odp",
            "Peraturan",
            "Ringkasan",
            "Manual.pdf"
        ]
    );
    assert_eq!(draft["chapters"][0]["lessons"][1]["file"]["name"], "Kebijakan.pdf");
    assert!(
        !draft.to_string().contains("tenants/"),
        "where a file is kept is not told: {draft}"
    );

    let summary = id_of(&draft, "Ringkasan");
    school
        .hr
        .put(app, &format!("/lms/lessons/{summary}/position"), json!({ "up": true }))
        .await
        .assert_redirect();
    school
        .hr
        .put(app, &format!("/lms/chapters/{second}/position"), json!({ "up": true }))
        .await
        .assert_redirect();
    let draft = editor(app, &school, course).await["draft"].clone();
    assert_eq!(draft["chapters"][0]["title"], "Lanjutan");
    assert_eq!(titles(&draft)[5..], ["Ringkasan", "Peraturan"]);

    publish(app, &school, course).await;
    let published = editor(app, &school, course).await;
    assert_eq!(published["published_number"], 1);
    assert!(published["draft"].is_null());
    assert_eq!(events("hrms.lms.course_published.v1").await, 1);

    // The published version is frozen.
    let video = id_of(&published["published"], "Video K3");
    let frozen = [
        school
            .hr
            .put(app, &format!("/lms/chapters/{first}"), json!({ "title": "Baru" })),
        school.hr.delete(app, &format!("/lms/chapters/{first}")),
        school
            .hr
            .put(app, &format!("/lms/chapters/{first}/position"), json!({ "up": false })),
        school
            .hr
            .post(app, &lessons_of, json!({ "kind": "text", "title": "x", "body": "x" })),
        school
            .hr
            .put(app, &format!("/lms/lessons/{video}"), json!({ "title": "Baru" })),
        school.hr.delete(app, &format!("/lms/lessons/{video}")),
        school
            .hr
            .put(app, &format!("/lms/lessons/{video}/position"), json!({ "up": false })),
        school.hr.upload(
            app,
            &format!("/lms/lessons/{video}/file"),
            json!({}),
            "file",
            Attachment::from_data(mp4(), "baru.mp4"),
        ),
    ];
    for request in frozen {
        request.await.assert_redirect();
        assert!(said(app, &school.hr, "status").await.contains("sudah terbit"));
    }
    let after = editor(app, &school, course).await["published"].clone();
    assert_eq!(after, published["published"]);
    assert_eq!(kept_files().await, 5);

    // Published once, the course is archived rather than removed.
    school
        .hr
        .delete(app, &format!("/lms/courses/{course}"))
        .await
        .assert_redirect();
    assert!(said(app, &school.hr, "status").await.contains("Arsipkan"));

    // A course never published goes with its files.
    let other = self::course(app, &school, "Coba").await;
    let only = chapter(app, &school, other, "Satu").await;
    upload(app, &school, only, "video", "Coba.mp4", mp4())
        .await
        .assert_redirect();
    assert_eq!(kept_files().await, 6);
    school
        .hr
        .delete(app, &format!("/lms/courses/{other}"))
        .await
        .assert_redirect();
    assert_eq!(kept_files().await, 5);
}

#[laravel::test(app = create)]
async fn a_person_keeps_their_version_and_only_they_and_lnd_get_its_files(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = storage::fake("local").unwrap();

    Box::pin(versions_and_files(&app, &platform)).await;
}

async fn versions_and_files(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    let course = course(app, &school, "Orientasi").await;
    let first = chapter(app, &school, course, "Bab 1").await;
    upload(app, &school, first, "video", "Sambutan", mp4())
        .await
        .assert_redirect();
    upload(app, &school, first, "pdf", "Buku Saku", pdf(100))
        .await
        .assert_redirect();
    publish(app, &school, course).await;
    assign(app, &school, course, school.budi_id).await;

    let mine = learning(app, &school.budi).await;
    assert_eq!(mine[0]["version"], 1);
    assert_eq!(mine[0]["total"], 2);
    assert_eq!(mine[0]["status"], "not_started");
    let enrollment = mine[0]["id"].as_u64().unwrap();
    let player = format!("/lms/learning/{enrollment}");
    let version = editor(app, &school, course).await["published"].clone();
    let (video, book) = (id_of(&version, "Sambutan"), id_of(&version, "Buku Saku"));
    let video_file = format!("/lms/lessons/{video}/file");
    let book_file = format!("/lms/lessons/{book}/file");

    let whole = school.budi.get(app, &video_file).await;
    whole.assert_ok();
    whole.assert_header("content-type", "video/mp4");
    whole.assert_header("x-content-type-options", "nosniff");
    whole.assert_header("accept-ranges", "bytes");
    whole.assert_header_contains("content-security-policy", "sandbox");
    whole.assert_header_contains("content-security-policy", "default-src 'none'");
    whole.assert_header_contains("content-disposition", "inline");
    whole.assert_header_contains("cache-control", "private");
    // Seeking asks for a part.
    let part = school.budi.get(app, &video_file).header("range", "bytes=8-11").await;
    part.assert_status(206);
    part.assert_header("content-range", "bytes 8-11/44");
    assert_eq!(part.text(), "mp42");
    let rest = school.budi.get(app, &video_file).header("range", "bytes=40-").await;
    rest.assert_status(206);
    assert_eq!(rest.text(), "GHIJ");
    school
        .budi
        .get(app, &video_file)
        .header("range", "bytes=999-")
        .await
        .assert_status(416);

    let download = school.budi.get(app, &book_file).await;
    download.assert_ok();
    download.assert_header("content-type", "application/pdf");
    download.assert_header("x-content-type-options", "nosniff");
    download.assert_header_contains("content-disposition", "attachment");
    download.assert_header_contains("content-disposition", "Buku Saku.pdf");

    // Not enrolled: the lesson does not exist for them, and neither does anyone else's enrolment.
    school.citra.get(app, &video_file).await.assert_status(404);
    school.citra.get(app, &player).await.assert_status(404);
    school
        .budi
        .get(app, "/lms/lessons/999999/file")
        .await
        .assert_status(404);
    app.get(&video_file).await.assert_redirect();
    school.hr.get(app, &video_file).await.assert_ok();

    // A new version: the video goes, a text comes.
    done(app, &school.hr, &format!("/lms/courses/{course}/versions"), json!({})).await;
    school
        .hr
        .post(app, &format!("/lms/courses/{course}/versions"), json!({}))
        .await
        .assert_redirect();
    assert!(said(app, &school.hr, "status").await.contains("Sudah ada draf"));
    let both = editor(app, &school, course).await;
    assert_eq!(both["draft"]["number"], 2);
    assert_eq!(titles(&both["draft"]), ["Sambutan", "Buku Saku"]);
    let copy = id_of(&both["draft"], "Sambutan");
    assert_ne!(copy, video);
    // A draft is nobody's to study.
    school
        .budi
        .get(app, &format!("/lms/lessons/{copy}/file"))
        .await
        .assert_status(404);
    school
        .hr
        .delete(app, &format!("/lms/lessons/{copy}"))
        .await
        .assert_redirect();
    let new_chapter = both["draft"]["chapters"][0]["id"].as_u64().unwrap();
    written(app, &school, new_chapter, "Pesan baru").await;
    publish(app, &school, course).await;
    assign(app, &school, course, school.citra_id).await;

    let player_page = page(app, &school.budi, &player, "enrollment").await;
    assert_eq!(player_page["chapters"][0]["lessons"].as_array().unwrap().len(), 2);
    assert_eq!(player_page["lesson"]["id"], video);
    school.budi.get(app, &video_file).await.assert_ok();
    assert_eq!(learning(app, &school.budi).await[0]["version"], 1);
    assert_eq!(learning(app, &school.citra).await[0]["version"], 2);
    school.citra.get(app, &video_file).await.assert_status(404);
}

#[laravel::test(app = create)]
async fn study_time_follows_the_servers_clock_and_a_course_is_done_once(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    Box::pin(studying(&app, &platform)).await;
}

async fn studying(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    let mut courses = Vec::new();
    for title in ["Etika", "Keamanan"] {
        let course = course(app, &school, title).await;
        let only = chapter(app, &school, course, "Bab").await;
        written(app, &school, only, "Satu").await;
        written(app, &school, only, "Dua").await;
        publish(app, &school, course).await;
        assign(app, &school, course, school.budi_id).await;
        courses.push(editor(app, &school, course).await["published"].clone());
    }
    let mine = learning(app, &school.budi).await;
    let enrollment = |title: &str| {
        mine.iter().find(|one| one["title"] == title).unwrap()["id"]
            .as_u64()
            .unwrap()
    };
    let (ethics, safety) = (enrollment("Etika"), enrollment("Keamanan"));
    let (one, two) = (id_of(&courses[0], "Satu"), id_of(&courses[0], "Dua"));
    let elsewhere = id_of(&courses[1], "Satu");
    let beat = |enrollment: u64, lesson: u64| format!("/lms/learning/{enrollment}/lessons/{lesson}/heartbeats");
    let finish = |enrollment: u64, lesson: u64| format!("/lms/learning/{enrollment}/lessons/{lesson}/completion");

    let seconds = async |path: String, body: Value| {
        let answer = school.budi.post(app, &path, body).await;
        answer.assert_ok();
        answer.json()["seconds"].as_u64().unwrap()
    };
    at(app, 0);
    assert_eq!(seconds(beat(ethics, one), json!({})).await, 0);
    at(app, 30);
    assert_eq!(seconds(beat(ethics, one), json!({})).await, 30);
    // Sending faster counts no more time.
    at(app, 31);
    assert_eq!(seconds(beat(ethics, one), json!({ "seconds": 99_999 })).await, 31);
    assert_eq!(seconds(beat(ethics, one), json!({ "seconds": 99_999 })).await, 31);
    // Left open and forgotten.
    at(app, 700);
    assert_eq!(seconds(beat(ethics, one), json!({})).await, 31);
    at(app, 760);
    assert_eq!(seconds(beat(ethics, one), json!({})).await, 76);
    // Two courses at once share the one clock.
    at(app, 790);
    assert_eq!(seconds(beat(safety, elsewhere), json!({})).await, 30);
    assert_eq!(seconds(beat(ethics, one), json!({})).await, 76);

    school
        .budi
        .post(app, &beat(ethics, elsewhere), json!({}))
        .await
        .assert_status(404);
    school
        .citra
        .post(app, &beat(ethics, one), json!({}))
        .await
        .assert_status(404);
    school
        .citra
        .post(app, &finish(ethics, one), json!({}))
        .await
        .assert_status(404);

    school
        .budi
        .post(app, &finish(ethics, two), json!({}))
        .await
        .assert_redirect();
    assert!(said(app, &school.budi, "lesson").await.contains("Buka materinya"));
    done(app, &school.budi, &finish(ethics, one), json!({})).await;
    let half = learning(app, &school.budi).await;
    let half = half.iter().find(|row| row["id"] == ethics).unwrap();
    assert_eq!(
        (half["done"].clone(), half["status"].clone()),
        (json!(1), json!("in_progress"))
    );
    // The player opens what is still to be done.
    let opened = page(app, &school.budi, &format!("/lms/learning/{ethics}"), "enrollment").await;
    assert_eq!(opened["lesson"]["id"], two);
    let chosen = page(
        app,
        &school.budi,
        &format!("/lms/learning/{ethics}?lesson={one}"),
        "enrollment",
    )
    .await;
    assert_eq!(chosen["lesson"]["id"], one);
    assert_eq!(chosen["lesson"]["done"], true);
    assert_eq!(chosen["lesson"]["seconds"], 76);

    seconds(beat(ethics, two), json!({})).await;
    done(app, &school.budi, &finish(ethics, two), json!({})).await;
    done(app, &school.budi, &finish(ethics, two), json!({})).await;
    let after = learning(app, &school.budi).await;
    let finished = after.iter().find(|row| row["id"] == ethics).unwrap();
    assert_eq!(finished["status"], "done");
    assert_eq!(finished["completed_on"], "2026-12-14");
    assert_eq!(events("hrms.lms.course_completed.v1").await, 1);

    let course = page(app, &school.hr, "/lms/courses", "courses").await;
    let course = course
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["title"] == "Etika")
        .unwrap();
    assert_eq!(
        (course["enrolled"].clone(), course["completed"].clone()),
        (json!(1), json!(1))
    );
    let path = format!("/lms/courses/{}", course["id"]);
    let row = page(app, &school.hr, &path, "enrollees").await[0].clone();
    assert_eq!(row["status"], "done");
    assert_eq!(row["done"], 2);
    assert!(row["seconds"].as_u64().unwrap() >= 76);
    // What is finished is not taken back.
    school
        .hr
        .delete(app, &format!("/lms/enrollments/{ethics}"))
        .await
        .assert_redirect();
    assert!(said(app, &school.hr, "status").await.contains("sudah selesai"));
    school
        .hr
        .delete(app, &format!("/lms/enrollments/{safety}"))
        .await
        .assert_redirect();
    school
        .budi
        .get(app, &format!("/lms/learning/{safety}"))
        .await
        .assert_status(404);
    school
        .budi
        .post(app, &beat(safety, elsewhere), json!({}))
        .await
        .assert_status(404);
}

#[laravel::test(app = create)]
async fn only_lnd_keeps_courses_and_only_ones_own_learning_is_seen(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    Box::pin(permissions(&app, &platform)).await;
}

async fn permissions(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    let course = course(app, &school, "Rahasia").await;
    let only = chapter(app, &school, course, "Bab").await;

    school.budi.get(app, "/lms/courses").await.assert_status(403);
    school
        .budi
        .get(app, &format!("/lms/courses/{course}"))
        .await
        .assert_status(403);
    let writes = [
        "/lms/courses".to_owned(),
        format!("/lms/courses/{course}/chapters"),
        format!("/lms/courses/{course}/versions"),
        format!("/lms/courses/{course}/publication"),
        format!("/lms/courses/{course}/rules"),
        format!("/lms/courses/{course}/enrollments"),
        format!("/lms/chapters/{only}/lessons"),
    ];
    for path in writes {
        school.budi.post(app, &path, json!({})).await.assert_status(403);
    }
    school
        .budi
        .delete(app, &format!("/lms/courses/{course}"))
        .await
        .assert_status(403);
    school
        .budi
        .put(app, &format!("/lms/courses/{course}/settings"), json!({}))
        .await
        .assert_status(403);

    // A page left open for another company writes nothing.
    app.post(format!("/lms/courses/{course}/chapters"))
        .with_cookies_from(&school.hr.cookies)
        .from("/dashboard")
        .form([("tenant", tenant_id("sentosa")), ("title", "Salah tempat")])
        .await
        .assert_status(409);

    // Sari has no employee record: nothing is hers to study.
    assert_eq!(page(app, &school.hr, "/lms/my-learning", "linked").await, false);
    assert!(learning(app, &school.hr).await.is_empty());
    assert!(learning(app, &school.budi).await.is_empty());
}

/// A zip of an ODP's own type and these other entries.
fn odp(entries: &[&str]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    writer.start_file("mimetype", SimpleFileOptions::default()).unwrap();
    writer
        .write_all(b"application/vnd.oasis.opendocument.presentation")
        .unwrap();
    for entry in entries {
        writer.start_file(*entry, SimpleFileOptions::default()).unwrap();
        writer.write_all(b"<x/>").unwrap();
    }

    writer.finish().unwrap().into_inner()
}

#[laravel::test(app = create)]
async fn a_presentation_that_carries_macros_is_not_taken(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = storage::fake("local").unwrap();

    Box::pin(macros(&app, &platform)).await;
}

async fn macros(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    let course = course(app, &school, "Makro").await;
    let only = chapter(app, &school, course, "Bab").await;
    // The library lists an office suite may write hold no code of their own.
    let empty = odp(&["Basic/script-lc.xml", "Basic/Standard/script-lb.xml", "content.xml"]);
    upload(app, &school, only, "presentation", "Kosong.odp", empty)
        .await
        .assert_redirect();
    assert_eq!(kept_files().await, 1);

    for entry in [
        "Basic/Standard/Module1.xml",
        "Basic/Standard/Terkunci.pba",
        "Scripts/python/jalan.py",
        "Scripts/beanshell/Pustaka/jalan.bsh",
    ] {
        upload(app, &school, only, "presentation", "Makro.odp", odp(&[entry]))
            .await
            .assert_redirect();
        assert!(said(app, &school.hr, "file").await.contains("tanpa makro"), "{entry}");
    }
    assert_eq!(kept_files().await, 1, "nothing refused is kept");
}
