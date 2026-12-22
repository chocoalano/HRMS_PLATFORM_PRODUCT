//! Moving those who have not finished an older version of a course to the newest one.

use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::flow_tests::{School, assign, at, done, learning, page, publish, said, school};
use super::quiz_tests::{attempts, examined, plain_quiz, posted, send, start, studied, submission};
use crate::domains::lms::records::{LmsLessonProgress, LmsQuizAttempt};
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::{TenantScope, branch_access};
use crate::testing::fixtures::workforce::{Person, employee, joins, leaves, tenant, told_to};
use crate::testing::fixtures::{add_branch, audit_trails, create, in_tenant, platform};

/// A new version of the course, published.
async fn renewed(app: &Application, school: &School, course: u64) {
    done(app, &school.hr, &format!("/lms/courses/{course}/versions"), json!({})).await;
    publish(app, school, course).await;
}

/// How many the course page offers to move.
async fn movable(app: &Application, school: &School, course: u64) -> u64 {
    page(app, &school.hr, &format!("/lms/courses/{course}"), "movable")
        .await
        .as_u64()
        .expect("a count")
}

fn moves(course: u64) -> String {
    format!("/lms/courses/{course}/version-moves")
}

/// The one thing on the person's list.
async fn only(app: &Application, who: &Person) -> Value {
    let mut rows = learning(app, who).await;
    assert_eq!(rows.len(), 1, "{rows:?}");

    rows.remove(0)
}

async fn told(sub: &str, word: &str) -> usize {
    told_to(sub)
        .await
        .iter()
        .filter(|(title, _)| title.contains(word))
        .count()
}

async fn trail(action: &str) -> usize {
    audit_trails().await.iter().filter(|one| one.action == action).count()
}

/// The statuses of the attempts made on an enrolment.
async fn sat(enrollment: u64) -> Vec<String> {
    in_tenant("maju-jaya", async || {
        LmsQuizAttempt::query()
            .filter(LmsQuizAttempt::enrollment_id.eq(enrollment))
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|one| one.status)
            .collect()
    })
    .await
}

async fn studied_rows(enrollment: u64) -> usize {
    in_tenant("maju-jaya", async || {
        LmsLessonProgress::query()
            .filter(LmsLessonProgress::enrollment_id.eq(enrollment))
            .get()
            .await
            .unwrap()
            .len()
    })
    .await
}

/// The time the learning report counts for the person.
async fn reported_seconds(app: &Application, school: &School, name: &str) -> u64 {
    let report = page(app, &school.hr, "/lms/reports", "report").await;

    report["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == name)
        .and_then(|row| row["seconds"].as_u64())
        .unwrap_or_else(|| panic!("no {name}: {report}"))
}

#[laravel::test(app = create)]
async fn those_not_finished_are_moved_to_the_newest_version_and_start_over(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    Box::pin(moving(&app, &platform)).await;
}

async fn moving(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    let (course, _) = Box::pin(examined(app, &school, "K3", plain_quiz())).await;
    assign(app, &school, course, school.budi_id).await;
    assign(app, &school, course, school.citra_id).await;
    let old = only(app, &school.budi).await;
    let old_id = old["id"].as_u64().unwrap();
    let citras = only(app, &school.citra).await["id"].as_u64().unwrap();

    // Budi has read the lesson and is in the middle of the quiz; Citra has passed it.
    Box::pin(studied(app, &school.budi, old_id)).await;
    let lesson = page(app, &school.budi, &format!("/lms/learning/{old_id}"), "enrollment").await["lesson"]["id"]
        .as_u64()
        .unwrap();
    at(app, 30);
    let beat = format!("/lms/learning/{old_id}/lessons/{lesson}/heartbeats");
    school.budi.post(app, &beat, json!({})).await.assert_ok();
    let running = Box::pin(start(app, &school.budi, old_id)).await;
    Box::pin(studied(app, &school.citra, citras)).await;
    let exam = Box::pin(start(app, &school.citra, citras)).await;
    Box::pin(send(app, &school.citra, citras, &exam, 3)).await;
    assert_eq!(only(app, &school.citra).await["status"], "done");
    let spent = reported_seconds(app, &school, "Budi Santoso").await;
    assert!(spent >= 30, "{spent}");

    // Nobody is behind until there is a newer version.
    assert_eq!(movable(app, &school, course).await, 0);
    renewed(app, &school, course).await;
    assert_eq!(movable(app, &school, course).await, 1);
    assert_eq!(only(app, &school.budi).await["version"], 1);

    done(app, &school.hr, &moves(course), json!({ "version": 2 })).await;

    let new = only(app, &school.budi).await;
    let new_id = new["id"].as_u64().unwrap();
    assert_ne!(new_id, old_id);
    assert_eq!((new["version"].clone(), new["done"].clone()), (json!(2), json!(0)));
    assert_eq!(new["status"], "not_started");
    assert_eq!(new["due_on"], old["due_on"]);
    let finished = only(app, &school.citra).await;
    assert_eq!(
        (finished["id"].as_u64(), finished["version"].as_u64()),
        (Some(citras), Some(1))
    );
    assert_eq!(finished["status"], "done");
    assert_eq!(
        school.citra.list(app, "/lms/certificates", "certificates").await.len(),
        1
    );

    // What was done on the old version is kept, and no longer reachable or counted against them.
    assert_eq!(studied_rows(old_id).await, 1);
    assert_eq!(sat(old_id).await, ["expired"]);
    school
        .budi
        .get(app, &format!("/lms/learning/{old_id}"))
        .await
        .assert_status(404);
    posted(
        app,
        &school.budi,
        &submission(old_id, &running),
        json!({ "answers": [] }),
    )
    .await
    .assert_status(404);
    assert_eq!(reported_seconds(app, &school, "Budi Santoso").await, spent);

    // The new version is taken from the start: lesson first, then a quiz with every attempt left.
    school
        .budi
        .post(app, &attempts(new_id), json!({}))
        .await
        .assert_redirect();
    assert!(sat(new_id).await.is_empty());
    assert_eq!(told("sub-budi", "diperbarui").await, 1);
    assert_eq!(told("sub-citra", "diperbarui").await, 0);
    assert_eq!(trail("lms.enrollments_moved").await, 1);

    // Pressed again, there is nobody left to move and nothing is said twice.
    assert_eq!(movable(app, &school, course).await, 0);
    done(app, &school.hr, &moves(course), json!({ "version": 2 })).await;
    assert_eq!(only(app, &school.budi).await["id"].as_u64(), Some(new_id));
    assert_eq!(told("sub-budi", "diperbarui").await, 1);
    assert_eq!(trail("lms.enrollments_moved").await, 1);

    Box::pin(studied(app, &school.budi, new_id)).await;
    let exam = Box::pin(start(app, &school.budi, new_id)).await;
    assert_eq!(exam["number"], 1);
    Box::pin(send(app, &school.budi, new_id, &exam, 3)).await;
    assert_eq!(only(app, &school.budi).await["status"], "done");
    assert_eq!(
        school.budi.list(app, "/lms/certificates", "certificates").await.len(),
        1
    );
}

#[laravel::test(app = create)]
async fn only_the_unfinished_of_those_still_here_are_moved_and_only_by_who_keeps_courses(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    Box::pin(limits(&app, &platform)).await;
}

async fn limits(app: &Application, platform: &FakePlatform) {
    let school = school(app, platform).await;
    let (course, _) = Box::pin(examined(app, &school, "K3", plain_quiz())).await;
    joins(platform, "sub-dewi", "Dewi Lestari");
    let dewi = employee("E-4", "Dewi Lestari", "2024-03-01", None).await;
    for one in [school.budi_id, school.citra_id, dewi] {
        assign(app, &school, course, one).await;
    }
    renewed(app, &school, course).await;
    // Dewi has gone, and Citra's was taken back.
    leaves(dewi).await;
    let citras = only(app, &school.citra).await["id"].as_u64().unwrap();
    school
        .hr
        .delete(app, &format!("/lms/enrollments/{citras}"))
        .await
        .assert_redirect();
    assert_eq!(movable(app, &school, course).await, 1);

    school
        .budi
        .post(app, &moves(course), json!({ "version": 2 }))
        .await
        .assert_status(403);
    // The version the dialog named is the one moved to, or nobody moves.
    school
        .hr
        .post(app, &moves(course), json!({ "version": 1 }))
        .await
        .assert_redirect();
    assert!(said(app, &school.hr, "status").await.contains("Muat ulang"));
    assert_eq!(only(app, &school.budi).await["version"], 1);

    // An archived course is assigned to nobody, a newer version of it included.
    school
        .hr
        .put(
            app,
            &format!("/lms/courses/{course}/archival"),
            json!({ "archived": true }),
        )
        .await
        .assert_redirect();
    assert_eq!(movable(app, &school, course).await, 0);
    school
        .hr
        .post(app, &moves(course), json!({ "version": 2 }))
        .await
        .assert_redirect();
    assert!(said(app, &school.hr, "status").await.contains("diarsipkan"));
    school
        .hr
        .put(
            app,
            &format!("/lms/courses/{course}/archival"),
            json!({ "archived": false }),
        )
        .await
        .assert_redirect();

    // Whoever is limited to a branch does not keep courses, so they move nobody. Sari is the
    // platform's administrator, who is never limited, so this is another keeper of courses.
    joins(platform, "sub-andi", "Andi Saputra");
    let andi = Person::with(app, platform, "sub-andi", &[permission::LMS_MANAGE]).await;
    let branch = add_branch("maju-jaya", "MAJU", "Cabang Barat", false);
    let scope = TenantScope::of(&tenant().await);
    in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-andi")).await.unwrap().unwrap();
        branch_access::save(scope, user.id, &[branch]).await.unwrap();
    })
    .await;
    andi.post(app, &moves(course), json!({ "version": 2 }))
        .await
        .assert_status(403);
    assert_eq!(only(app, &school.budi).await["version"], 1);
}
