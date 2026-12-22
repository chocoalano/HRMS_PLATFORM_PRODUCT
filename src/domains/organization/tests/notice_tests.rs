//! Whoever may decide a reporting line is told it waits.

use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

use super::common::{HR, Person, employee};
use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::domains::organization::records::ReportingLine;
use crate::shared::auth::User;
use crate::shared::notifications::InAppNotification;
use crate::testing::fixtures::workforce::waits_at_most;
use crate::testing::fixtures::{self as common, create, platform};

async fn told(sub: &str) -> Vec<InAppNotification> {
    let sub = sub.to_owned();
    common::in_tenant("maju-jaya", async || {
        InAppNotification::query()
            .filter(InAppNotification::user_sub.eq(sub))
            .get()
            .await
            .unwrap()
    })
    .await
}

async fn line() -> u64 {
    common::in_tenant("maju-jaya", async || {
        ReportingLine::query()
            .order_by(ReportingLine::id.desc())
            .first()
            .await
            .unwrap()
            .unwrap()
            .id
    })
    .await
}

async fn propose(app: &Application, budi: &Person, employee: u64, manager: u64) {
    let today = crate::shared::tenancy::today().to_string();
    budi.post(
        app,
        "/organization/reporting-lines",
        &[
            ("employee_id", &employee.to_string()),
            ("manager_id", &manager.to_string()),
            ("kind", "primary"),
            ("effective_from", &today),
            ("reason", "Susunan tim baru"),
        ],
    )
    .await
    .assert_redirect();
}

#[laravel::test(app = create)]
async fn whoever_may_decide_is_told_of_a_line_waiting_until_it_is_decided(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let budi = Person::with(&app, &platform, "sub-budi", &HR).await;
    let sari = Person::with(&app, &platform, "sub-sari", &HR).await;
    let andi = employee("E-1", "Andi", EmployeeStatus::Active).await;
    let bela = employee("E-2", "Bela", EmployeeStatus::Active).await;

    propose(&app, &budi, andi.id, bela.id).await;

    let hers = told("sub-sari").await;
    assert_eq!(hers.len(), 1);
    assert!(hers[0].title.contains("Andi (E-1)"), "{}", hers[0].title);
    assert_eq!(hers[0].link.as_deref(), Some("/employment-approvals"));
    assert!(told("sub-budi").await.is_empty());

    let id = line().await;
    sari.put(
        &app,
        &format!("/organization/reporting-line-decisions/{id}"),
        &[("decision", "approve")],
    )
    .await
    .assert_redirect();
    assert!(told("sub-sari").await[0].read_at.is_some());
}

#[laravel::test(app = create)]
async fn the_person_a_line_is_about_is_not_told(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let budi = Person::with(&app, &platform, "sub-budi", &HR).await;
    let _sari = Person::with(&app, &platform, "sub-sari", &HR).await;
    let andi = employee("E-1", "Andi", EmployeeStatus::Active).await;
    let bela = employee("E-2", "Bela", EmployeeStatus::Active).await;
    let id = andi.id;
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        update!(Employee::query().filter(Employee::id.eq(id)) {
            user_id: Some(user.id),
        })
        .await
        .unwrap();
    })
    .await;

    propose(&app, &budi, andi.id, bela.id).await;

    assert!(told("sub-sari").await.is_empty());
}

#[laravel::test(app = create)]
async fn a_line_left_too_long_is_brought_up_again(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let budi = Person::with(&app, &platform, "sub-budi", &HR).await;
    let _sari = Person::with(&app, &platform, "sub-sari", &HR).await;
    let andi = employee("E-1", "Andi", EmployeeStatus::Active).await;
    let bela = employee("E-2", "Bela", EmployeeStatus::Active).await;
    waits_at_most("reporting_line", 1).await;
    propose(&app, &budi, andi.id, bela.id).await;

    app.travel(2.hours());
    app.command("organization:chase").await.assert_successful();

    let hers = told("sub-sari").await;
    assert!(
        hers.iter().any(|one| one.title.starts_with("Lewat batas waktu:")),
        "{}",
        hers.len()
    );
}
