//! 1-on-1 meetings, action items, feedback and kudos over HTTP, tried the way someone would who
//! wants to read what is not theirs: the report after the manager's note, the manager and HR after
//! private feedback, a colleague and a new manager after someone else's meeting.

use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::flow_tests::{Office, office, page, posting, putting};
use crate::domains::employees::records::Employee;
use crate::domains::organization::{LineKind, NewLine, manage_reporting, ports as organization};
use crate::domains::performance::{ActionStatus, manage_action_items, ports, send_reminders};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::events::OutboxEvent;
use crate::shared::notifications::InAppNotification;
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, tenant};
use crate::testing::fixtures::{create, in_tenant, platform};

const MEETINGS: &str = "/performance/one-on-ones";
const FEEDBACK: &str = "/performance/feedback";
const KUDOS: &str = "/performance/kudos";

/// The whole answer, to look for words that must not be in it.
async fn seen(app: &Application, who: &Person, path: &str) -> String {
    who.get(app, path).await.assert_ok().text()
}

/// What the next page says was wrong with the last thing sent.
async fn said(app: &Application, who: &Person, field: &str) -> String {
    let errors = page(app, who, MEETINGS, "errors").await;

    errors[field]
        .as_str()
        .unwrap_or_else(|| panic!("no error on {field}: {errors}"))
        .to_owned()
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

/// Andi's record id: the office makes Budi's, then his.
fn andi_id(office: &Office) -> u64 {
    office.budi_id + 1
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

/// Points an employee record at an account, as whoever keeps employees could.
async fn link(employee_id: u64, sub: &'static str) {
    in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
        update!(Employee::query().filter(Employee::id.eq(employee_id)) {
            user_id: Some(user.id),
        })
        .await
        .unwrap();
    })
    .await;
}

/// Leaves an employee record with no account, so that the account can be pointed elsewhere.
async fn unlink(employee_id: u64) {
    in_tenant("maju-jaya", async || {
        update!(Employee::query().filter(Employee::id.eq(employee_id)) {
            user_id: None::<u64>,
        })
        .await
        .unwrap();
    })
    .await;
}

/// Everything the platform keeps beside the encrypted columns: the audit trail, the outbox and
/// every bell.
async fn kept_beside() -> String {
    in_tenant("maju-jaya", async || {
        let mut all = String::new();
        for audit in AuditEvent::query().get().await.unwrap() {
            all.push_str(&format!("{} {:?} {}\n", audit.action, audit.subject, audit.meta.0));
        }
        for event in OutboxEvent::query().get().await.unwrap() {
            all.push_str(&format!("{} {}\n", event.name, event.payload.0));
        }
        for notice in InAppNotification::query().get().await.unwrap() {
            all.push_str(&format!("{} {:?}\n", notice.title, notice.link));
        }

        all
    })
    .await
}

/// The unread notices about 1-on-1 in someone's bell.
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
            .filter(|title| title.contains("1-on-1") || title.contains("umpan") || title.contains("kudos"))
            .collect()
    })
    .await
}

/// How many stored values of these columns hold the word as written.
async fn stored_plain(word: &str) -> i64 {
    let like = format!("%{word}%");
    in_tenant("maju-jaya", async || {
        laravel::db::query!(
            "SELECT (SELECT count(*) FROM performance_meetings WHERE agenda LIKE {like} OR shared_notes LIKE {like}) \
             + (SELECT count(*) FROM performance_private_notes WHERE body LIKE {like}) \
             + (SELECT count(*) FROM performance_action_items WHERE title LIKE {like}) \
             + (SELECT count(*) FROM performance_feedback WHERE body LIKE {like})"
        )
        .scalar::<i64>()
        .await
        .unwrap()
        .unwrap()
    })
    .await
}

fn meeting(with: u64) -> Value {
    json!({
        "with_employee_id": with,
        "scheduled_on": "2026-12-16",
        "scheduled_time": "09.30",
        "agenda": "AGENDAKU target kuartal",
        "client_key": "temu-1",
    })
}

fn content(revision: u64, notes: &str) -> Value {
    json!({
        "revision": revision,
        "scheduled_on": "2026-12-16",
        "scheduled_time": "09:30",
        "agenda": "AGENDAKU target kuartal",
        "shared_notes": notes,
    })
}

/// Andi's meeting with Budi, with Andi's private note.
async fn held(app: &Application, office: &Office) -> u64 {
    posting(app, &office.andi, MEETINGS, meeting(office.budi_id))
        .await
        .assert_status(303);
    let id = page(app, &office.andi, MEETINGS, "meetings").await[0]["id"]
        .as_u64()
        .expect("the meeting");
    putting(
        app,
        &office.andi,
        &format!("{MEETINGS}/{id}/private-note"),
        json!({ "private_notes": "RAHASIAANDI perlu dibina" }),
    )
    .await
    .assert_status(303);

    id
}

#[laravel::test(app = create)]
async fn the_private_note_reaches_the_manager_alone_and_others_find_no_meeting(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;
    let id = Box::pin(held(&app, &office)).await;
    let path = format!("{MEETINGS}/{id}");
    let note = format!("{path}/private-note");

    // Sent twice, one meeting.
    posting(&app, &office.andi, MEETINGS, meeting(office.budi_id))
        .await
        .assert_status(303);
    assert_eq!(
        page(&app, &office.andi, MEETINGS, "meetings")
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let seen_by_manager = page(&app, &office.andi, &path, "meeting").await;
    assert_eq!(seen_by_manager["scheduled_time"], "09:30");
    assert_eq!(seen_by_manager["side"], "manager");
    assert_eq!(
        page(&app, &office.andi, &path, "private_notes").await,
        "RAHASIAANDI perlu dibina"
    );
    assert_eq!(
        bell("sub-budi").await,
        ["Andi Pratama menjadwalkan 1-on-1 pada 16 Desember 2026"]
    );

    // The report reads the meeting and writes in it, and never meets the note.
    assert_eq!(page(&app, &office.budi, &path, "private_notes").await, Value::Null);
    putting(&app, &office.budi, &path, content(1, "CATATANBERSAMA sepakat"))
        .await
        .assert_status(303);
    for theirs in [path.as_str(), MEETINGS, FEEDBACK, "/notifications"] {
        let answer = seen(&app, &office.budi, theirs).await;
        assert!(!answer.contains("RAHASIAANDI"), "{theirs}");
    }
    putting(&app, &office.budi, &note, json!({ "private_notes": "Sisipan" }))
        .await
        .assert_not_found();

    // Written since Andi opened it: refused, and what he typed is not kept in the session.
    putting(&app, &office.andi, &path, content(1, "TIMPAAN"))
        .await
        .assert_redirect()
        .assert_session_missing("_old_input.shared_notes")
        .assert_session_missing("_old_input.agenda");
    assert!(said(&app, &office.andi, "shared_notes").await.contains("sudah diubah"));
    assert_eq!(
        page(&app, &office.andi, &path, "meeting").await["shared_notes"],
        "CATATANBERSAMA sepakat"
    );
    let long = "RAHASIAPANJANG ".repeat(400);
    putting(&app, &office.andi, &note, json!({ "private_notes": long }))
        .await
        .assert_redirect()
        .assert_session_missing("_old_input.private_notes");
    posting(
        &app,
        &office.andi,
        &format!("{path}/action-items"),
        json!({ "owner_employee_id": office.budi_id, "action_text": "TUGASKU ".repeat(40), "due_on": "2026-12-20" }),
    )
    .await
    .assert_redirect()
    .assert_session_missing("_old_input.action_text");

    // A colleague, HR without a record, and HR with one of its own all find nothing.
    let sari_id = employee("E-9", "Sari Dewanti", "2022-01-03", None).await;
    for (who, as_employee) in [(&office.citra, None), (&office.hr, None), (&office.hr, Some(sari_id))] {
        if let Some(record) = as_employee {
            link(record, "sub-sari").await;
        }
        who.get(&app, &path).await.assert_not_found();
        putting(&app, who, &path, content(2, "Sisipan"))
            .await
            .assert_not_found();
        putting(&app, who, &format!("{path}/status"), json!({ "status": "cancelled" }))
            .await
            .assert_not_found();
        putting(&app, who, &note, json!({ "private_notes": "Sisipan" }))
            .await
            .assert_not_found();
        posting(
            &app,
            who,
            &format!("{path}/action-items"),
            json!({ "owner_employee_id": office.budi_id, "action_text": "Sisipan", "due_on": "2026-12-20" }),
        )
        .await
        .assert_not_found();
        let answer = seen(&app, who, MEETINGS).await;
        for word in ["RAHASIAANDI", "AGENDAKU", "CATATANBERSAMA"] {
            assert!(!answer.contains(word), "{word}");
        }
    }
    // A meeting is made with one's manager or a direct report, nobody else.
    posting(
        &app,
        &office.citra,
        MEETINGS,
        json!({ "with_employee_id": office.budi_id, "scheduled_on": "2026-12-16" }),
    )
    .await
    .assert_redirect();
    assert!(
        said(&app, &office.citra, "with_employee_id")
            .await
            .contains("atasan Anda")
    );

    // Pointing Andi's record at another account hands over neither the meeting nor the note.
    unlink(sari_id).await;
    link(andi_id(&office), "sub-sari").await;
    office.hr.get(&app, &path).await.assert_not_found();
    assert!(!seen(&app, &office.hr, MEETINGS).await.contains("AGENDAKU"));

    let beside = kept_beside().await;
    for word in ["RAHASIA", "AGENDAKU", "CATATANBERSAMA", "TIMPAAN", "TUGASKU"] {
        assert!(!beside.contains(word), "{word}: {beside}");
        assert_eq!(stored_plain(word).await, 0, "{word} is encrypted");
    }
    assert!(beside.contains("performance.private_note_saved"));
}

#[laravel::test(app = create)]
async fn action_items_are_for_the_two_and_their_owner_is_reminded(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;
    let id = Box::pin(held(&app, &office)).await;
    let path = format!("{MEETINGS}/{id}");
    let adding = format!("{path}/action-items");
    let item = |owner: u64, text: &str| json!({ "owner_employee_id": owner, "action_text": text, "due_on": "2026-12-15", "client_key": "tugas-1" });

    posting(&app, &office.andi, &adding, item(office.citra_id, "TUGASCITRA"))
        .await
        .assert_redirect();
    assert!(
        said(&app, &office.andi, "owner_employee_id")
            .await
            .contains("kalian berdua")
    );
    for _ in 0..2 {
        posting(
            &app,
            &office.andi,
            &adding,
            item(office.budi_id, "TUGASKU siapkan laporan"),
        )
        .await
        .assert_status(303);
    }
    let actions = page(&app, &office.budi, MEETINGS, "actions").await;
    assert_eq!(actions.as_array().unwrap().len(), 1, "sent twice, one item: {actions}");
    assert_eq!(actions[0]["title"], "TUGASKU siapkan laporan");
    let item_id = actions[0]["id"].as_u64().unwrap();
    let one = format!("/performance/action-items/{item_id}");
    assert!(
        bell("sub-budi")
            .await
            .contains(&"Andi Pratama memberi Anda action item 1-on-1, tenggat 15 Desember 2026".to_owned())
    );

    // Somebody else's item is not there.
    for who in [&office.citra, &office.hr] {
        putting(&app, who, &format!("{one}/status"), json!({ "status": "done" }))
            .await
            .assert_not_found();
        putting(&app, who, &one, item(office.budi_id, "Sisipan"))
            .await
            .assert_not_found();
        assert!(!seen(&app, who, MEETINGS).await.contains("TUGASKU"));
    }

    // The day before it is due, once; then each week it stays open. No cycle is needed for it.
    let remind = async || {
        let tenant = tenant().await;
        in_tenant("maju-jaya", async || {
            send_reminders::remind(&ports(), &tenant).await.unwrap()
        })
        .await
    };
    assert_eq!(remind().await, 1);
    remind().await;
    let due = "Action item 1-on-1 Anda jatuh tempo 15 Desember 2026".to_owned();
    assert_eq!(bell("sub-budi").await.iter().filter(|title| **title == due).count(), 1);
    assert!(!bell("sub-andi").await.iter().any(|title| title.contains("Action item")));
    app.travel_to("2026-12-18T02:00:00Z".parse::<Timestamp>().unwrap());
    remind().await;
    let late = "Action item 1-on-1 Anda sudah lewat tenggat 15 Desember 2026".to_owned();
    assert!(bell("sub-budi").await.contains(&late));
    // Four days on, the sessions of before have run out.
    let budi = Person::with(&app, &platform, "sub-budi", &SELF).await;
    assert_eq!(page(&app, &budi, &path, "actions").await[0]["overdue"], true);

    // Done: its notices are dealt with and nothing more is chased.
    putting(&app, &budi, &format!("{one}/status"), json!({ "status": "done" }))
        .await
        .assert_status(303);
    assert!(
        !bell("sub-budi")
            .await
            .iter()
            .any(|title| title.contains("Action item") || title.contains("action item"))
    );
    assert_eq!(remind().await, 0);
    let tenant = tenant().await;
    let ages = in_tenant("maju-jaya", async || {
        manage_action_items::ages(&ports(), TenantScope::of(&tenant))
            .await
            .unwrap()
    })
    .await;
    assert_eq!(ages.len(), 1);
    assert_eq!(ages[0].status, ActionStatus::Done);
    assert_eq!(
        (
            ages[0].created_on.to_string(),
            ages[0].done_on.map(|day| day.to_string())
        ),
        ("2026-12-14".to_owned(), Some("2026-12-18".to_owned()))
    );

    let beside = kept_beside().await;
    assert!(!beside.contains("TUGASKU"), "{beside}");
    assert_eq!(stored_plain("TUGASKU").await, 0);
}

#[laravel::test(app = create)]
async fn a_new_manager_starts_fresh_and_the_former_keeps_only_what_was_theirs(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;
    let id = Box::pin(held(&app, &office)).await;
    let path = format!("{MEETINGS}/{id}");
    posting(
        &app,
        &office.andi,
        &format!("{path}/action-items"),
        json!({ "owner_employee_id": office.budi_id, "action_text": "TUGASKU", "due_on": "2026-12-20" }),
    )
    .await
    .assert_status(303);
    let item = page(&app, &office.budi, &path, "actions").await[0]["id"].clone();

    reassign(office.budi_id, office.citra_id).await;

    // Citra manages Budi now, and sees nothing of what Andi and Budi held.
    office.citra.get(&app, &path).await.assert_not_found();
    let hers = seen(&app, &office.citra, MEETINGS).await;
    for word in ["RAHASIAANDI", "AGENDAKU", "TUGASKU"] {
        assert!(!hers.contains(word), "{word}");
    }
    // The two still read it; nothing new is written in it, and what was agreed can be ticked off.
    let after = page(&app, &office.andi, &path, "meeting").await;
    assert_eq!((&after["paired"], &after["writable"]), (&json!(false), &json!(false)));
    putting(&app, &office.andi, &path, content(1, "Sisipan"))
        .await
        .assert_redirect();
    assert!(said(&app, &office.andi, "agenda").await.contains("Garis atasan"));
    posting(
        &app,
        &office.andi,
        &format!("{path}/action-items"),
        json!({ "owner_employee_id": office.budi_id, "action_text": "Baru", "due_on": "2026-12-20" }),
    )
    .await
    .assert_redirect();
    assert_eq!(
        page(&app, &office.budi, &path, "actions")
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );
    putting(
        &app,
        &office.budi,
        &format!("/performance/action-items/{item}/status"),
        json!({ "status": "done" }),
    )
    .await
    .assert_status(303);
    assert_eq!(page(&app, &office.budi, &path, "actions").await[0]["status"], "done");

    // Citra's own meeting with Budi starts with an empty note of hers.
    posting(
        &app,
        &office.citra,
        MEETINGS,
        json!({ "with_employee_id": office.budi_id, "scheduled_on": "2026-12-17" }),
    )
    .await
    .assert_status(303);
    let new = page(&app, &office.citra, MEETINGS, "meetings").await[0]["id"].clone();
    assert_eq!(
        page(&app, &office.citra, &format!("{MEETINGS}/{new}"), "private_notes").await,
        ""
    );
    // Andi can no longer make one with him.
    posting(
        &app,
        &office.andi,
        MEETINGS,
        json!({ "with_employee_id": office.budi_id, "scheduled_on": "2026-12-17" }),
    )
    .await
    .assert_redirect();
    assert!(
        said(&app, &office.andi, "with_employee_id")
            .await
            .contains("atasan Anda")
    );
}

fn words(to: u64, visibility: &str, text: &str) -> Value {
    json!({ "recipient_id": to, "visibility": visibility, "feedback_text": text })
}

async fn give(app: &Application, who: &Person, body: Value) {
    posting(app, who, FEEDBACK, body).await.assert_status(303);
}

/// Every list of feedback this person can open, as one text.
async fn all_of(app: &Application, who: &Person) -> String {
    let mut all = String::new();
    for path in [
        FEEDBACK.to_owned(),
        format!("{FEEDBACK}?tab=sent"),
        format!("{FEEDBACK}?tab=team"),
        KUDOS.to_owned(),
        "/notifications".to_owned(),
    ] {
        all.push_str(&seen(app, who, &path).await);
    }

    all
}

#[laravel::test(app = create)]
async fn feedback_is_read_only_by_those_its_class_names(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;
    let (dewi, dewi_id) = Box::pin(hire(&app, &platform, "sub-dewi", "E-4", "Dewi Lestari")).await;
    let budi = office.budi_id;

    give(
        &app,
        &office.citra,
        words(budi, "recipient", "HANYAUNTUKBUDI rapikan arsip"),
    )
    .await;
    give(
        &app,
        &office.citra,
        words(budi, "manager", "BERSAMAATASAN presentasinya jelas"),
    )
    .await;
    let kudos = json!({ "recipient_id": budi, "visibility": "company", "feedback_text": "KUDOSUMUM bantu tutup buku", "client_key": "kudos-1" });
    give(&app, &office.citra, kudos.clone()).await;
    give(&app, &office.citra, kudos).await;

    let has = |all: &str| {
        (
            all.contains("HANYAUNTUKBUDI"),
            all.contains("BERSAMAATASAN"),
            all.contains("KUDOSUMUM"),
        )
    };
    assert_eq!(has(&all_of(&app, &office.budi).await), (true, true, true));
    assert_eq!(
        has(&all_of(&app, &office.citra).await),
        (true, true, true),
        "its writer"
    );
    assert_eq!(
        has(&all_of(&app, &office.andi).await),
        (false, true, true),
        "the manager"
    );
    assert_eq!(has(&all_of(&app, &office.hr).await), (false, false, true), "HR");
    assert_eq!(has(&all_of(&app, &dewi).await), (false, false, true), "a colleague");
    let wall = page(&app, &dewi, KUDOS, "items").await;
    assert_eq!(wall.as_array().unwrap().len(), 1, "sent twice, one kudos: {wall}");
    let kudos_id = wall[0]["id"].as_u64().unwrap();
    assert_eq!(
        bell("sub-andi").await,
        ["Citra Ayu memberi umpan balik untuk Budi Santoso"],
        "told of what is shared with him, and of nothing else"
    );
    assert_eq!(bell("sub-budi").await.len(), 3);

    // Refused: to oneself, an unknown class, and nothing typed is kept in the session.
    posting(&app, &office.budi, FEEDBACK, words(budi, "recipient", "Untuk saya"))
        .await
        .assert_redirect();
    assert!(said(&app, &office.budi, "recipient_id").await.contains("orang lain"));
    for body in [
        words(dewi_id, "semua", "DITOLAKRAHASIA"),
        words(dewi_id, "recipient", &"DITOLAKRAHASIA ".repeat(200)),
        words(9_999, "recipient", "DITOLAKRAHASIA"),
    ] {
        posting(&app, &office.budi, FEEDBACK, body)
            .await
            .assert_redirect()
            .assert_session_missing("_old_input.feedback_text");
    }

    // Only the writer takes a private one back; HR may take a kudos off the wall and nothing else.
    let private = page(&app, &office.budi, FEEDBACK, "items").await;
    let private = private
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["visibility"] == "recipient")
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    for who in [&office.hr, &office.andi, &office.budi, &dewi] {
        who.delete(&app, &format!("{FEEDBACK}/{private}"))
            .await
            .assert_not_found();
    }
    office
        .andi
        .delete(&app, &format!("{FEEDBACK}/{kudos_id}"))
        .await
        .assert_not_found();
    office
        .hr
        .delete(&app, &format!("{FEEDBACK}/{kudos_id}"))
        .await
        .assert_status(303);
    assert_eq!(page(&app, &dewi, KUDOS, "items").await, json!([]));
    office
        .citra
        .delete(&app, &format!("{FEEDBACK}/{private}"))
        .await
        .assert_status(303);
    assert!(!seen(&app, &office.budi, FEEDBACK).await.contains("HANYAUNTUKBUDI"));
    give(&app, &office.citra, words(budi, "recipient", "HANYAUNTUKBUDI lagi")).await;

    // Budi moves: the new manager reads what is shared with the manager, the former no longer does.
    reassign(budi, dewi_id).await;
    assert_eq!(has(&all_of(&app, &dewi).await), (false, true, false), "the new manager");
    assert!(
        !seen(&app, &office.andi, &format!("{FEEDBACK}?tab=team"))
            .await
            .contains("BERSAMAATASAN")
    );

    // Budi's record pointed at HR's account hands over nothing that was written for him.
    link(budi, "sub-sari").await;
    assert_eq!(has(&all_of(&app, &office.hr).await), (false, false, false));

    let beside = kept_beside().await;
    for word in ["HANYAUNTUKBUDI", "BERSAMAATASAN", "KUDOSUMUM", "DITOLAKRAHASIA"] {
        assert!(!beside.contains(word), "{word}: {beside}");
        assert_eq!(stored_plain(word).await, 0, "{word} is encrypted");
    }
    assert!(beside.contains("performance.feedback_given"));
}

#[laravel::test(app = create)]
async fn a_meeting_or_task_that_goes_back_to_how_it_was_is_told_again(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;
    let id = Box::pin(held(&app, &office)).await;
    let path = format!("{MEETINGS}/{id}");
    let status = format!("{path}/status");
    let moved = |revision: u64, day: &str| {
        let mut body = content(revision, "");
        body["scheduled_on"] = json!(day);
        body
    };

    for (revision, day, spoken) in [(1, "2026-12-17", "17"), (2, "2026-12-16", "16")] {
        putting(&app, &office.andi, &path, moved(revision, day))
            .await
            .assert_status(303);
        assert_eq!(
            bell("sub-budi").await,
            [format!("Andi Pratama memindahkan 1-on-1 pada {spoken} Desember 2026")]
        );
    }
    for (to, did) in [
        ("cancelled", "membatalkan"),
        ("planned", "menjadwalkan lagi"),
        ("cancelled", "membatalkan"),
        ("planned", "menjadwalkan lagi"),
    ] {
        putting(&app, &office.andi, &status, json!({ "status": to }))
            .await
            .assert_status(303);
        assert_eq!(
            bell("sub-budi").await,
            [format!("Andi Pratama {did} 1-on-1 pada 16 Desember 2026")]
        );
    }

    // A task handed to Budi, taken back, and handed to him again.
    let item =
        |owner: u64| json!({ "owner_employee_id": owner, "action_text": "Siapkan laporan", "due_on": "2026-12-20" });
    posting(
        &app,
        &office.andi,
        &format!("{path}/action-items"),
        item(office.budi_id),
    )
    .await
    .assert_status(303);
    let one = page(&app, &office.budi, MEETINGS, "actions").await[0]["id"]
        .as_u64()
        .expect("the item");
    let one = format!("/performance/action-items/{one}");
    let given = "Andi Pratama memberi Anda action item 1-on-1, tenggat 20 Desember 2026".to_owned();
    assert!(bell("sub-budi").await.contains(&given));
    putting(&app, &office.andi, &one, item(andi_id(&office)))
        .await
        .assert_status(303);
    assert!(!bell("sub-budi").await.contains(&given));
    putting(&app, &office.andi, &one, item(office.budi_id))
        .await
        .assert_status(303);
    assert!(bell("sub-budi").await.contains(&given));
}
