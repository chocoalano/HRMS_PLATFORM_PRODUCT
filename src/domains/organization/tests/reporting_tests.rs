//! Proposing who reports to whom, and a second person deciding it.

use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use sso_sas::testing::FakePlatform;

use super::common::{HR, Person, employee, entries, events, local_tenant};
use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::domains::organization::{Approval, ReportingLine, manage_reporting, ports};
use crate::shared::auth::User;
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::{self as common, create, platform};

fn day(from_today: i64) -> String {
    let today: Date = crate::shared::tenancy::today();

    today.checked_add(from_today.days()).unwrap().to_string()
}

/// Budi proposes and Sari decides.
struct Office {
    budi: Person,
    sari: Person,
    people: Vec<Employee>,
}

impl Office {
    async fn open(app: &Application, platform: &FakePlatform) -> Self {
        let budi = Person::with(app, platform, "sub-budi", &HR).await;
        let sari = Person::with(app, platform, "sub-sari", &HR).await;
        let mut people = Vec::new();
        for (number, name) in [("E-1", "Andi"), ("E-2", "Bela"), ("E-3", "Citra")] {
            people.push(employee(number, name, EmployeeStatus::Active).await);
        }

        Self { budi, sari, people }
    }

    fn id(&self, at: usize) -> String {
        self.people[at].id.to_string()
    }

    async fn propose(&self, app: &Application, employee: usize, manager: usize, from: &str) -> TestResponse {
        self.budi
            .post(
                app,
                "/organization/reporting-lines",
                &[
                    ("employee_id", &self.id(employee)),
                    ("manager_id", &self.id(manager)),
                    ("kind", "primary"),
                    ("effective_from", from),
                    ("reason", "Susunan tim baru"),
                ],
            )
            .await
    }

    async fn decide(&self, app: &Application, by: &Person, line: u64, decision: &str) -> TestResponse {
        by.put(
            app,
            &format!("/organization/reporting-line-decisions/{line}"),
            &[("decision", decision), ("note", "Sudah diperiksa")],
        )
        .await
    }

    async fn lines(&self) -> Vec<ReportingLine> {
        common::in_tenant("maju-jaya", async || {
            manage_reporting::lines(&ports(), TenantScope::of(&local_tenant().await))
                .await
                .unwrap()
        })
        .await
    }
}

#[laravel::test(app = create)]
async fn a_line_waits_for_a_second_person_and_then_replaces_the_old_one(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;

    office.propose(&app, 0, 1, &day(-30)).await.assert_redirect();
    let first = office.lines().await.remove(0);
    assert_eq!(first.approval, Approval::Pending);
    office
        .decide(&app, &office.budi, first.id, "approve")
        .await
        .assert_redirect_back_with_errors(&["decision"]);
    office
        .decide(&app, &office.sari, first.id, "approve")
        .await
        .assert_redirect();
    office
        .decide(&app, &office.sari, first.id, "reject")
        .await
        .assert_redirect_back_with_errors(&["decision"]);

    office.propose(&app, 0, 2, &day(10)).await.assert_redirect();
    let second = office.lines().await.pop().unwrap();
    office
        .decide(&app, &office.sari, second.id, "approve")
        .await
        .assert_redirect();

    let lines = office.lines().await;
    let old = lines.iter().find(|line| line.id == first.id).unwrap();
    assert_eq!(old.effective_to.map(|day| day.to_string()), Some(day(9)));
    assert_eq!(entries("organization.line_approved").await.len(), 2);
    assert_eq!(events("hrms.organization.reporting_line_changed.v1").await.len(), 2);
}

#[laravel::test(app = create)]
async fn two_lines_that_would_close_a_circle_are_not_both_approved(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;

    office.propose(&app, 0, 1, &day(0)).await.assert_redirect();
    office.propose(&app, 1, 0, &day(0)).await.assert_redirect();
    let lines = office.lines().await;
    office
        .decide(&app, &office.sari, lines[0].id, "approve")
        .await
        .assert_redirect();
    office
        .decide(&app, &office.sari, lines[1].id, "approve")
        .await
        .assert_redirect_back_with_errors(&["decision"]);

    // And once one stands, the other is refused already when proposed.
    office
        .propose(&app, 1, 0, &day(0))
        .await
        .assert_redirect_back_with_errors(&["manager_id"]);
    office
        .propose(&app, 2, 2, &day(0))
        .await
        .assert_redirect_back_with_errors(&["manager_id"]);
}

#[laravel::test(app = create)]
async fn a_delegation_is_one_at_a_time_and_to_someone_else(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let delegate = async |delegate: usize, from: &str, to: &str| {
        office
            .budi
            .post(
                &app,
                "/organization/delegations",
                &[
                    ("manager_id", &office.id(0)),
                    ("delegate_id", &office.id(delegate)),
                    ("starts_on", from),
                    ("ends_on", to),
                    ("reason", "Cuti"),
                ],
            )
            .await
    };

    delegate(0, &day(1), &day(5))
        .await
        .assert_redirect_back_with_errors(&["delegate_id"]);
    delegate(1, &day(5), &day(1))
        .await
        .assert_redirect_back_with_errors(&["ends_on"]);
    delegate(1, &day(1), &day(5)).await.assert_redirect();
    delegate(2, &day(5), &day(9))
        .await
        .assert_redirect_back_with_errors(&["starts_on"]);
    delegate(2, &day(6), &day(9)).await.assert_redirect();
    assert_eq!(entries("organization.delegated").await.len(), 2);
}

#[laravel::test(app = create)]
async fn a_turned_down_proposal_reports_to_nobody(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;

    office.propose(&app, 0, 1, &day(0)).await.assert_redirect();
    let line = office.lines().await.remove(0);
    office
        .decide(&app, &office.sari, line.id, "reject")
        .await
        .assert_redirect();

    assert_eq!(office.lines().await[0].approval, Approval::Rejected);
    assert_eq!(entries("organization.line_rejected").await.len(), 1);
    assert_eq!(events("hrms.organization.reporting_line_changed.v1").await.len(), 0);
}

#[laravel::test(app = create)]
async fn a_dotted_line_ends_on_its_last_day_and_a_solid_one_does_not(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;

    office
        .budi
        .post(
            &app,
            "/organization/reporting-lines",
            &[
                ("employee_id", &office.id(0)),
                ("manager_id", &office.id(1)),
                ("kind", "matrix"),
                ("effective_from", &day(-10)),
                ("reason", "Proyek"),
            ],
        )
        .await
        .assert_redirect();
    office.propose(&app, 0, 2, &day(-10)).await.assert_redirect();
    let lines = office.lines().await;
    for line in &lines {
        office
            .decide(&app, &office.sari, line.id, "approve")
            .await
            .assert_redirect();
    }
    let end = async |line: u64, last: &str| {
        office
            .budi
            .put(
                &app,
                &format!("/organization/reporting-lines/{line}"),
                &[("last_day", last), ("reason", "Proyek selesai")],
            )
            .await
    };

    end(lines[1].id, &day(0))
        .await
        .assert_redirect_back_with_errors(&["last_day"]);
    end(lines[0].id, &day(-11))
        .await
        .assert_redirect_back_with_errors(&["last_day"]);
    end(lines[0].id, &day(0)).await.assert_redirect();

    let kept = office.lines().await;
    assert_eq!(kept[0].effective_to.map(|day| day.to_string()), Some(day(0)));
    assert_eq!(entries("organization.line_ended").await.len(), 1);
}

#[laravel::test(app = create)]
async fn without_the_right_to_change_records_one_arranges_only_ones_own_delegation(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let manager = Person::with(&app, &platform, "sub-sari", &["self.view"]).await;
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        let row = Employee::id.eq(office.people[0].id);
        update!(Employee::query().filter(row) {
            user_id: Some(user.id),
        })
        .await
        .unwrap();
    })
    .await;
    let delegate = async |of: usize, to: usize| {
        manager
            .post(
                &app,
                "/organization/delegations",
                &[
                    ("manager_id", &office.id(of)),
                    ("delegate_id", &office.id(to)),
                    ("starts_on", &day(1)),
                    ("ends_on", &day(3)),
                    ("reason", "Cuti"),
                ],
            )
            .await
    };

    delegate(1, 2).await.assert_forbidden();
    delegate(0, 2).await.assert_redirect();
    let kept = entries("organization.delegated").await;
    assert_eq!(kept.len(), 1);
}
