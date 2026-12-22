//! Reviews over HTTP: peers asked for and approved, everyone reviewing, and what HR may and may not
//! see of it. Above all that nothing kept or shown says who wrote an anonymous answer.

use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::flow_tests::{
    Office, advance, approve, kpi, office, open_cycle, page, posting, published, putting, submit, trail, write,
};
use crate::domains::employees::records::Employee;
use crate::domains::organization::{LineKind, NewLine, manage_reporting, ports as organization};
use crate::domains::performance::{CycleStatus, manage_cycles, ports, send_reminders};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::events::OutboxEvent;
use crate::shared::notifications::InAppNotification;
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, reports_to, tenant};
use crate::testing::fixtures::{create, in_tenant, platform};

/// Beside the office: Dewi and Eko are colleagues, Fina and Gani answer to Budi.
pub(super) struct Crew {
    pub office: Office,
    pub andi_id: u64,
    pub dewi: Person,
    pub dewi_id: u64,
    pub eko: Person,
    pub eko_id: u64,
    pub fina: Person,
    pub fina_id: u64,
    pub gani: Person,
    pub gani_id: u64,
}

async fn hire(
    app: &Application,
    platform: &FakePlatform,
    sub: &'static str,
    number: &str,
    name: &str,
) -> (Person, u64) {
    joins(platform, sub, name);
    let person = Person::with(app, platform, sub, &SELF).await;
    let id = employee(number, name, "2023-01-02", Some(sub)).await;

    (person, id)
}

pub(super) async fn crew(app: &Application, platform: &FakePlatform) -> Crew {
    let office = Box::pin(office(app, platform)).await;
    let (dewi, dewi_id) = Box::pin(hire(app, platform, "sub-dewi", "E-4", "Dewi Lestari")).await;
    let (eko, eko_id) = Box::pin(hire(app, platform, "sub-eko", "E-5", "Eko Wibowo")).await;
    let (fina, fina_id) = Box::pin(hire(app, platform, "sub-fina", "E-6", "Fina Amalia")).await;
    let (gani, gani_id) = Box::pin(hire(app, platform, "sub-gani", "E-7", "Gani Saputra")).await;
    reports_to(fina_id, office.budi_id).await;
    reports_to(gani_id, office.budi_id).await;
    let andi_id = office.budi_id + 1;

    Crew {
        office,
        andi_id,
        dewi,
        dewi_id,
        eko,
        eko_id,
        fina,
        fina_id,
        gani,
        gani_id,
    }
}

/// One competency for everyone, put into the cycle.
async fn competency(app: &Application, office: &Office, cycle: u64) -> u64 {
    posting(
        app,
        &office.hr,
        "/performance/competencies",
        json!({
            "name": "Komunikasi",
            "levels": ["Jarang jelas", "Kadang jelas", "Jelas", "Sangat jelas", "Teladan"],
        }),
    )
    .await
    .assert_status(303);
    let id = page(app, &office.hr, "/performance/competencies", "competencies").await[0]["id"]
        .as_u64()
        .expect("the competency");
    putting(
        app,
        &office.hr,
        &format!("/performance/cycles/{cycle}/competencies"),
        json!({ "items": [{ "competency_id": id, "target": "all" }] }),
    )
    .await
    .assert_status(303);

    id
}

async fn propose(app: &Application, who: &Person, cycle: u64, peers: &[u64]) {
    posting(
        app,
        who,
        &format!("/performance/cycles/{cycle}/peer-proposals"),
        json!({ "peer_ids": peers }),
    )
    .await
    .assert_redirect();
}

/// What the peers page says was wrong with the last thing sent.
async fn said(app: &Application, who: &Person, field: &str) -> String {
    let errors = page(app, who, "/performance/peer-proposals", "errors").await;

    errors[field]
        .as_str()
        .unwrap_or_else(|| panic!("no error on {field}: {errors}"))
        .to_owned()
}

/// The proposals a person who may answer them sees, by the peer's name.
async fn waiting(app: &Application, who: &Person, subject: &str) -> Vec<(u64, String, String)> {
    page(app, who, "/performance/peer-proposals", "team")
        .await
        .as_array()
        .unwrap()
        .iter()
        .filter(|one| one["name"] == subject)
        .flat_map(|one| one["proposals"].as_array().unwrap().clone())
        .map(|one| {
            (
                one["id"].as_u64().unwrap(),
                one["name"].as_str().unwrap().to_owned(),
                one["status"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

async fn answer_peers(app: &Application, who: &Person, subject: &str) {
    for (id, _, _) in waiting(app, who, subject).await {
        putting(
            app,
            who,
            &format!("/performance/peer-proposals/{id}"),
            json!({ "approved": true }),
        )
        .await
        .assert_status(303);
    }
}

/// The reviews someone is asked for: the assignment, whom it is about and as what.
async fn asked(app: &Application, who: &Person) -> Vec<(u64, String, String, bool)> {
    page(app, who, "/performance/my-reviews", "reviews")
        .await
        .as_array()
        .unwrap()
        .iter()
        .map(|one| {
            (
                one["id"].as_u64().unwrap(),
                one["name"].as_str().unwrap().to_owned(),
                one["relation"].as_str().unwrap().to_owned(),
                one["submitted"].as_bool().unwrap(),
            )
        })
        .collect()
}

async fn assignment(app: &Application, who: &Person, subject: &str, relation: &str) -> u64 {
    asked(app, who)
        .await
        .into_iter()
        .find(|one| one.1 == subject && one.2 == relation)
        .unwrap_or_else(|| panic!("{} is not asked for {subject} as {relation}", who.sub))
        .0
}

pub(super) fn words(competency: u64, score: u32, comment: &str) -> Value {
    json!({
        "answers": [{ "competency_id": competency, "score": score, "comment": comment }],
        "summary": "",
    })
}

/// Sends one review.
pub(super) async fn review(app: &Application, who: &Person, subject: &str, relation: &str, body: Value) -> u64 {
    let id = assignment(app, who, subject, relation).await;
    posting(app, who, &format!("/performance/my-reviews/{id}/submission"), body)
        .await
        .assert_status(303);

    id
}

async fn status(app: &Application, office: &Office, cycle: u64) -> String {
    page(app, &office.hr, &format!("/performance/cycles/{cycle}"), "cycle").await["status"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// A cycle up to the opening of reviews: Budi's goal approved and reached, and Citra, Dewi and Eko
/// approved as his peers.
pub(super) async fn reviewing(app: &Application, crew: &Crew) -> (u64, u64) {
    let office = &crew.office;
    let cycle = Box::pin(open_cycle(app, office)).await;
    let competency = Box::pin(competency(app, office, cycle)).await;
    propose(app, &office.budi, cycle, &[office.citra_id, crew.dewi_id, crew.eko_id]).await;
    answer_peers(app, &office.andi, "Budi Santoso").await;
    write(
        app,
        &office.budi,
        kpi(cycle, office.budi_id, "Tiket selesai", 100, "100"),
    )
    .await;
    submit(app, &office.budi, cycle, office.budi_id).await;
    approve(app, &office.andi, cycle, office.budi_id)
        .await
        .assert_status(303);
    advance(app, office, cycle, "in_progress").await;
    let goal = page(app, &office.budi, "/performance/my-goals", "plan").await["goals"][0].clone();
    office
        .budi
        .post(
            app,
            &format!("/performance/goals/{}/checkins", goal["id"]),
            json!({
                "values[0][measure_id]": goal["measures"][0]["id"],
                "values[0][value]": "100",
                "client_key": "cek",
            }),
        )
        .await
        .assert_status(303);
    advance(app, office, cycle, "review").await;
    assert_eq!(status(app, office, cycle).await, "review");

    (cycle, competency)
}

/// Points an employee record at an account, as whoever keeps employees could.
async fn link(employee: u64, sub: &'static str) {
    in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
        update!(Employee::query().filter(Employee::id.eq(employee)) {
            user_id: Some(user.id),
        })
        .await
        .unwrap();
    })
    .await;
}

#[laravel::test(app = create)]
async fn peers_are_proposed_answered_and_fixed_when_reviews_open(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let crew = Box::pin(crew(&app, &platform)).await;
    let office = &crew.office;
    let cycle = Box::pin(open_cycle(&app, office)).await;

    // Not the manager, not those who answer to them, not themselves.
    for barred in [crew.andi_id, crew.fina_id, office.budi_id] {
        propose(&app, &office.budi, cycle, &[barred]).await;
        assert!(
            said(&app, &office.budi, "peer_ids")
                .await
                .starts_with("Ada orang yang tidak bisa menjadi rekan penilai")
        );
    }
    propose(
        &app,
        &office.budi,
        cycle,
        &[office.citra_id, crew.dewi_id, crew.gani_id - 2],
    )
    .await;
    propose(&app, &office.budi, cycle, &[office.citra_id]).await;
    assert_eq!(trail("performance.peers_proposed").await, 1, "the same peer twice");
    let proposals = waiting(&app, &office.andi, "Budi Santoso").await;
    assert_eq!(proposals.len(), 3, "{proposals:?}");

    // A colleague cannot answer, nor can the person it is for.
    let first = format!("/performance/peer-proposals/{}", proposals[0].0);
    putting(&app, &crew.dewi, &first, json!({ "approved": true }))
        .await
        .assert_not_found();
    putting(&app, &office.budi, &first, json!({ "approved": true }))
        .await
        .assert_status(303);
    assert_eq!(
        said(&app, &office.budi, "peer_ids").await,
        "Anda tidak bisa memutuskan usulan Anda sendiri."
    );
    answer_peers(&app, &office.andi, "Budi Santoso").await;
    assert!(
        waiting(&app, &office.andi, "Budi Santoso")
            .await
            .iter()
            .all(|one| one.2 == "approved")
    );

    // Without competencies there is nothing to review, and nothing is written.
    advance(&app, office, cycle, "in_progress").await;
    advance(&app, office, cycle, "review").await;
    assert_eq!(status(&app, office, cycle).await, "in_progress");
    assert_eq!(trail("performance.reviews_opened").await, 0);
    assert!(asked(&app, &office.andi).await.is_empty());

    Box::pin(competency(&app, office, cycle)).await;
    advance(&app, office, cycle, "review").await;
    advance(&app, office, cycle, "review").await;
    assert_eq!(status(&app, office, cycle).await, "review");
    assert_eq!(trail("performance.reviews_opened").await, 1, "a double click");

    let of_budi = |list: Vec<(u64, String, String, bool)>| -> Vec<String> {
        list.into_iter()
            .filter(|one| one.1 == "Budi Santoso")
            .map(|one| one.2)
            .collect()
    };
    assert_eq!(of_budi(asked(&app, &office.budi).await), ["self"]);
    assert_eq!(of_budi(asked(&app, &office.andi).await), ["manager"]);
    assert_eq!(of_budi(asked(&app, &crew.dewi).await), ["peer"]);
    assert_eq!(of_budi(asked(&app, &crew.fina).await), ["subordinate"]);
    assert!(
        of_budi(asked(&app, &crew.gani).await) == ["subordinate"],
        "Gani is no peer"
    );

    // The list is closed.
    propose(&app, &office.budi, cycle, &[crew.eko_id]).await;
    assert_eq!(
        said(&app, &office.budi, "peer_ids").await,
        "Daftar rekan penilai sudah ditutup."
    );
    office.budi.delete(&app, &first).await.assert_redirect();
    assert_eq!(
        said(&app, &office.budi, "peer_ids").await,
        "Daftar rekan penilai sudah ditutup."
    );
    putting(&app, &office.andi, &first, json!({ "approved": false }))
        .await
        .assert_status(303);
    assert_eq!(of_budi(asked(&app, &office.citra).await), ["peer"], "still asked");

    // A review is its reviewer's alone.
    let andis = assignment(&app, &office.andi, "Budi Santoso", "manager").await;
    for other in [&office.citra, &office.budi, &office.hr] {
        other
            .get(&app, &format!("/performance/my-reviews/{andis}"))
            .await
            .assert_not_found();
    }
    posting(
        &app,
        &office.citra,
        &format!("/performance/my-reviews/{andis}/submission"),
        json!({ "summary": "Sisipan" }),
    )
    .await
    .assert_not_found();
}

#[laravel::test(app = create)]
async fn nothing_kept_or_shown_says_who_wrote_an_anonymous_answer(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let crew = Box::pin(crew(&app, &platform)).await;
    let office = &crew.office;
    let (cycle, competency) = Box::pin(reviewing(&app, &crew)).await;
    let results = format!("/performance/cycles/{cycle}/results");

    // A draft is the reviewer's to come back to.
    let dewis = assignment(&app, &crew.dewi, "Budi Santoso", "peer").await;
    let form = format!("/performance/my-reviews/{dewis}");
    putting(&app, &crew.dewi, &form, words(competency, 3, "Draf Dewi"))
        .await
        .assert_status(303);
    assert_eq!(
        page(&app, &crew.dewi, &form, "answers").await["ratings"][0]["comment"],
        "Draf Dewi"
    );

    // Pointing her record at another account does not hand over what she wrote.
    link(crew.dewi_id, "sub-sari").await;
    let borrowed = page(&app, &office.hr, &form, "answers").await;
    assert!(borrowed.is_null(), "{borrowed}");
    link(crew.dewi_id, "sub-dewi").await;

    // What is refused is not put in the session.
    for body in [
        words(competency, 9, "Rahasia Dewi"),
        words(competency + 1, 3, "Rahasia Dewi"),
    ] {
        posting(&app, &crew.dewi, &format!("{form}/submission"), body)
            .await
            .assert_redirect()
            .assert_session_missing("_old_input.answers")
            .assert_session_missing("_old_input.summary");
    }
    assert!(!asked(&app, &crew.dewi).await.iter().any(|one| one.0 == dewis && one.3));

    review(
        &app,
        &crew.dewi,
        "Budi Santoso",
        "peer",
        words(competency, 3, "Jelas saat menjelaskan"),
    )
    .await;
    let after = page(&app, &crew.dewi, &form, "answers").await;
    assert!(after.is_null(), "gone even for its writer: {after}");
    posting(
        &app,
        &crew.dewi,
        &format!("{form}/submission"),
        words(competency, 5, "Lagi"),
    )
    .await
    .assert_redirect();
    let first: String = in_tenant("maju-jaya", async || {
        laravel::db::query!("SELECT id FROM performance_anonymous_responses")
            .scalar::<String>()
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    review(
        &app,
        &crew.eko,
        "Budi Santoso",
        "peer",
        words(competency, 4, "Perlu lebih ringkas"),
    )
    .await;

    in_tenant("maju-jaya", async || {
        let columns = laravel::db::query!(
            "SELECT string_agg(column_name::text, ',' ORDER BY column_name) FROM information_schema.columns \
             WHERE table_schema = 'hrms' AND table_name = 'performance_anonymous_responses'"
        )
        .scalar::<String>()
        .await
        .unwrap()
        .unwrap();
        assert_eq!(columns, "answers,cycle_id,id,relation,subject_employee_id,tenant_id");
        let ids =
            laravel::db::query!("SELECT string_agg(id::text, ',' ORDER BY id) FROM performance_anonymous_responses")
                .scalar::<String>()
                .await
                .unwrap()
                .unwrap();
        let ids: Vec<&str> = ids.split(',').collect();
        assert_eq!(ids.len(), 2, "sent once each");
        assert!(ids.iter().all(|id| id.as_bytes()[14] == b'4'), "random keys: {ids:?}");
        assert!(!ids.contains(&first.as_str()), "written again with the second");
        // One transaction wrote both rows, so neither is older than the other.
        let writers = laravel::db::query!("SELECT count(DISTINCT xmin::text) FROM performance_anonymous_responses")
            .scalar::<i64>()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(writers, 1);
        let readable = laravel::db::query!(
            "SELECT count(*) FROM performance_anonymous_responses WHERE answers LIKE '%ringkas%' \
             OR answers LIKE '%competency_id%'"
        )
        .scalar::<i64>()
        .await
        .unwrap()
        .unwrap();
        assert_eq!(readable, 0, "encrypted");
        let kept = laravel::db::query!(
            "SELECT count(*) FROM performance_review_assignments WHERE relation = 'peer' AND submitted \
             AND answers IS NOT NULL"
        )
        .scalar::<i64>()
        .await
        .unwrap()
        .unwrap();
        assert_eq!(kept, 0);

        // Neither the audit trail nor the outbox says who, about whom, or which review.
        let audits = AuditEvent::query()
            .filter(AuditEvent::action.eq("performance.review_submitted".to_owned()))
            .get()
            .await
            .unwrap();
        assert_eq!(audits.len(), 2);
        for audit in &audits {
            assert_eq!(audit.actor_user_id, None);
            assert_eq!(audit.actor_sub, None);
            assert_eq!(
                audit.subject.as_deref(),
                Some(format!("performance_cycle:{cycle}").as_str())
            );
            let said: Vec<&String> = audit
                .meta
                .0
                .as_object()
                .unwrap()
                .keys()
                .filter(|key| !["correlation_id", "causation_id"].contains(&key.as_str()))
                .collect();
            assert_eq!(said, ["cycle_id"]);
        }
        let events = OutboxEvent::query()
            .filter(OutboxEvent::name.eq("hrms.performance.review_submitted.v1".to_owned()))
            .get()
            .await
            .unwrap();
        assert_eq!(events.len(), 2);
        for event in &events {
            assert_eq!(event.actor_sub, None);
            assert_eq!(event.payload.0, json!({ "cycle_id": cycle }));
        }
        // Nothing else was recorded in those requests that would name their sender.
        for audit in &audits {
            let with: Vec<String> = AuditEvent::query()
                .filter(AuditEvent::correlation_id.eq(audit.correlation_id.clone()))
                .get()
                .await
                .unwrap()
                .into_iter()
                .filter(|one| one.actor_sub.is_some())
                .map(|one| one.action)
                .collect();
            assert!(with.is_empty(), "{with:?}");
        }
    })
    .await;

    // While answers can still arrive HR sees how many have, and nothing of what was said.
    assert_eq!(page(&app, &office.hr, &results, "ready").await, false);
    assert_eq!(page(&app, &office.hr, &results, "results").await, json!([]));
    assert_eq!(page(&app, &office.hr, &results, "sheet").await, Value::Null);
    let all = page(&app, &office.hr, &results, "completion").await;
    let budi = all
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == "Budi Santoso")
        .unwrap();
    assert_eq!(
        (budi["peers_sent"].as_u64(), budi["peers"].as_u64()),
        (Some(2), Some(3))
    );
    office
        .hr
        .get(&app, &format!("{results}?employee={}", office.budi_id))
        .await
        .assert_not_found();
    for other in [&office.andi, &office.budi] {
        other.get(&app, &results).await.assert_forbidden();
    }
}

#[laravel::test(app = create)]
async fn scores_come_out_once_reviews_close_and_only_for_groups_large_enough(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let crew = Box::pin(crew(&app, &platform)).await;
    let office = &crew.office;
    let (cycle, competency) = Box::pin(reviewing(&app, &crew)).await;
    let results = format!("/performance/cycles/{cycle}/results");

    for (who, relation, score, comment) in [
        (&office.budi, "self", 4, "Sudah berusaha"),
        (&office.andi, "manager", 5, "Sangat baik"),
        (&office.citra, "peer", 3, "Citra: cukup"),
        (&crew.dewi, "peer", 3, "Membantu tim"),
        (&crew.eko, "peer", 4, "Bisa diandalkan"),
        (&crew.fina, "subordinate", 2, "Kurang waktu"),
        (&crew.gani, "subordinate", 2, "Arahan singkat"),
    ] {
        review(&app, who, "Budi Santoso", relation, words(competency, score, comment)).await;
    }
    // Andi has one person answering to him: too few to show.
    review(
        &app,
        &office.andi,
        "Andi Pratama",
        "self",
        words(competency, 4, "Catatan Andi"),
    )
    .await;
    review(
        &app,
        &office.budi,
        "Andi Pratama",
        "subordinate",
        words(competency, 1, "Rahasia Budi"),
    )
    .await;
    // A draft that is never sent.
    let draft = assignment(&app, &office.citra, "Citra Ayu", "self").await;
    putting(
        &app,
        &office.citra,
        &format!("/performance/my-reviews/{draft}"),
        words(competency, 5, "Belum selesai"),
    )
    .await
    .assert_status(303);

    advance(&app, office, cycle, "calibration").await;
    assert_eq!(status(&app, office, cycle).await, "calibration");
    assert!(
        page(
            &app,
            &office.citra,
            &format!("/performance/my-reviews/{draft}"),
            "answers"
        )
        .await
        .is_null()
    );
    posting(
        &app,
        &office.citra,
        &format!("/performance/my-reviews/{draft}/submission"),
        words(competency, 5, "Terlambat"),
    )
    .await
    .assert_redirect();
    assert!(
        !asked(&app, &office.citra)
            .await
            .iter()
            .any(|one| one.0 == draft && one.3)
    );

    let rows = page(&app, &office.hr, &results, "results").await;
    let row = |name: &str| {
        rows.as_array()
            .unwrap()
            .iter()
            .find(|one| one["name"] == name)
            .unwrap()
            .clone()
    };
    let budi = row("Budi Santoso");
    assert_eq!(
        budi["groups"],
        json!([
            { "group": "self", "responses": 1, "score": "4" },
            { "group": "manager", "responses": 1, "score": "5" },
            { "group": "colleagues", "responses": 5, "score": "2.8" },
        ]),
        "three peers may stand alone, two subordinates may not, so they are pooled"
    );
    assert_eq!(budi["competency"], "4.02");
    assert_eq!(budi["kpi"], "4.3333");
    assert_eq!(budi["final_score"], "4.2393");
    let andi = row("Andi Pratama");
    assert_eq!(
        andi["groups"],
        json!([{ "group": "self", "responses": 1, "score": "4" }])
    );
    assert_eq!(andi["competency"], Value::Null);
    assert_eq!(andi["final_score"], Value::Null);

    let look = |employee: u64| format!("{results}?employee={employee}");
    let sheet = page(&app, &office.hr, &look(office.budi_id), "sheet").await;
    let comments: Vec<(&str, &str)> = sheet["competencies"][0]["comments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| (one["group"].as_str().unwrap(), one["text"].as_str().unwrap()))
        .collect();
    assert_eq!(
        comments,
        [
            ("self", "Sudah berusaha"),
            ("manager", "Sangat baik"),
            ("colleagues", "Arahan singkat"),
            ("colleagues", "Bisa diandalkan"),
            ("colleagues", "Citra: cukup"),
            ("colleagues", "Kurang waktu"),
            ("colleagues", "Membantu tim"),
        ],
        "in an order that says nothing of who or when"
    );
    let hidden = page(&app, &office.hr, &look(crew.andi_id), "sheet").await;
    assert!(!hidden.to_string().contains("Rahasia Budi"), "{hidden}");
    assert_eq!(trail("performance.result_viewed").await, 2);

    office.andi.get(&app, &results).await.assert_forbidden();
    office.andi.get(&app, &look(office.budi_id)).await.assert_forbidden();
    assert_eq!(published("hrms.performance.review_submitted.v1").await, 9);
}

/// What waits unread in someone's bell about reviews.
async fn reminded(sub: &'static str) -> Vec<String> {
    in_tenant("maju-jaya", async || {
        InAppNotification::query()
            .filter(InAppNotification::user_sub.eq(sub.to_owned()) & InAppNotification::read_at.is_null())
            .order_by(InAppNotification::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|one| one.title)
            .filter(|title| title.contains("penilaian") || title.contains("Penilaian"))
            .collect()
    })
    .await
}

#[laravel::test(app = create)]
async fn a_new_manager_takes_the_unsent_review_and_those_who_owe_one_are_reminded(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let crew = Box::pin(crew(&app, &platform)).await;
    let office = &crew.office;
    let (cycle, competency) = Box::pin(reviewing(&app, &crew)).await;
    assert_eq!(
        reminded("sub-andi").await,
        ["Penilaian kinerja Semester 1 2027 dibuka. Isi penilaian Anda."]
    );
    let andis = assignment(&app, &office.andi, "Budi Santoso", "manager").await;

    // Budi now answers to Citra.
    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        let proposer = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        let line = NewLine {
            employee_id: office.budi_id,
            manager_id: Some(office.citra_id),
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
    let citras = asked(&app, &office.citra).await;
    assert!(
        citras.iter().any(|one| one.1 == "Budi Santoso" && one.2 == "manager"),
        "{citras:?}"
    );
    assert!(
        citras.iter().any(|one| one.1 == "Budi Santoso" && one.2 == "peer"),
        "nobody is taken off"
    );
    office
        .andi
        .get(&app, &format!("/performance/my-reviews/{andis}"))
        .await
        .assert_not_found();
    assert!(
        !asked(&app, &office.andi)
            .await
            .iter()
            .any(|one| one.1 == "Budi Santoso")
    );
    assert_eq!(trail("performance.reviewer_changed").await, 1);

    review(&app, &crew.dewi, "Dewi Lestari", "self", words(competency, 4, "")).await;
    review(&app, &crew.dewi, "Budi Santoso", "peer", words(competency, 4, "")).await;
    assert!(reminded("sub-dewi").await.is_empty(), "nothing left to do");

    app.travel_to("2026-12-28T02:00:00Z".parse::<Timestamp>().unwrap());
    let remind = async || {
        let tenant = tenant().await;
        send_reminders::remind(&ports(), &tenant).await.unwrap()
    };
    let said = in_tenant("maju-jaya", remind).await;
    assert_eq!(in_tenant("maju-jaya", remind).await, said);
    let eko = reminded("sub-eko").await;
    assert_eq!(eko.len(), 2, "told once on opening and once in the period: {eko:?}");
    assert_eq!(
        eko[1],
        "Anda punya 2 penilaian kinerja yang belum dikirim di Semester 1 2027"
    );
    assert!(reminded("sub-dewi").await.is_empty());

    // Closing leaves nothing waiting. HR's sign-in has lapsed by now, so the use case is asked.
    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        let hr = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        manage_cycles::advance(&ports(), &tenant, &hr, cycle, CycleStatus::Calibration)
            .await
            .unwrap()
            .unwrap();
    })
    .await;
    assert!(reminded("sub-eko").await.is_empty());
    assert_eq!(in_tenant("maju-jaya", remind).await, 0);
}

#[laravel::test(app = create)]
async fn a_peer_may_be_withdrawn_or_turned_down_and_a_waiting_one_is_chased(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let crew = Box::pin(crew(&app, &platform)).await;
    let office = &crew.office;
    let cycle = Box::pin(open_cycle(&app, office)).await;
    propose(&app, &office.budi, cycle, &[office.citra_id, crew.dewi_id, crew.eko_id]).await;
    let proposals = waiting(&app, &office.andi, "Budi Santoso").await;
    let of = |name: &str| {
        let id = proposals.iter().find(|one| one.1 == name).unwrap().0;
        format!("/performance/peer-proposals/{id}")
    };

    // Only the person it is for takes one back.
    office.andi.delete(&app, &of("Citra Ayu")).await.assert_not_found();
    office.budi.delete(&app, &of("Citra Ayu")).await.assert_redirect();
    putting(&app, &office.andi, &of("Dewi Lestari"), json!({ "approved": false }))
        .await
        .assert_status(303);

    app.travel_to("2026-12-28T02:00:00Z".parse::<Timestamp>().unwrap());
    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        send_reminders::remind(&ports(), &tenant).await.unwrap();
        send_reminders::remind(&ports(), &tenant).await.unwrap();
    })
    .await;
    let chased = in_tenant("maju-jaya", async || {
        InAppNotification::query()
            .filter(InAppNotification::user_sub.eq("sub-andi".to_owned()))
            .get()
            .await
            .unwrap()
            .into_iter()
            .filter(|one| one.title == "Usulan rekan penilai di Semester 1 2027 menunggu tanggapan Anda")
            .count()
    })
    .await;
    assert_eq!(chased, 1, "Eko's still waits, and is said once");
    assert_eq!(trail("performance.peer_withdrawn").await, 1);
    assert_eq!(trail("performance.peer_rejected").await, 1);
}

/// Moves someone under another manager from the start of December.
async fn moves(employee_id: u64, manager: u64) {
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

/// The person has read everything in their bell.
async fn reads_all(sub: &'static str) {
    in_tenant("maju-jaya", async || {
        update!(InAppNotification::query().filter(InAppNotification::user_sub.eq(sub.to_owned())) {
            read_at: Some(laravel::now().timestamp()),
        })
        .await
        .unwrap();
    })
    .await;
}

/// The unread notices about peers in someone's bell.
async fn about_peers(sub: &'static str) -> usize {
    in_tenant("maju-jaya", async || {
        InAppNotification::query()
            .filter(InAppNotification::user_sub.eq(sub.to_owned()) & InAppNotification::read_at.is_null())
            .get()
            .await
            .unwrap()
            .into_iter()
            .filter(|one| one.title.contains("rekan penilai"))
            .count()
    })
    .await
}

#[laravel::test(app = create)]
async fn a_peer_proposed_again_or_answered_again_is_told_again(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let crew = Box::pin(crew(&app, &platform)).await;
    let office = &crew.office;
    let cycle = Box::pin(open_cycle(&app, office)).await;
    let answer = |id: u64, approved: bool| {
        let app = &app;
        async move {
            let path = format!("/performance/peer-proposals/{id}");
            putting(app, &office.andi, &path, json!({ "approved": approved }))
                .await
                .assert_status(303);
        }
    };

    propose(&app, &office.budi, cycle, &[office.citra_id]).await;
    assert_eq!(about_peers("sub-andi").await, 1);
    reads_all("sub-andi").await;
    let first = waiting(&app, &office.andi, "Budi Santoso").await[0].0;
    office
        .budi
        .delete(&app, &format!("/performance/peer-proposals/{first}"))
        .await
        .assert_redirect();
    propose(&app, &office.budi, cycle, &[crew.dewi_id]).await;
    assert_eq!(about_peers("sub-andi").await, 1, "the manager hears of the new one");

    let dewi = waiting(&app, &office.andi, "Budi Santoso").await[0].0;
    for approved in [true, false, true] {
        reads_all("sub-budi").await;
        answer(dewi, approved).await;
        assert_eq!(about_peers("sub-budi").await, 1, "approved: {approved}");
    }
}

#[laravel::test(app = create)]
async fn a_new_manager_who_had_other_reviews_to_fill_in_is_told_of_the_moved_one(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let crew = Box::pin(crew(&app, &platform)).await;
    let office = &crew.office;
    let (_, competency) = Box::pin(reviewing(&app, &crew)).await;
    review(&app, &office.citra, "Citra Ayu", "self", words(competency, 4, "")).await;
    review(&app, &office.citra, "Budi Santoso", "peer", words(competency, 4, "")).await;
    assert!(reminded("sub-citra").await.is_empty());

    moves(office.budi_id, office.citra_id).await;
    assert!(
        asked(&app, &office.citra)
            .await
            .iter()
            .any(|one| one.2 == "manager" && !one.3)
    );

    assert_eq!(
        reminded("sub-citra").await,
        ["Penilaian kinerja Semester 1 2027 dibuka. Isi penilaian Anda."]
    );
}

#[laravel::test(app = create)]
async fn a_turned_down_peer_cannot_be_approved_past_the_limit(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let crew = Box::pin(crew(&app, &platform)).await;
    let office = &crew.office;
    let cycle = Box::pin(open_cycle(&app, office)).await;
    let mut peers = vec![office.citra_id, crew.dewi_id, crew.eko_id];
    for (sub, number) in [
        ("sub-p1", "P-1"),
        ("sub-p2", "P-2"),
        ("sub-p3", "P-3"),
        ("sub-p4", "P-4"),
        ("sub-p5", "P-5"),
        ("sub-p6", "P-6"),
        ("sub-p7", "P-7"),
        ("sub-p8", "P-8"),
        ("sub-p9", "P-9"),
        ("sub-p10", "P-10"),
    ] {
        peers.push(Box::pin(hire(&app, &platform, sub, number, sub)).await.1);
    }
    let counted = async || {
        waiting(&app, &office.andi, "Budi Santoso")
            .await
            .into_iter()
            .filter(|one| one.2 != "rejected")
            .count()
    };
    let answer = async |id: u64, approved: bool| {
        let path = format!("/performance/peer-proposals/{id}");
        putting(&app, &office.andi, &path, json!({ "approved": approved }))
            .await
            .assert_redirect();
    };

    propose(&app, &office.budi, cycle, &peers[..10]).await;
    let turned_down: Vec<u64> = waiting(&app, &office.andi, "Budi Santoso").await[..3]
        .iter()
        .map(|one| one.0)
        .collect();
    for id in &turned_down {
        answer(*id, false).await;
    }
    propose(&app, &office.budi, cycle, &peers[10..]).await;
    assert_eq!(counted().await, 10);

    answer(turned_down[0], true).await;
    // Read at once: what was wrong is shown on the next page only.
    assert!(said(&app, &office.andi, "peer_ids").await.contains("10"));
    assert_eq!(counted().await, 10);
    // With one of the others turned down there is room again.
    let other = waiting(&app, &office.andi, "Budi Santoso")
        .await
        .into_iter()
        .find(|one| one.2 == "proposed")
        .expect("a waiting one")
        .0;
    answer(other, false).await;
    answer(turned_down[0], true).await;
    assert_eq!(counted().await, 10);
}

#[laravel::test(app = create)]
async fn a_former_manager_reads_nothing_of_what_the_person_says_after_the_change(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let crew = Box::pin(crew(&app, &platform)).await;
    let office = &crew.office;
    let (_, competency) = Box::pin(reviewing(&app, &crew)).await;
    let id = review(
        &app,
        &office.andi,
        "Budi Santoso",
        "manager",
        words(competency, 4, "Dari atasan lama"),
    )
    .await;
    let form = format!("/performance/my-reviews/{id}");
    assert!(!page(&app, &office.andi, &form, "goals").await.is_null());

    moves(office.budi_id, office.citra_id).await;
    review(
        &app,
        &office.budi,
        "Budi Santoso",
        "self",
        words(competency, 3, "Ditulis sesudah pindah"),
    )
    .await;

    for prop in ["goals", "self_assessment"] {
        let seen = page(&app, &office.andi, &form, prop).await;
        assert!(seen.is_null(), "{prop}: {seen}");
    }
    assert_eq!(
        page(&app, &office.andi, &form, "answers").await["ratings"][0]["comment"],
        "Dari atasan lama",
        "what they wrote stays theirs"
    );
}
