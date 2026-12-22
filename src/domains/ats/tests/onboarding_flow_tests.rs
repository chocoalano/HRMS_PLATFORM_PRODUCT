//! The first-day checklist over HTTP: who sees which task, what waits for what, what has to be
//! handed in, and what is chased when it is late.

use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::conversion_flow_tests::{converted, converter, employees, hired, record};
use super::offer_flow_tests::Offering;
use super::pipeline_flow_tests::{Office, office, page, trail};
use super::retention_flow_tests::sign_in_again;
use crate::domains::ats::manage_onboarding::{self, Finishing, Worker};
use crate::domains::ats::ports;
use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::domains::organization::records::Department;
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::testing::fixtures::workforce::{Person, tenant, told_to};
use crate::testing::fixtures::{create, in_tenant, platform, tenant_id};

const PDF: &[u8] = b"%PDF-1.4\n1 0 obj\n<<>>\nendobj\ntrailer\n<<>>\n%%EOF\n";

async fn employee_id(number: &str) -> u64 {
    employees()
        .await
        .into_iter()
        .find(|one| one.employee_number == number)
        .expect("the employee")
        .id
}

/// Siti, accepted and on the hired stage, and Sari to make her an employee.
///
/// Boxed wherever it is called: a debug build's test thread has no room for one future holding
/// all of a flow.
async fn begin(app: &Application, platform: &FakePlatform) -> (Office, Offering, Person) {
    let office = office(app, platform).await;
    let set = hired(app, &office, 1).await;
    let hr = converter(app, platform).await;

    (office, set, hr)
}

/// Eko, of the technical team.
async fn technician(app: &Application, platform: &FakePlatform) -> Person {
    Person::with(
        app,
        platform,
        "sub-eko",
        &[permission::ONBOARDING_WORK, permission::SELF_VIEW],
    )
    .await
}

/// A template as the page posts it, which is JSON.
fn saving(app: &Application, who: &Person, mut body: Value) -> TestRequest {
    body["tenant"] = json!(tenant_id("maju-jaya"));
    app.post("/ats/onboarding-templates")
        .with_cookies_from(&who.cookies)
        .from("/dashboard")
        .header("x-inertia", "true")
        .header("accept", "text/html, application/xhtml+xml")
        .json(body)
}

fn item(title: &str, group: &str, kind: &str, due_days: i32, owner: Option<u64>) -> Value {
    json!({
        "title": title,
        "group": group,
        "kind": kind,
        "due_days": due_days,
        "owner_employee_id": owner,
        "requires_evidence": false,
        "depends_on": [],
    })
}

/// Email, then a laptop that waits for it and needs proof, both Eko's; orientation is nobody's yet.
fn technical(owner: u64) -> Value {
    let mut laptop = item("Siapkan laptop", "it", "laptop", -1, Some(owner));
    laptop["requires_evidence"] = json!(true);
    laptop["depends_on"] = json!([1]);

    json!({
        "name": "Templat IT",
        "items": [
            item("Buat email", "it", "email", -3, Some(owner)),
            laptop,
            item("Orientasi", "hr", "orientation", 0, None),
        ],
    })
}

/// What a page says was wrong with the last thing sent.
async fn said(app: &Application, who: &Person, field: &str) -> String {
    let answer = who.get(app, "/ats/onboarding-tasks").await;
    let errors = answer.assert_inertia().prop("errors").cloned().unwrap_or_default();

    errors[field]
        .as_str()
        .unwrap_or_else(|| panic!("no error on {field}: {errors}"))
        .to_owned()
}

async fn tasks(app: &Application, who: &Person) -> Vec<Value> {
    who.list(app, "/ats/onboarding-tasks", "tasks").await
}

fn titled<'a>(tasks: &'a [Value], title: &str) -> &'a Value {
    tasks
        .iter()
        .find(|task| task["title"] == title)
        .unwrap_or_else(|| panic!("no task {title} in {tasks:?}"))
}

fn completion(task: &Value) -> String {
    format!("/ats/onboarding-tasks/{}/completion", task["id"])
}

#[laravel::test(app = create)]
async fn a_task_waits_for_what_it_needs_and_each_owner_sees_only_their_own(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let (office, set, hr) = Box::pin(begin(&app, &platform)).await;
    let eko = technician(&app, &platform).await;
    let eko_id = employee_id("E-4").await;

    saving(&app, &hr, technical(eko_id)).await.assert_redirect();
    let conversion = converted(&app, &hr, set.application, &record("E-100")).await;

    let mine = tasks(&app, &eko).await;
    assert_eq!(mine.len(), 2);
    let laptop = titled(&mine, "Siapkan laptop");
    assert_eq!(laptop["waiting"], json!(["Buat email"]));
    assert_eq!(laptop["due_on"], "2027-01-03");
    assert_eq!(laptop["employee"], "Siti Aminah");

    eko.post(&app, &completion(laptop), json!({})).await.assert_redirect();
    assert!(said(&app, &eko, "action").await.contains("prasyarat"));

    eko.post(
        &app,
        &completion(titled(&mine, "Buat email")),
        json!({"note": "siti@kantor.test"}),
    )
    .await
    .assert_redirect_back_without_errors();
    eko.post(&app, &completion(laptop), json!({})).await.assert_redirect();
    assert!(said(&app, &eko, "file").await.contains("bukti"));
    eko.upload(
        &app,
        &completion(laptop),
        json!({}),
        "file",
        Attachment::from_data(PDF.to_vec(), "serah-terima.pdf"),
    )
    .await
    .assert_redirect_back_without_errors();

    let mine = tasks(&app, &eko).await;
    assert!(mine.iter().all(|task| task["done"] == true));
    assert_eq!(titled(&mine, "Siapkan laptop")["evidence_name"], "serah-terima.pdf");
    assert_eq!(titled(&mine, "Buat email")["note"], "siti@kantor.test");

    Box::pin(others_reach_nothing(
        &app,
        &office,
        &hr,
        &eko,
        conversion,
        laptop["id"].clone(),
    ))
    .await;
}

async fn others_reach_nothing(
    app: &Application,
    office: &Office,
    hr: &Person,
    eko: &Person,
    conversion: u64,
    laptop: Value,
) {
    let detail = format!("/ats/onboarding/{conversion}");
    let eko_id = employee_id("E-4").await;
    let proof = format!("/ats/onboarding-tasks/{laptop}/evidence");
    eko.get(app, &proof).await.assert_ok();
    // Listed in the access log, under whose file it was.
    assert_eq!(trail("ats.onboarding_evidence_viewed").await, 1);
    assert_eq!(trail("ats.onboarding_task_completed").await, 2);

    // Recruitment's pages and other people's tasks are not Eko's.
    eko.get(app, "/ats/onboarding").await.assert_forbidden();
    eko.get(app, &detail).await.assert_forbidden();
    eko.get(app, "/ats/onboarding-templates").await.assert_forbidden();
    let all = page(app, hr, &detail, "tasks").await;
    let all = all.as_array().unwrap();
    assert_eq!(all.len(), 3);
    let orientation = titled(all, "Orientasi");
    eko.post(app, &completion(orientation), json!({}))
        .await
        .assert_not_found();
    eko.put(
        app,
        &format!("/ats/onboarding-tasks/{}/owner", orientation["id"]),
        json!({"owner_employee_id": eko_id}),
    )
    .await
    .assert_forbidden();

    // Someone with no part in onboarding has no tasks, and reaches nobody else's by number.
    assert!(tasks(app, &office.asker).await.is_empty());
    office.asker.get(app, &proof).await.assert_not_found();
    office
        .asker
        .post(app, &completion(orientation), json!({}))
        .await
        .assert_not_found();

    let board = page(app, hr, "/ats/onboarding", "rows").await;
    assert_eq!(board[0]["email"], "done");
    assert_eq!(board[0]["laptop"], "done");
    assert_eq!(board[0]["orientation"], "open");
    assert_eq!(board[0]["access_card"], "missing");
    assert_eq!(board[0]["done"], 2);
    assert_eq!(board[0]["total"], 3);
}

#[laravel::test(app = create)]
async fn hr_gives_a_task_away_and_finishes_for_someone_who_cannot_sign_in_yet(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let (_office, set, hr) = Box::pin(begin(&app, &platform)).await;
    let eko = technician(&app, &platform).await;
    let eko_id = employee_id("E-4").await;
    let fina_id = employee_id("E-5").await;

    let conversion = converted(&app, &hr, set.application, &record("E-100")).await;
    let detail = format!("/ats/onboarding/{conversion}");
    let all = page(&app, &hr, &detail, "tasks").await;
    let all = all.as_array().unwrap().clone();
    assert_eq!(all.len(), 6);
    let email = titled(&all, "Buat akun email kantor");
    let owner = format!("/ats/onboarding-tasks/{}/owner", email["id"]);

    // Technical work goes only to someone who may do it.
    hr.put(&app, &owner, json!({"owner_employee_id": fina_id}))
        .await
        .assert_redirect();
    assert!(said(&app, &hr, "owner_employee_id").await.contains("boleh"));
    hr.put(&app, &owner, json!({"owner_employee_id": eko_id}))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(tasks(&app, &eko).await.len(), 1);
    assert_eq!(trail("ats.onboarding_task_assigned").await, 1);

    let papers = all.iter().find(|task| task["group"] == "employee").unwrap();
    hr.upload(
        &app,
        &completion(papers),
        json!({}),
        "file",
        Attachment::from_data(PDF.to_vec(), "ktp.pdf"),
    )
    .await
    .assert_redirect_back_without_errors();
    let after = page(&app, &hr, &detail, "tasks").await;
    assert_eq!(
        titled(after.as_array().unwrap(), papers["title"].as_str().unwrap())["done"],
        true
    );

    Box::pin(starting_early(&app, &hr, detail)).await;
}

async fn starting_early(app: &Application, hr: &Person, detail: String) {
    // Too early to be asked to sign in.
    hr.post(app, &format!("{detail}/invitation"), json!({}))
        .await
        .assert_redirect();
    assert!(said(app, hr, "action").await.contains("seminggu"));

    hr.post(app, &format!("{detail}/activation"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    let new = employees().await.pop().unwrap();
    assert_eq!(new.status, EmployeeStatus::Active);
    assert_eq!(new.hire_date, Some("2026-12-14".parse().unwrap()));
    hr.post(app, &format!("{detail}/activation"), json!({}))
        .await
        .assert_redirect();
    assert!(said(app, hr, "action").await.contains("tidak sedang menunggu"));
}

#[laravel::test(app = create)]
async fn a_department_has_its_own_checklist_and_a_template_cannot_wait_on_itself(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let (office, set, hr) = Box::pin(begin(&app, &platform)).await;
    let department = in_tenant("maju-jaya", async || {
        create!(Department {
            tenant_id: tenant().await.id,
            code: "OPS",
            name: "Operasional",
        })
        .await
        .unwrap()
        .id
    })
    .await;

    let mut circle = technical(employee_id("E-4").await);
    circle["items"][0]["depends_on"] = json!([2]);
    saving(&app, &hr, circle)
        .await
        .assert_status(422)
        .assert_see("melingkar");
    // Templates are recruitment's keeper's.
    saving(&app, &office.recruiter, technical(1)).await.assert_forbidden();

    let usual = json!({"name": "Umum", "items": [item("Sambutan", "hr", "other", 0, None)]});
    saving(&app, &hr, usual).await.assert_redirect();
    let own = json!({
        "name": "Operasional",
        "department_id": department,
        "items": [item("Seragam", "ga", "other", -1, None)],
    });
    saving(&app, &hr, own).await.assert_redirect();
    let templates = page(&app, &hr, "/ats/onboarding-templates", "templates").await;
    let names: Vec<&str> = templates
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.contains(&"Umum") && names.contains(&"Operasional"));

    let mut form = record("E-100");
    form["department"] = json!("Operasional");
    let conversion = converted(&app, &hr, set.application, &form).await;
    let made = page(&app, &hr, &format!("/ats/onboarding/{conversion}"), "tasks").await;
    let made = made.as_array().unwrap();
    assert_eq!(made.len(), 1);
    assert_eq!(made[0]["title"], "Seragam");

    // Removing it leaves what was already made of it.
    let id = templates
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == "Operasional")
        .unwrap()["id"]
        .clone();
    hr.delete(&app, &format!("/ats/onboarding-templates/{id}"))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(trail("ats.onboarding_template_saved").await, 2);
    assert_eq!(trail("ats.onboarding_template_removed").await, 1);
}

#[laravel::test(app = create)]
async fn what_is_due_is_reminded_once_and_what_is_late_goes_to_hr_once(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let (_office, set, hr) = Box::pin(begin(&app, &platform)).await;
    technician(&app, &platform).await;
    saving(&app, &hr, technical(employee_id("E-4").await))
        .await
        .assert_redirect();
    converted(&app, &hr, set.application, &record("E-100")).await;

    // Three days before the first task is due, nothing is said.
    app.command("ats:onboarding-due").await.assert_successful();
    assert_eq!(trail("ats.onboarding_task_escalated").await, 0);
    // 3 January: the email is late, the laptop due today and orientation tomorrow.
    app.travel_to("2027-01-02T18:00:00Z".parse::<Timestamp>().unwrap());
    app.command("ats:onboarding-due").await.assert_successful();
    app.command("ats:onboarding-due").await.assert_successful();
    assert_eq!(trail("ats.onboarding_task_escalated").await, 1);
    in_tenant("maju-jaya", async || {
        let tasks = crate::domains::ats::records::OnboardingTask::query()
            .get()
            .await
            .unwrap();
        assert_eq!(tasks.iter().filter(|task| task.escalated_on.is_some()).count(), 1);
        assert_eq!(tasks.iter().filter(|task| task.reminded_on.is_some()).count(), 2);
    })
    .await;
}

async fn onboarding_run(app: &Application, at: &str) {
    app.travel_to(at.parse::<Timestamp>().unwrap());
    app.command("ats:onboarding-due").await.assert_successful();
}

/// HR ends the employment of someone who never showed up.
#[laravel::test(app = create)]
async fn nothing_is_left_to_do_for_a_new_employee_who_has_left(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let (_office, set, hr) = Box::pin(begin(&app, &platform)).await;
    technician(&app, &platform).await;
    saving(&app, &hr, technical(employee_id("E-4").await))
        .await
        .assert_redirect();
    converted(&app, &hr, set.application, &record("E-100")).await;
    let gone = employee_id("E-100").await;
    in_tenant("maju-jaya", async || {
        laravel::model::update!(Employee::query().filter(Employee::id.eq(gone)) {
            status: EmployeeStatus::Terminated,
        })
        .await
        .unwrap();
    })
    .await;

    let (_, hr) = sign_in_again(&app, &platform, "2027-01-10T02:00:00Z").await;
    let report = page(&app, &hr, "/ats/reports", "report").await;
    assert_eq!(report["late_tasks"], json!([]));
    assert_eq!(report["first_day"]["hires"], 0);
    let eko = technician(&app, &platform).await;
    assert!(tasks(&app, &eko).await.is_empty());
}

#[laravel::test(app = create)]
async fn a_late_notice_is_read_once_the_task_is_done(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let (_office, set, hr) = Box::pin(begin(&app, &platform)).await;
    technician(&app, &platform).await;
    saving(&app, &hr, technical(employee_id("E-4").await))
        .await
        .assert_redirect();
    converted(&app, &hr, set.application, &record("E-100")).await;
    // 3 January: the email is late.
    onboarding_run(&app, "2027-01-02T18:00:00Z").await;
    let late = |told: Vec<(String, bool)>| -> Vec<bool> {
        told.into_iter()
            .filter(|one| one.0.starts_with("Terlambat: Buat email"))
            .map(|one| one.1)
            .collect()
    };
    assert_eq!(late(told_to("sub-eko").await), [false]);
    assert_eq!(late(told_to("sub-sari").await), [false]);

    let eko = technician(&app, &platform).await;
    let mine = tasks(&app, &eko).await;
    eko.post(&app, &completion(titled(&mine, "Buat email")), json!({}))
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(late(told_to("sub-eko").await), [true]);
    assert_eq!(late(told_to("sub-sari").await), [true]);
}

#[laravel::test(app = create)]
async fn whoever_is_given_a_task_is_told_and_chased_even_if_told_before(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let (_office, set, hr) = Box::pin(begin(&app, &platform)).await;
    technician(&app, &platform).await;
    let fina = Person::with(
        &app,
        &platform,
        "sub-fina",
        &[permission::ONBOARDING_WORK, permission::SELF_VIEW],
    )
    .await;
    let (eko_id, fina_id) = (employee_id("E-4").await, employee_id("E-5").await);
    let conversion = converted(&app, &hr, set.application, &record("E-100")).await;
    let all = page(&app, &hr, &format!("/ats/onboarding/{conversion}"), "tasks").await;
    let technical: Vec<Value> = all
        .as_array()
        .unwrap()
        .iter()
        .filter(|one| one["group"] == "it")
        .cloned()
        .collect();
    assert!(technical.len() >= 2, "{all}");
    let give = async |task: &Value, to: u64| {
        hr.put(
            &app,
            &format!("/ats/onboarding-tasks/{}/owner", task["id"]),
            json!({ "owner_employee_id": to }),
        )
        .await
        .assert_redirect_back_without_errors();
    };
    let given = async |sub: &str| {
        told_to(sub)
            .await
            .into_iter()
            .filter(|one| one.0.starts_with("Tugas onboarding"))
            .count()
    };

    give(&technical[0], eko_id).await;
    give(&technical[1], eko_id).await;
    assert_eq!(given("sub-eko").await, 2);

    // The day before it is due its owner is reminded; a new owner is reminded in their turn.
    let due: laravel::time::civil::Date = technical[0]["due_on"].as_str().unwrap().parse().unwrap();
    let eve = format!("{}T00:30:00Z", due.yesterday().unwrap());
    onboarding_run(&app, &eve).await;
    let reminded = async |sub: &str| {
        told_to(sub)
            .await
            .into_iter()
            .filter(|one| one.0.contains(technical[0]["title"].as_str().unwrap()) && one.0.contains("jatuh tempo"))
            .count()
    };
    assert_eq!(reminded("sub-eko").await, 1);
    let (_, hr) = sign_in_again(&app, &platform, &eve).await;
    let give = async |task: &Value, to: u64| {
        hr.put(
            &app,
            &format!("/ats/onboarding-tasks/{}/owner", task["id"]),
            json!({ "owner_employee_id": to }),
        )
        .await
        .assert_redirect_back_without_errors();
    };
    give(&technical[0], fina_id).await;
    onboarding_run(&app, &eve).await;
    assert_eq!(reminded("sub-fina").await, 1, "{:?}", told_to(fina.sub).await);

    // Given back, its first owner is told again.
    give(&technical[0], eko_id).await;
    assert_eq!(given("sub-eko").await, 3);
}

/// Commits what the connection in use has written, and leaves it as the test expects it: in a
/// transaction, at the savepoint each checkout of it starts from.
async fn commit() {
    db::query!("COMMIT; BEGIN; SAVEPOINT laravel_checkout")
        .unprepared()
        .await
        .unwrap();
}

/// The owner and HR press the button at the same moment.
#[laravel::test(app = create)]
async fn two_completions_at_once_finish_the_task_once(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let (_office, set, hr) = Box::pin(begin(&app, &platform)).await;
    let conversion = converted(&app, &hr, set.application, &record("E-100")).await;
    let all = page(&app, &hr, &format!("/ats/onboarding/{conversion}"), "tasks").await;
    let id = all
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["group"] == "it")
        .expect("technical work")["id"]
        .as_u64()
        .unwrap();
    let maju = tenant().await;
    let sari = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
    let worker = Worker {
        employee_id: None,
        holds_work: false,
        manages: true,
    };

    // A test keeps each connection in a transaction it never commits. The setup is committed here, so
    // that two further connections see it and the two are really apart. The databases are the test's
    // own and are dropped after it.
    let signed_in: Option<String> = in_tenant("maju-jaya", async || {
        commit().await;
        db::query!("SELECT concat_ws(' ', current_database(), current_user)")
            .scalar()
            .await
            .unwrap()
    })
    .await;
    let signed_in = signed_in.expect("who the tenant's connection is");
    let (database, role) = signed_in.split_once(' ').unwrap();
    let mut url = crate::testing::server();
    url.set_path(database);
    url.set_username(role).unwrap();
    url.set_password(Some(crate::testing::SHARED_PASSWORD)).unwrap();
    for connection in ["owner", "keeper"] {
        db::manager().add_connection(
            connection.to_owned(),
            ConnectionConfig::new(url.as_str())
                .max_connections(1)
                .initialize("SET search_path TO hrms"),
        );
    }

    let finish = async || {
        let finishing = Finishing {
            note: None,
            evidence: None,
        };
        Box::pin(manage_onboarding::complete(
            &ports(),
            &maju,
            &sari,
            &worker,
            id,
            finishing,
        ))
        .await
        .unwrap()
    };
    let written = tokio::sync::Semaphore::new(0);
    let first = db::using_connection(
        "owner".to_owned(),
        Box::pin(async {
            let done = finish().await;
            written.add_permits(1);
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            commit().await;

            done
        }),
    );
    let second = db::using_connection(
        "keeper".to_owned(),
        Box::pin(async {
            written.acquire().await.unwrap().forget();
            let done = finish().await;
            commit().await;

            done
        }),
    );
    let (first, second) = tokio::join!(first, second);

    assert_eq!((first, second), (Ok(()), Ok(())));
    assert_eq!(trail("ats.onboarding_task_completed").await, 1);
}
