//! Departments and positions: the names people are placed under, kept without loops or twins.

use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::Value;

use super::common::{HR, Person, employee, entries, events};
use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::shared::auth::access::permission;
use crate::testing::fixtures::{self as common, create, platform};

/// The id of the department or position listed under this code.
async fn id_of(app: &Application, hr: &Person, prop: &str, code: &str) -> String {
    let found = std::cell::Cell::new(0);
    hr.get(app, "/organization")
        .await
        .assert_inertia()
        .satisfies(prop, |listed: Vec<Value>| {
            let row = listed.iter().find(|row| row["code"] == code);
            found.set(row.and_then(|row| row["id"].as_u64()).unwrap_or_default());
            row.is_some()
        });

    found.get().to_string()
}

async fn department(app: &Application, hr: &Person, code: &str, name: &str, parent: &str) -> String {
    hr.post(
        app,
        "/organization/departments",
        &[("code", code), ("name", name), ("parent_id", parent)],
    )
    .await
    .assert_redirect_to("/organization");

    id_of(app, hr, "departments", code).await
}

async fn position(app: &Application, hr: &Person, code: &str, title: &str) -> String {
    hr.post(
        app,
        "/organization/positions",
        &[("code", code), ("title", title), ("level", "1")],
    )
    .await
    .assert_redirect_to("/organization");

    id_of(app, hr, "positions", code).await
}

async fn set(employee: &Employee, department: Option<&str>, position: Option<&str>, status: EmployeeStatus) {
    let id = employee.id;
    let (department, position) = (department.map(str::to_owned), position.map(str::to_owned));
    common::in_tenant("maju-jaya", async || {
        update!(Employee::query().filter(Employee::id.eq(id)) {
            department: department,
            position: position,
            status: status,
        })
        .await
        .unwrap();
    })
    .await;
}

async fn reload(employee: &Employee) -> Employee {
    let id = employee.id;

    common::in_tenant("maju-jaya", async || Employee::find_or_fail(id).await.unwrap()).await
}

#[laravel::test(app = create)]
async fn a_department_sits_under_another_and_never_under_itself(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-budi", &HR).await;

    let operations = department(&app, &hr, "OPS", "Operasional", "").await;
    let warehouse = department(&app, &hr, "GDG", "Gudang", &operations).await;

    for parent in [&warehouse, &operations] {
        hr.put(
            &app,
            &format!("/organization/departments/{operations}"),
            &[("code", "OPS"), ("name", "Operasional"), ("parent_id", parent)],
        )
        .await
        .assert_redirect_back_with_errors(&["parent_id"]);
    }
    hr.post(
        &app,
        "/organization/departments",
        &[("code", "X"), ("name", "Lain"), ("parent_id", "999999")],
    )
    .await
    .assert_redirect_back_with_errors(&["parent_id"]);

    assert_eq!(entries("organization.department_saved").await.len(), 2);
    assert_eq!(events("hrms.organization.changed.v1").await.len(), 2);
}

#[laravel::test(app = create)]
async fn a_code_or_name_in_use_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-budi", &HR).await;
    department(&app, &hr, "OPS", "Operasional", "").await;
    position(&app, &hr, "STF", "Staf").await;

    hr.post(&app, "/organization/departments", &[("code", "ops"), ("name", "Lain")])
        .await
        .assert_redirect_back_with_errors(&["code"]);
    hr.post(
        &app,
        "/organization/departments",
        &[("code", "X"), ("name", "operasional")],
    )
    .await
    .assert_redirect_back_with_errors(&["name"]);
    hr.post(
        &app,
        "/organization/positions",
        &[("code", "STF2"), ("title", "STAF"), ("level", "1")],
    )
    .await
    .assert_redirect_back_with_errors(&["title"]);
    hr.post(
        &app,
        "/organization/positions",
        &[("code", "SPV"), ("title", "Supervisor"), ("level", "0")],
    )
    .await
    .assert_redirect_back_with_errors(&["level"]);
}

#[laravel::test(app = create)]
async fn renaming_a_department_or_position_renames_it_on_every_record(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-budi", &HR).await;
    let operations = department(&app, &hr, "OPS", "Operasional", "").await;
    let staff = position(&app, &hr, "STF", "Staf").await;
    let sari = employee("E-001", "Sari Dewi", EmployeeStatus::Active).await;
    set(&sari, Some("operasional"), Some("Staf"), EmployeeStatus::Active).await;

    hr.put(
        &app,
        &format!("/organization/departments/{operations}"),
        &[("code", "OPS"), ("name", "Operasi")],
    )
    .await
    .assert_redirect_to("/organization");
    hr.put(
        &app,
        &format!("/organization/positions/{staff}"),
        &[("code", "STF"), ("title", "Pelaksana"), ("level", "1")],
    )
    .await
    .assert_redirect_to("/organization");

    let sari = reload(&sari).await;
    assert_eq!(sari.department.as_deref(), Some("Operasi"));
    assert_eq!(sari.position.as_deref(), Some("Pelaksana"));
    let renamed = entries("organization.department_saved").await;
    assert_eq!(renamed.last().unwrap().meta.0["renamed_records"], 1);
}

#[laravel::test(app = create)]
async fn what_is_still_in_use_is_not_archived(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-budi", &HR).await;
    let operations = department(&app, &hr, "OPS", "Operasional", "").await;
    let warehouse = department(&app, &hr, "GDG", "Gudang", &operations).await;
    let staff = position(&app, &hr, "STF", "Staf").await;
    let sari = employee("E-001", "Sari Dewi", EmployeeStatus::Active).await;
    set(&sari, Some("Gudang"), Some("Staf"), EmployeeStatus::Active).await;

    for path in [
        format!("/organization/departments/{operations}"),
        format!("/organization/departments/{warehouse}"),
    ] {
        hr.delete(&app, &path)
            .await
            .assert_redirect_back_with_errors(&["department"]);
    }
    hr.delete(&app, &format!("/organization/positions/{staff}"))
        .await
        .assert_redirect_back_with_errors(&["position"]);

    // Someone who has left holds nothing.
    set(&sari, Some("Gudang"), Some("Staf"), EmployeeStatus::Resigned).await;
    hr.delete(&app, &format!("/organization/departments/{warehouse}"))
        .await
        .assert_redirect_to("/organization");
    hr.delete(&app, &format!("/organization/departments/{operations}"))
        .await
        .assert_redirect_to("/organization");
    hr.delete(&app, &format!("/organization/positions/{staff}"))
        .await
        .assert_redirect_to("/organization");

    hr.get(&app, "/organization")
        .await
        .assert_inertia()
        .satisfies("departments", |listed: Vec<Value>| listed.is_empty())
        .satisfies("positions", |listed: Vec<Value>| listed.is_empty());
}

#[laravel::test(app = create)]
async fn a_position_sits_in_a_department_that_is_there(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-budi", &HR).await;
    let operations = department(&app, &hr, "OPS", "Operasional", "").await;

    hr.post(
        &app,
        "/organization/positions",
        &[
            ("code", "SPV"),
            ("title", "Supervisor"),
            ("level", "2"),
            ("department_id", "999999"),
        ],
    )
    .await
    .assert_redirect_back_with_errors(&["department_id"]);
    hr.post(
        &app,
        "/organization/positions",
        &[
            ("code", "SPV"),
            ("title", "Supervisor"),
            ("level", "2"),
            ("department_id", &operations),
            ("quota", "2"),
        ],
    )
    .await
    .assert_redirect_to("/organization");

    // It can't be left behind by its department.
    hr.delete(&app, &format!("/organization/departments/{operations}"))
        .await
        .assert_redirect_back_with_errors(&["department"]);
}

#[laravel::test(app = create)]
async fn only_those_who_may_change_records_change_the_structure(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let viewer = Person::with(&app, &platform, "sub-budi", &[permission::EMPLOYEES_VIEW]).await;

    viewer
        .get(&app, "/organization")
        .await
        .assert_inertia()
        .satisfies("can", |can: Value| can["manage"] == false);
    viewer
        .post(
            &app,
            "/organization/departments",
            &[("code", "OPS"), ("name", "Operasional")],
        )
        .await
        .assert_status(403);

    let nobody = Person::with(&app, &platform, "sub-budi", &[]).await;
    nobody.get(&app, "/organization").await.assert_status(403);
}
