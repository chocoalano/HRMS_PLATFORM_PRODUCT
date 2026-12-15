//! What HR and managers read back.

use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::clock_tests::{OFFICE, Office, here, morning, office, roster_today, send};
use super::common::{MONDAY, Person, SELF, at, employee, entries, joins, link, reports_to};
use super::roster_tests::shift;
use crate::domains::employees::records::Employee;
use crate::testing::fixtures::{create, in_tenant, platform};

async fn report(app: &Application, who: &Person, query: &str, prop: &str) -> Value {
    who.get(app, &format!("/attendance/reports{query}"))
        .await
        .assert_ok()
        .assert_inertia()
        .prop(prop)
        .cloned()
        .unwrap_or_default()
}

fn list(value: &Value) -> &Vec<Value> {
    value.as_array().unwrap()
}

/// A second person at the office, rostered the same days as Andi but without an account.
async fn bela(app: &Application, office: &Office, days: &str) -> u64 {
    let record = employee("E-2", "Bela").await;
    let assignment = json!({ "employee_ids": [record.id], "site_id": office.site, "starts_on": "2026-12-01" });
    office
        .hr
        .post(app, "/attendance/site-assignments", assignment)
        .await
        .assert_redirect();
    let id = shift(
        app,
        &office.hr,
        json!({ "code": "SORE", "name": "Sore", "starts": "08:00", "ends": "17:00",
            "break_minutes": 60, "tolerance_minutes": 10 }),
    )
    .await;
    let fill = json!({ "employee_ids": [record.id], "from": MONDAY, "to": days, "weekdays": [1, 2],
        "shift": id.to_string() });
    office
        .hr
        .post(app, "/attendance/roster", fill)
        .await
        .assert_redirect_back_without_errors();

    record.id
}

#[laravel::test(app = create)]
async fn the_day_lists_who_is_in_late_and_missing(app: Application) {
    app.travel_to(at(MONDAY, "08:20"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    bela(&app, &office, MONDAY).await;
    send(&app, &office.andi, "in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_without_errors();

    let rows = report(&app, &office.hr, "", "rows").await;
    let by_name = |name: &str| list(&rows).iter().find(|row| row["name"] == name).unwrap().clone();
    assert_eq!(by_name("Andi")["late_minutes"], 20);
    assert_eq!(by_name("Andi")["clock_in"], "08:20");
    assert_eq!(by_name("Bela")["overdue"], true);
    let summary = report(&app, &office.hr, "", "summary").await;
    assert_eq!(summary, json!({ "came": 1, "not_in": 1, "waiting": 0 }));
    // Narrowed to a department nobody is in.
    let none = report(&app, &office.hr, "?department=Gudang", "rows").await;
    assert!(list(&none).is_empty());
}

#[laravel::test(app = create)]
async fn a_manager_sees_only_their_team(app: Application) {
    app.travel_to(at(MONDAY, "09:00"));
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    bela(&app, &office, MONDAY).await;
    joins(&platform, "sub-rina", "Rina");
    joins(&platform, "sub-cici", "Cici");
    let rina = Person::with(&app, &platform, "sub-rina", &SELF).await;
    let cici = Person::with(&app, &platform, "sub-cici", &SELF).await;
    let boss = employee("E-9", "Rina").await;
    link(boss.id, "sub-rina").await;
    reports_to(office.andi_id, boss.id, "2026-12-01").await;

    let rows = report(&app, &rina, "", "rows").await;
    let names: Vec<&str> = list(&rows).iter().map(|row| row["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Andi"]);
    assert!(list(&report(&app, &cici, "", "rows").await).is_empty());
}

#[laravel::test(app = create)]
async fn the_month_recap_adds_up_and_downloads(app: Application) {
    app.travel_to(at(MONDAY, "08:20"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let mut office = office(&app, &platform, false).await;
    let id = shift(&app, &office.hr, morning()).await;
    let fill = json!({ "employee_ids": [office.andi_id], "from": MONDAY, "to": "2026-12-15", "weekdays": [1, 2],
        "shift": id.to_string() });
    office
        .hr
        .post(&app, "/attendance/roster", fill)
        .await
        .assert_redirect_back_without_errors();
    send(&app, &office.andi, "in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_without_errors();
    app.travel_to(at(MONDAY, "17:00"));
    office.andi.again(&app, &platform).await;
    send(&app, &office.andi, "out", here(OFFICE, "k2"))
        .await
        .assert_redirect_back_without_errors();
    app.travel_to(at("2026-12-16", "09:00"));
    office.hr.again(&app, &platform).await;

    let recap = report(&app, &office.hr, "?month=2026-12", "recap").await;
    let andi = &list(&recap)[0];
    assert_eq!(andi["name"], "Andi");
    assert_eq!(andi["days_present"], 1);
    assert_eq!(andi["late_days"], 1);
    assert_eq!(andi["late_minutes"], 20);
    assert_eq!(andi["exceptions"], 1);

    let download = office
        .hr
        .get(&app, "/attendance/reports/recap.xlsx?month=2026-12")
        .await;
    download.assert_ok().assert_download("rekap-absensi-2026-12.xlsx");
    assert!(download.text().starts_with("PK"));
    assert_eq!(entries("attendance.recap_exported").await.len(), 1);
}

#[laravel::test(app = create)]
async fn exceptions_say_how_old_they_are(app: Application) {
    app.travel_to(at(MONDAY, "07:00"));
    let platform = platform();
    let _fake = platform.serve();
    let mut office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    app.travel_to(at("2026-12-17", "09:00"));
    office.hr.again(&app, &platform).await;

    let exceptions = report(&app, &office.hr, "", "exceptions").await;

    assert_eq!(list(&exceptions).len(), 1);
    assert_eq!(exceptions[0]["name"], "Andi");
    assert_eq!(exceptions[0]["date"], MONDAY);
    assert_eq!(exceptions[0]["status"], "absent");
    assert_eq!(exceptions[0]["age_days"], 3);
}

#[laravel::test(app = create)]
async fn coverage_counts_who_is_rostered_and_who_has_no_schedule(app: Application) {
    app.travel_to(at(MONDAY, "07:00"));
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    bela(&app, &office, MONDAY).await;
    employee("E-3", "Cici").await;

    let coverage = report(&app, &office.hr, "?month=2026-12", "coverage").await;

    let today = list(&coverage).iter().find(|day| day["date"] == MONDAY).unwrap();
    assert_eq!(
        today,
        &json!({ "date": MONDAY, "people": 3, "scheduled": 2, "off": 0, "unscheduled": 1 })
    );
}

#[laravel::test(app = create)]
async fn branches_are_compared_over_the_month(app: Application) {
    app.travel_to(at(MONDAY, "08:20"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let mut office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    bela(&app, &office, MONDAY).await;
    in_branch(office.andi_id, "Cabang Barat").await;
    send(&app, &office.andi, "in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_without_errors();
    app.travel_to(at("2026-12-16", "09:00"));
    office.hr.again(&app, &platform).await;

    let branches = report(&app, &office.hr, "?month=2026-12", "branches").await;

    assert_eq!(
        branches,
        json!([
            { "branch": "Cabang Barat", "people": 1, "due": 1, "present": 1, "late": 1,
                "late_minutes": 20, "absent": 0, "rate": 100 },
            { "branch": "Tanpa cabang", "people": 1, "due": 1, "present": 0, "late": 0,
                "late_minutes": 0, "absent": 1, "rate": 0 },
        ])
    );
}

async fn in_branch(employee: u64, name: &str) {
    in_tenant("maju-jaya", async || {
        update!(Employee::query().filter(Employee::id.eq(employee)) {
            branch: Some(name.to_owned()),
        })
        .await
        .unwrap();
    })
    .await;
}
