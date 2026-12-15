//! Where people may clock in, and who is assigned there.

use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::common::{HR, Person, SELF, at, employee, entries};
use crate::domains::attendance::{Point, distance_m};
use crate::testing::fixtures::{create, platform, tenant_id};

fn office() -> Value {
    json!({ "name": "Kantor Pusat", "latitude": -6.175392, "longitude": 106.827153, "radius_m": 100, "zone": "wib" })
}

async fn page(app: &Application, person: &Person) -> Value {
    person
        .get(app, "/attendance/setup")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("sites")
        .cloned()
        .unwrap()
}

async fn assignments(app: &Application, person: &Person) -> Vec<Value> {
    let response = person.get(app, "/attendance/setup").await;

    response
        .assert_inertia()
        .prop("assignments")
        .and_then(Value::as_array)
        .cloned()
        .unwrap()
}

#[test]
fn distance_between_two_points_is_measured_on_the_globe() {
    let monas = Point {
        latitude: -6.175392,
        longitude: 106.827153,
    };
    let bundaran_hi = Point {
        latitude: -6.194938,
        longitude: 106.823029,
    };

    let metres = distance_m(monas, bundaran_hi);

    assert!((2_150.0..2_300.0).contains(&metres), "{metres}");
    assert_eq!(distance_m(monas, monas), 0.0);
}

#[laravel::test(app = create)]
async fn hr_adds_a_site_and_assigns_people(app: Application) {
    app.travel_to(at("2026-12-14", "08:00"));
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    let andi = employee("E-1", "Andi").await;
    let bela = employee("E-2", "Bela").await;

    hr.post(&app, "/attendance/sites", office()).await.assert_redirect();
    let sites = page(&app, &hr).await;
    assert_eq!(sites[0]["name"], "Kantor Pusat");
    assert_eq!(sites[0]["zone"], "wib");

    let body = json!({ "employee_ids": [andi.id, bela.id], "site_id": sites[0]["id"],
        "flexible": false, "starts_on": "2026-12-14" });
    hr.post(&app, "/attendance/site-assignments", body)
        .await
        .assert_redirect();

    let given = assignments(&app, &hr).await;
    let names: Vec<&str> = given.iter().map(|one| one["employee"].as_str().unwrap()).collect();
    assert_eq!(names, ["Andi", "Bela"]);
    assert_eq!(entries("attendance.site_saved").await.len(), 1);
    assert_eq!(entries("attendance.site_assigned").await.len(), 2);

    // A site people belong to stays.
    hr.delete(&app, &format!("/attendance/sites/{}", sites[0]["id"]))
        .await
        .assert_redirect_back_with_errors(&["site"]);

    for one in &given {
        hr.delete(&app, &format!("/attendance/site-assignments/{}", one["id"]))
            .await
            .assert_redirect();
    }
    assert!(assignments(&app, &hr).await.is_empty());
    hr.delete(&app, &format!("/attendance/sites/{}", sites[0]["id"]))
        .await
        .assert_redirect();
    assert!(page(&app, &hr).await.as_array().unwrap().is_empty());
}

#[laravel::test(app = create)]
async fn a_radius_out_of_range_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;

    for radius in [9, 5001] {
        let mut body = office();
        body["radius_m"] = json!(radius);
        hr.post(&app, "/attendance/sites", body)
            .await
            .assert_redirect_back_with_errors(&["radius_m"]);
    }
    let mut body = office();
    body["latitude"] = json!(91);
    hr.post(&app, "/attendance/sites", body)
        .await
        .assert_redirect_back_with_errors(&["latitude"]);

    assert!(page(&app, &hr).await.as_array().unwrap().is_empty());
}

#[laravel::test(app = create)]
async fn a_new_assignment_to_the_same_site_ends_the_old_one(app: Application) {
    app.travel_to(at("2026-12-14", "08:00"));
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    let andi = employee("E-1", "Andi").await;
    hr.post(&app, "/attendance/sites", office()).await.assert_redirect();
    let site = page(&app, &hr).await[0]["id"].clone();

    for flexible in [false, true] {
        let body = json!({ "employee_ids": [andi.id], "site_id": site, "flexible": flexible,
            "starts_on": "2026-12-14" });
        hr.post(&app, "/attendance/site-assignments", body)
            .await
            .assert_redirect();
    }

    let given = assignments(&app, &hr).await;
    assert_eq!(given.len(), 1);
    assert_eq!(given[0]["flexible"], true);
}

#[laravel::test(app = create)]
async fn only_a_manager_of_attendance_may_change_sites(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let budi = Person::with(&app, &platform, "sub-budi", &SELF).await;

    budi.get(&app, "/attendance/setup").await.assert_forbidden();
    budi.post(&app, "/attendance/sites", office()).await.assert_forbidden();
}

#[laravel::test(app = create)]
async fn a_page_left_open_for_another_organization_removes_nothing(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    hr.post(&app, "/attendance/sites", office()).await.assert_redirect();
    let id = page(&app, &hr).await[0]["id"].clone();

    for path in [
        format!("/attendance/sites/{id}"),
        format!("/attendance/site-assignments/{id}"),
        format!("/attendance/shifts/{id}"),
    ] {
        app.delete(&path)
            .with_cookies_from(&hr.cookies)
            .from("/attendance/setup")
            .form([("tenant", tenant_id("sentosa"))])
            .await
            .assert_status(409);
    }

    assert_eq!(page(&app, &hr).await.as_array().unwrap().len(), 1);
}
