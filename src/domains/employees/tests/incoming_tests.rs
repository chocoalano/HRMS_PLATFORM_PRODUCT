//! Records that wait for their first day: who may make them, what leaves them out until then, and
//! how the day comes.

use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::employees::records::{Employee, EmploymentChange};
use crate::domains::employees::{
    EmployeeStatus, HistoryRepository as _, HistorySource, Ports as _, manage_access, ports, start_incoming,
};
use crate::domains::organization::{self, People as _, Ports as _};
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::events::OutboxEvent;
use crate::shared::tenancy::{self, TenantScope};
use crate::testing::fixtures::workforce::{Person, tenant};
use crate::testing::fixtures::{create, in_tenant, platform, tenant_id};

async fn hr(app: &Application, platform: &FakePlatform) -> Person {
    Person::with(
        app,
        platform,
        "sub-budi",
        &[
            permission::EMPLOYEES_VIEW,
            permission::EMPLOYEES_CREATE,
            permission::EMPLOYEES_UPDATE,
        ],
    )
    .await
}

fn in_days(days: i64) -> Date {
    tenancy::today().checked_add(days.days()).unwrap()
}

fn record(number: &str, status: &str, hired: Date) -> Value {
    json!({
        "employee_number": number,
        "full_name": "Calon Baru",
        "email": format!("{}@example.test", number.to_lowercase()),
        "status": status,
        "hire_date": hired.to_string(),
    })
}

async fn found(number: &str) -> Option<Employee> {
    let number = number.to_owned();
    in_tenant("maju-jaya", async || {
        Employee::first_where(Employee::employee_number.eq(number))
            .await
            .unwrap()
    })
    .await
}

async fn counts(app: &Application, hr: &Person) -> Value {
    let response = hr.get(app, "/employees").await;
    response.assert_ok().assert_inertia().prop("counts").cloned().unwrap()
}

#[laravel::test(app = create)]
async fn a_record_that_waits_is_counted_apart_until_its_day(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    let before = counts(&app, &hr).await;

    hr.post(&app, "/employees", record("E-900", "incoming", in_days(20)))
        .await
        .assert_redirect();

    let after = counts(&app, &hr).await;
    assert_eq!(after["all"], before["all"]);
    assert_eq!(after["active"], before["active"]);
    assert_eq!(after["incoming"], 1);

    let id = found("E-900").await.unwrap().id;
    let maju = tenant().await;
    let (person, invitable) = in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&maju);
        let people = organization::ports().people().all(scope).await.unwrap();
        let invitable = manage_access::waiting(&ports(), scope, 100).await.unwrap();

        (
            people.into_iter().find(|person| person.id == id).unwrap(),
            invitable.iter().any(|employee| employee.id == id),
        )
    })
    .await;
    assert!(person.incoming);
    assert!(!person.here());
    assert!(!invitable, "not before the week of their first day");

    app.command("employees:start").await.assert_successful();
    assert_eq!(found("E-900").await.unwrap().status, EmployeeStatus::Incoming);
}

#[laravel::test(app = create)]
async fn the_first_day_cannot_be_in_the_past_and_nobody_goes_back_to_waiting(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;

    hr.post(&app, "/employees", record("E-901", "incoming", in_days(-1)))
        .await
        .assert_invalid_messages(&[("hire_date", "hari ini atau sesudahnya")]);
    assert!(found("E-901").await.is_none());

    hr.post(&app, "/employees", record("E-902", "active", in_days(-30)))
        .await
        .assert_redirect();
    let id = found("E-902").await.unwrap().id;
    let mut back = record("E-902", "incoming", in_days(5));
    back["reason"] = json!("Salah status");
    hr.put(&app, &format!("/employees/{id}"), back)
        .await
        .assert_invalid_messages(&[("status", "tidak dapat dikembalikan")]);
    assert_eq!(found("E-902").await.unwrap().status, EmployeeStatus::Active);
}

#[laravel::test(app = create)]
async fn the_day_comes_on_the_companys_clock_and_is_kept_in_the_history(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    let start = in_days(3);
    hr.post(&app, "/employees", record("E-903", "incoming", start))
        .await
        .assert_redirect();
    let id = found("E-903").await.unwrap().id;

    // A few minutes past midnight in Jakarta, when it is still the day before in UTC.
    let at = start.at(0, 5, 0, 0).in_tz("Asia/Jakarta").unwrap().timestamp();
    app.travel_to(at);
    app.command("employees:start").await.assert_successful();

    let started = found("E-903").await.unwrap();
    assert_eq!(started.status, EmployeeStatus::Active);
    assert_eq!(started.hire_date, Some(start));
    let maju = tenant().await;
    let history = in_tenant("maju-jaya", async || {
        ports().history().of_employee(TenantScope::of(&maju), id).await.unwrap()
    })
    .await;
    let note = format!("{history:?}");
    assert!(note.contains("Mulai bekerja"), "{note}");
    assert!(note.contains(&format!("{:?}", HistorySource::System)), "{note}");
}

/// Nobody was employed, so nobody's employment ended.
#[laravel::test(app = create)]
async fn deleting_someone_who_never_started_tells_nobody_they_were_terminated(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(
        &app,
        &platform,
        "sub-budi",
        &[permission::EMPLOYEES_CREATE, permission::EMPLOYEES_DELETE],
    )
    .await;
    hr.post(&app, "/employees", record("E-904", "incoming", in_days(20)))
        .await
        .assert_redirect();
    let id = found("E-904").await.unwrap().id;

    app.delete(format!("/employees/{id}"))
        .with_cookies_from(&hr.cookies)
        .form([("tenant", tenant_id("maju-jaya")), ("reason", "Batal bergabung")])
        .await
        .assert_redirect()
        .assert_session_missing("errors");

    let told: Vec<String> = in_tenant("maju-jaya", async || {
        OutboxEvent::query()
            .order_by(OutboxEvent::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|event| event.name)
            .collect()
    })
    .await;
    assert_eq!(told, ["hrms.employee.created.v1", "hrms.employee.updated.v1"]);
}

/// Started ahead of the planned day, their first agreement starts with them.
#[laravel::test(app = create)]
async fn starting_early_brings_the_first_agreement_along(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    let mut new = record("E-905", "incoming", in_days(20));
    new["employment_type"] = json!("contract");
    new["contract_end"] = json!(in_days(200).to_string());
    hr.post(&app, "/employees", new)
        .await
        .assert_redirect()
        .assert_session_missing("errors");
    let id = found("E-905").await.unwrap().id;
    let maju = tenant().await;

    in_tenant("maju-jaya", async || {
        let actor = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        assert!(start_incoming::now(&ports(), &maju, Some(&actor), id).await.unwrap());
    })
    .await;

    let agreement = in_tenant("maju-jaya", async || {
        EmploymentChange::first_where(EmploymentChange::employee_id.eq(id))
            .await
            .unwrap()
            .expect("the first agreement")
    })
    .await;
    assert_eq!(agreement.effective_date, tenancy::today());
    assert!(agreement.applied_at.is_some());
}
