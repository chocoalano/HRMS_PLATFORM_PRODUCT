//! The chart, the reports and a manager's own team, as their pages are given them.

use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::civil::Date;
use serde_json::Value;

use super::common::{HR, Person, employee, local_tenant};
use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::domains::organization::{LineKind, NewLine, manage_reporting, ports};
use crate::shared::auth::User;
use crate::testing::fixtures::{self as common, create, platform};

/// Andi reports to Bela, and Bela to Citra. Andi also has a dotted line to Citra.
async fn structure(hr: &str) -> Vec<Employee> {
    let mut people = Vec::new();
    for (number, name) in [("E-1", "Andi"), ("E-2", "Bela"), ("E-3", "Citra"), ("E-4", "Dodi")] {
        people.push(employee(number, name, EmployeeStatus::Active).await);
    }
    let ids: Vec<u64> = people.iter().map(|person| person.id).collect();
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant().await;
        let actor = User::first_where(User::sub.eq(hr)).await.unwrap().unwrap();
        for (employee, manager, kind) in [
            (ids[0], ids[1], LineKind::Primary),
            (ids[1], ids[2], LineKind::Primary),
            (ids[0], ids[2], LineKind::Matrix),
        ] {
            let line = NewLine {
                employee_id: employee,
                manager_id: Some(manager),
                kind,
                effective_from: Date::constant(2026, 1, 1),
                reason: "Susunan tim".to_owned(),
            };
            manage_reporting::add_approved(&ports(), &tenant, &actor, "sub-lain", line)
                .await
                .unwrap()
                .unwrap();
        }
    })
    .await;

    people
}

async fn link(employee: u64, sub: &str) {
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
        let row = Employee::id.eq(employee);
        update!(Employee::query().filter(row) {
            user_id: Some(user.id),
        })
        .await
        .unwrap();
    })
    .await;
}

fn prop(response: &TestResponse, path: &str) -> Value {
    response.assert_inertia().prop(path).cloned().unwrap_or(Value::Null)
}

#[laravel::test(app = create)]
async fn the_chart_shows_who_reports_to_whom_on_the_day(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let budi = Person::with(&app, &platform, "sub-budi", &HR).await;
    let people = structure("sub-budi").await;

    let now = budi.get(&app, "/organization/chart").await;
    now.assert_ok();
    let andi = prop(&now, "people.0");
    assert_eq!(andi["name"], "Andi");
    assert_eq!(andi["manager_id"], people[1].id);
    assert_eq!(andi["matrix"][0]["manager_id"], people[2].id);

    let before = budi.get(&app, "/organization/chart?date=2025-12-31").await;
    assert_eq!(prop(&before, "people.0.manager_id"), Value::Null);
}

#[laravel::test(app = create)]
async fn the_reports_count_teams_vacancies_and_broken_routes(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let budi = Person::with(&app, &platform, "sub-budi", &HR).await;
    let people = structure("sub-budi").await;
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant().await.id;
        create!(crate::domains::organization::records::Position {
            tenant_id: tenant,
            code: "STF",
            title: "Staf",
            level: 1,
            quota: Some(3),
        })
        .await
        .unwrap();
        let row = Employee::id.eq(people[0].id);
        update!(Employee::query().filter(row) {
            position: Some("Staf".to_owned()),
        })
        .await
        .unwrap();
    })
    .await;

    let page = budi
        .get(&app, &format!("/organization/reports?employee={}", people[0].id))
        .await;
    page.assert_ok();

    assert_eq!(prop(&page, "positions.0.people"), 1);
    assert_eq!(prop(&page, "positions.0.quota"), 3);
    let spans = prop(&page, "spans");
    let spans = spans.as_array().unwrap();
    assert_eq!(spans.len(), 2);
    assert!(spans.iter().all(|span| span["direct"] == 1));
    // Nobody here has an account, and Citra and Dodi have no manager.
    let exceptions = prop(&page, "exceptions");
    let exceptions = exceptions.as_array().unwrap();
    let dodi = exceptions
        .iter()
        .find(|one| one["employee_id"] == people[3].id)
        .unwrap();
    assert_eq!(dodi["problems"][0], "no_manager");
    assert_eq!(prop(&page, "route.steps.0.employee_id"), people[1].id);
    assert_eq!(prop(&page, "route.steps.1.employee_id"), people[2].id);
    // Andi's position is in the list. Bela, Citra and Dodi hold none.
    assert_eq!(prop(&page, "outside").as_array().unwrap().len(), 3);
}

#[laravel::test(app = create)]
async fn a_manager_sees_only_their_own_team(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let sari = Person::with(&app, &platform, "sub-sari", &["self.view"]).await;

    let unlinked = sari.get(&app, "/team").await;
    unlinked.assert_ok();
    assert_eq!(prop(&unlinked, "me"), Value::Null);
    assert_eq!(prop(&unlinked, "members").as_array().unwrap().len(), 0);

    let people = structure("sub-sari").await;
    link(people[2].id, "sub-sari").await;
    let page = sari.get(&app, "/team").await;

    assert_eq!(prop(&page, "me.name"), "Citra");
    let members = prop(&page, "members");
    let members: Vec<(&str, &str)> = members
        .as_array()
        .unwrap()
        .iter()
        .map(|one| (one["name"].as_str().unwrap(), one["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(members, [("Andi", "matrix"), ("Bela", "primary")]);
    // Whom an approval can be handed to is named, not described.
    common::in_tenant("maju-jaya", async || {
        create!(crate::shared::auth::User {
            sub: "sub-dodi",
            name: "Dodi",
            email: "dodi@example.test",
            ..
        })
        .await
        .unwrap();
    })
    .await;
    link(people[3].id, "sub-dodi").await;
    let colleagues = prop(&sari.get(&app, "/team").await, "colleagues");
    let mut shown: Vec<&String> = colleagues[0].as_object().unwrap().keys().collect();
    shown.sort();
    assert_eq!(shown, ["id", "name", "number"]);
    sari.get(&app, "/organization/chart").await.assert_forbidden();
}

/// A new starter's manager is set before the first day, so the chart page must name them.
#[laravel::test(app = create)]
async fn the_chart_names_who_is_still_to_start_so_a_manager_can_be_set(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let budi = Person::with(&app, &platform, "sub-budi", &HR).await;
    employee("E-1", "Andi", EmployeeStatus::Active).await;
    let coming = employee("E-2", "Bela", EmployeeStatus::Incoming).await;

    let page = budi.get(&app, "/organization/chart").await;
    page.assert_ok();

    let drawn = prop(&page, "people");
    assert_eq!(
        drawn.as_array().map(Vec::len),
        Some(1),
        "not on the chart before the first day"
    );
    let joining = prop(&page, "joining");
    assert_eq!(joining[0]["id"], coming.id, "{joining}");
    assert_eq!(joining[0]["name"], "Bela");
}
