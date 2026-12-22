//! News from the company: written by HR, read by those it is meant for.

use laravel::http::client::Attachment;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::employees::records::Employee;
use crate::domains::organization::records::Department;
use crate::domains::organization::{DepartmentDetails, manage_structure, ports};
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::testing::fixtures::api::{body, get, put};
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, tenant};
use crate::testing::fixtures::{self as common, bearers, create, platform};

const HR: [&str; 2] = [permission::SELF_VIEW, permission::ANNOUNCEMENTS_MANAGE];

/// Sari is HR. Budi works in IT and Citra in Finance.
struct Office {
    sari: Person,
    budi: Person,
    citra: Person,
}

async fn office(app: &Application, platform: &FakePlatform) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-citra", "Citra Dewi");
    let sari = Person::with(app, platform, "sub-sari", &HR).await;
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let citra = Person::with(app, platform, "sub-citra", &SELF).await;
    for (number, name, sub, department) in [
        ("E-1", "Budi Santoso", "sub-budi", "IT"),
        ("E-2", "Citra Dewi", "sub-citra", "Finance"),
    ] {
        let id = employee(number, name, "2024-03-01", Some(sub)).await;
        common::in_tenant("maju-jaya", async || {
            update!(Employee::query().filter(Employee::id.eq(id)) {
                department: Some(department.to_owned()),
            })
            .await
            .unwrap();
        })
        .await;
    }

    common::in_tenant("maju-jaya", async || {
        create!(Department {
            tenant_id: tenant().await.id,
            code: "IT",
            name: "IT",
        })
        .await
        .unwrap();
    })
    .await;

    Office { sari, budi, citra }
}

fn draft(title: &str) -> Value {
    json!({ "title": title, "body": "Kantor libur hari Jumat.", "audience": "department", "department": "IT" })
}

async fn mine(app: &Application, sub: &str) -> Vec<Value> {
    let answer = get(app, sub, "/announcements").await;
    answer.assert_ok();

    body(&answer)["data"]["announcements"].as_array().cloned().unwrap()
}

async fn bell(app: &Application, sub: &str) -> Value {
    let answer = get(app, sub, "/notifications").await;
    answer.assert_ok();

    body(&answer)["data"].clone()
}

async fn managed(app: &Application, hr: &Person) -> Vec<Value> {
    hr.list(app, "/announcements", "managed").await
}

#[laravel::test(app = create)]
async fn an_announcement_reaches_who_it_is_for_and_keeps_who_read_it(app: Application) {
    let platform = platform();
    let web = platform.serve();
    let office = office(&app, &platform).await;

    office
        .sari
        .post(&app, "/announcements", draft("Libur bersama"))
        .await
        .assert_redirect();
    let id = managed(&app, &office.sari).await[0]["id"].as_u64().unwrap();
    assert!(office.budi.list(&app, "/announcements", "mine").await.is_empty());

    office
        .sari
        .post(&app, &format!("/announcements/{id}/publish"), json!({}))
        .await
        .assert_redirect();
    assert_eq!(office.budi.list(&app, "/announcements", "mine").await.len(), 1);
    assert!(office.citra.list(&app, "/announcements", "mine").await.is_empty());
    drop(web);
    let _api = bearers();

    let seen = mine(&app, "sub-budi").await;
    assert_eq!(seen[0]["title"], "Libur bersama");
    assert_eq!(seen[0]["version"], 1);
    assert_eq!(seen[0]["read"], false);
    let told = bell(&app, "sub-budi").await;
    assert_eq!(told["unread"], 1);
    assert_eq!(told["notifications"][0]["opens"], "announcements");
    assert!(mine(&app, "sub-citra").await.is_empty());
    assert_eq!(bell(&app, "sub-citra").await["unread"], 0);

    let read = format!("/announcements/{id}/read");
    put(&app, "sub-citra", &read, "read-citra", json!({}))
        .await
        .assert_status(404);
    put(&app, "sub-budi", &read, "read-budi", json!({})).await.assert_ok();
    assert_eq!(mine(&app, "sub-budi").await[0]["read"], true);
    // Opening it clears what the bell said about it.
    assert_eq!(bell(&app, "sub-budi").await["unread"], 0);

    let kept = managed(&app, &office.sari).await;
    assert_eq!(kept[0]["audience_count"], 1);
    assert_eq!(kept[0]["readers"][0]["name"], "Budi Santoso");

    // A change after publishing is a new version, to be read again.
    office
        .sari
        .put(&app, &format!("/announcements/{id}"), draft("Libur bersama diundur"))
        .await
        .assert_redirect();
    let changed = mine(&app, "sub-budi").await;
    assert_eq!(changed[0]["version"], 2);
    assert_eq!(changed[0]["read"], false);
    assert_eq!(bell(&app, "sub-budi").await["unread"], 1);
    assert_eq!(managed(&app, &office.sari).await[0]["readers"], json!([]));

    office
        .sari
        .delete(&app, &format!("/announcements/{id}"))
        .await
        .assert_redirect();
    assert!(mine(&app, "sub-budi").await.is_empty());
    assert_eq!(bell(&app, "sub-budi").await["unread"], 0);
    put(&app, "sub-budi", &read, "read-again", json!({}))
        .await
        .assert_status(404);
}

#[laravel::test(app = create)]
async fn only_who_manages_announcements_writes_them(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let office = office(&app, &platform).await;

    office
        .budi
        .post(&app, "/announcements", draft("Coba"))
        .await
        .assert_status(403);
    office
        .sari
        .post(
            &app,
            "/announcements",
            json!({ "title": "Coba", "body": "Isi", "audience": "branch", "branch_id": 999 }),
        )
        .await
        .assert_redirect_back_with_errors(&["branch_id"]);
    office
        .sari
        .post(
            &app,
            "/announcements",
            json!({ "title": "", "body": "", "audience": "semua" }),
        )
        .await
        .assert_redirect_back_with_errors(&["title", "body", "audience"]);
    assert!(managed(&app, &office.sari).await.is_empty());
}

const PDF: &[u8] = b"%PDF-1.4\n%%EOF\n";

fn outing(extra: Value) -> Value {
    let mut form = json!({
        "title": "Outing kantor",
        "body": "Pilih harinya.",
        "audience": "company",
        "poll_question": "Hari outing?",
        "poll_options": "Jumat\r\nSabtu\r\n",
    });
    for (name, value) in extra.as_object().unwrap() {
        form[name] = value.clone();
    }

    form
}

async fn newest(app: &Application, hr: &Person) -> Value {
    managed(app, hr).await[0].clone()
}

async fn publish(app: &Application, hr: &Person, id: u64) {
    hr.post(app, &format!("/announcements/{id}/publish"), json!({}))
        .await
        .assert_redirect();
}

#[laravel::test(app = create)]
async fn a_poll_takes_one_vote_a_person_and_counts_them(app: Application) {
    let platform = platform();
    let web = platform.serve();
    let office = office(&app, &platform).await;

    office
        .sari
        .post(&app, "/announcements", outing(json!({ "poll_options": "Jumat" })))
        .await
        .assert_redirect_back_with_errors(&["poll_options"]);
    office
        .sari
        .post(&app, "/announcements", outing(json!({ "poll_question": "" })))
        .await
        .assert_redirect_back_with_errors(&["poll_question"]);

    office
        .sari
        .post(&app, "/announcements", outing(json!({})))
        .await
        .assert_redirect();
    let id = newest(&app, &office.sari).await["id"].as_u64().unwrap();
    let vote = format!("/announcements/{id}/vote");
    office
        .budi
        .put(&app, &vote, json!({ "option": 0 }))
        .await
        .assert_status(404);
    publish(&app, &office.sari, id).await;

    let asked = office.budi.list(&app, "/announcements", "mine").await;
    assert_eq!(asked[0]["poll"]["question"], "Hari outing?");
    assert_eq!(asked[0]["poll"]["options"], json!(["Jumat", "Sabtu"]));
    assert_eq!(asked[0]["poll"]["choice"], Value::Null);
    assert_eq!(asked[0]["poll"]["results"], Value::Null);

    office
        .budi
        .put(&app, &vote, json!({ "option": 5 }))
        .await
        .assert_redirect_back_with_errors(&["option"]);
    office
        .budi
        .put(&app, &vote, json!({ "option": 1 }))
        .await
        .assert_redirect();
    let voted = office.budi.list(&app, "/announcements", "mine").await;
    assert_eq!(voted[0]["poll"]["choice"], 1);
    assert_eq!(voted[0]["poll"]["results"], json!([0, 1]));
    // Another who has not voted is not shown the count.
    let waiting = office.citra.list(&app, "/announcements", "mine").await;
    assert_eq!(waiting[0]["poll"]["results"], Value::Null);
    assert_eq!(newest(&app, &office.sari).await["poll"]["results"], json!([0, 1]));

    // What people voted on stays as it was.
    office
        .sari
        .put(
            &app,
            &format!("/announcements/{id}"),
            outing(json!({ "poll_options": "Senin\nSelasa" })),
        )
        .await
        .assert_redirect_back_with_errors(&["poll_question"]);
    office
        .sari
        .put(
            &app,
            &format!("/announcements/{id}"),
            outing(json!({ "body": "Pilih sebelum Jumat." })),
        )
        .await
        .assert_redirect();
    assert_eq!(newest(&app, &office.sari).await["version"], 2);
    drop(web);
    let _api = bearers();

    // Changing the mind replaces the vote rather than adding one.
    put(&app, "sub-budi", &vote, "vote-again", json!({ "option": 0 }))
        .await
        .assert_ok();
    let changed = mine(&app, "sub-budi").await;
    assert_eq!(changed[0]["poll"]["choice"], 0);
    assert_eq!(changed[0]["poll"]["results"], json!([1, 0]));
}

#[laravel::test(app = create)]
async fn an_attachment_is_kept_private_and_served_to_whom_it_is_for(app: Application) {
    let platform = platform();
    let web = platform.serve();
    let office = office(&app, &platform).await;

    office
        .sari
        .upload(
            &app,
            "/announcements",
            draft("Jadwal"),
            "attachment",
            Attachment::from_data(b"MZ".to_vec(), "virus.exe"),
        )
        .await
        .assert_redirect_back_with_errors(&["attachment"]);
    office
        .sari
        .upload(
            &app,
            "/announcements",
            draft("Jadwal"),
            "attachment",
            Attachment::from_data(PDF.to_vec(), "jadwal.pdf"),
        )
        .await
        .assert_redirect();
    let kept = newest(&app, &office.sari).await;
    assert_eq!(kept["attachment"], "jadwal.pdf");
    let id = kept["id"].as_u64().unwrap();
    let file = format!("/announcements/{id}/attachment");
    office.budi.get(&app, &file).await.assert_status(404);
    office
        .sari
        .get(&app, &file)
        .await
        .assert_ok()
        .assert_download("jadwal.pdf");
    publish(&app, &office.sari, id).await;

    office
        .budi
        .get(&app, &file)
        .await
        .assert_ok()
        .assert_download("jadwal.pdf")
        .assert_header("cache-control", "no-store");
    office.citra.get(&app, &file).await.assert_status(404);

    // Saving without choosing a file keeps the one there.
    office
        .sari
        .put(&app, &format!("/announcements/{id}"), draft("Jadwal"))
        .await
        .assert_redirect();
    assert_eq!(newest(&app, &office.sari).await["version"], 1);

    // Another file is a new version.
    let company = crate::testing::fixtures::tenant_id("maju-jaya");
    app.put(format!("/announcements/{id}"))
        .with_cookies_from(&office.sari.cookies)
        .from("/dashboard")
        .attach("attachment", Attachment::from_data(PDF.to_vec(), "jadwal-baru.pdf"))
        .form([
            ("tenant", company),
            ("title", "Jadwal"),
            ("body", "Kantor libur hari Jumat."),
            ("audience", "department"),
            ("department", "IT"),
        ])
        .await
        .assert_redirect();
    let replaced = newest(&app, &office.sari).await;
    assert_eq!(replaced["attachment"], "jadwal-baru.pdf");
    assert_eq!(replaced["version"], 2);
    drop(web);
    let _api = bearers();

    get(&app, "sub-budi", &file)
        .await
        .assert_ok()
        .assert_download("jadwal-baru.pdf");
    get(&app, "sub-citra", &file).await.assert_status(404);
    assert_eq!(mine(&app, "sub-budi").await[0]["attachment"], "jadwal-baru.pdf");
}

#[laravel::test(app = create)]
async fn an_attachment_can_be_taken_off(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let office = office(&app, &platform).await;
    office
        .sari
        .upload(
            &app,
            "/announcements",
            draft("Jadwal"),
            "attachment",
            Attachment::from_data(PDF.to_vec(), "jadwal.pdf"),
        )
        .await
        .assert_redirect();
    let kept = newest(&app, &office.sari).await;
    assert_eq!(kept["attachment"], "jadwal.pdf");
    let id = kept["id"].as_u64().unwrap();

    // A browser sends a checkbox of a multipart form as 1.
    let mut form = draft("Jadwal");
    form["remove_attachment"] = json!("1");
    office
        .sari
        .put(&app, &format!("/announcements/{id}"), form)
        .await
        .assert_redirect();

    assert_eq!(newest(&app, &office.sari).await["attachment"], Value::Null);
    office
        .sari
        .get(&app, &format!("/announcements/{id}/attachment"))
        .await
        .assert_status(404);
}

#[laravel::test(app = create)]
async fn a_scheduled_announcement_goes_out_by_itself(app: Application) {
    let platform = platform();
    let web = platform.serve();
    let office = office(&app, &platform).await;
    let at = |time: &str| {
        let mut form = draft("Libur bersama");
        form["publish_at"] = json!(time);
        form
    };

    office
        .sari
        .post(&app, "/announcements", at("2026-12-14T01:00:00.000Z"))
        .await
        .assert_redirect_back_with_errors(&["publish_at"]);
    office
        .sari
        .post(&app, "/announcements", at("2026-12-14T02:30:00.000Z"))
        .await
        .assert_redirect();
    let waiting = newest(&app, &office.sari).await;
    assert_eq!(waiting["status"], "scheduled");
    assert_eq!(waiting["publish_at"], "2026-12-14T02:30:00Z");

    app.command("announcements:publish-due").await.assert_successful();
    assert!(office.budi.list(&app, "/announcements", "mine").await.is_empty());

    app.travel_to("2026-12-14T02:31:00Z".parse::<Timestamp>().unwrap());
    app.command("announcements:publish-due").await.assert_successful();
    app.command("announcements:publish-due").await.assert_successful();

    assert_eq!(office.budi.list(&app, "/announcements", "mine").await.len(), 1);
    assert_eq!(newest(&app, &office.sari).await["status"], "published");
    drop(web);
    let _api = bearers();
    assert_eq!(bell(&app, "sub-budi").await["unread"], 1);
}

#[laravel::test(app = create)]
async fn a_scheduled_announcement_that_was_withdrawn_stays_in(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let office = office(&app, &platform).await;
    let mut form = draft("Libur bersama");
    form["publish_at"] = json!("2026-12-14T02:30:00.000Z");
    office.sari.post(&app, "/announcements", form).await.assert_redirect();
    let id = newest(&app, &office.sari).await["id"].as_u64().unwrap();
    office
        .sari
        .delete(&app, &format!("/announcements/{id}"))
        .await
        .assert_redirect();

    app.travel_to("2026-12-14T02:31:00Z".parse::<Timestamp>().unwrap());
    app.command("announcements:publish-due").await.assert_successful();

    assert!(office.budi.list(&app, "/announcements", "mine").await.is_empty());
    assert_eq!(newest(&app, &office.sari).await["status"], "withdrawn");
}

/// An announcement is for a department, not for the word it was called when written.
#[laravel::test(app = create)]
async fn an_announcement_still_reaches_its_department_after_a_rename(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    office
        .sari
        .post(&app, "/announcements", draft("Libur bersama"))
        .await
        .assert_redirect();
    let published = managed(&app, &office.sari).await[0]["id"].as_u64().unwrap();
    office
        .sari
        .post(&app, &format!("/announcements/{published}/publish"), json!({}))
        .await
        .assert_redirect();
    office
        .sari
        .post(&app, "/announcements", draft("Jadwal piket"))
        .await
        .assert_redirect();
    let drafted = managed(&app, &office.sari).await[0]["id"].as_u64().unwrap();

    common::in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        let actor = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        let it = Department::first_where(Department::code.eq("IT"))
            .await
            .unwrap()
            .unwrap();
        let details = DepartmentDetails {
            code: "IT".to_owned(),
            name: "Teknologi Informasi".to_owned(),
            parent_id: None,
            head_employee_id: None,
        };
        manage_structure::save_department(&ports(), &tenant, &actor, Some(it.id), details)
            .await
            .unwrap()
            .unwrap();
    })
    .await;

    assert_eq!(office.budi.list(&app, "/announcements", "mine").await.len(), 1);
    office
        .sari
        .post(&app, &format!("/announcements/{drafted}/publish"), json!({}))
        .await
        .assert_redirect();
    assert_eq!(office.budi.list(&app, "/announcements", "mine").await.len(), 2);
    assert!(office.citra.list(&app, "/announcements", "mine").await.is_empty());
    for kept in managed(&app, &office.sari).await {
        assert_eq!(kept["department"], "Teknologi Informasi", "{kept}");
    }
}
