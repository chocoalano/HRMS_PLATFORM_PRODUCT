//! The pages of the module: who may open them, and what they keep.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::domains::statutory::{RateKind, StatutoryRefusal, defaults, manage_rates};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, tenant};
use crate::testing::fixtures::{create, in_tenant, platform};

const MANAGER: [&str; 2] = [permission::STATUTORY_MANAGE, permission::SELF_VIEW];

async fn audited(action: &str) -> Vec<Value> {
    in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq(action))
            .order_by(AuditEvent::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|event| serde_json::to_value(&event.meta).unwrap_or(Value::Null))
            .collect()
    })
    .await
}

#[laravel::test(app = create)]
async fn every_page_asks_for_the_permission(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    joins(&platform, "sub-tina", "Tina Wulan");
    let manager = Person::with(&app, &platform, "sub-tina", &MANAGER).await;
    let other = Person::with(&app, &platform, "sub-budi", &SELF).await;

    for path in ["/statutory/rates", "/statutory/employees", "/statutory/holidays"] {
        other.get(&app, path).await.assert_status(403);
        manager.get(&app, path).await.assert_ok();
    }
    other
        .post(&app, "/statutory/default-rates", json!({}))
        .await
        .assert_status(403);
    other
        .put(&app, "/statutory/settings", json!({ "enabled": true, "risk_class": 1 }))
        .await
        .assert_status(403);
    other
        .post(&app, "/statutory/holidays", json!({}))
        .await
        .assert_status(403);
}

#[laravel::test(app = create)]
async fn the_starting_rates_are_loaded_once_and_say_where_they_come_from(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    joins(&platform, "sub-tina", "Tina Wulan");
    let manager = Person::with(&app, &platform, "sub-tina", &MANAGER).await;

    assert!(manager.list(&app, "/statutory/rates", "groups").await.is_empty());
    manager
        .post(&app, "/statutory/default-rates", json!({}))
        .await
        .assert_redirect_back_without_errors();
    let first = manager.list(&app, "/statutory/rates", "groups").await;
    manager
        .post(&app, "/statutory/default-rates", json!({}))
        .await
        .assert_redirect_back_without_errors();
    let again = manager.list(&app, "/statutory/rates", "groups").await;

    assert!(!first.is_empty());
    assert_eq!(first.len(), again.len());
    assert!(first.iter().all(|group| !group["source"].as_str().unwrap().is_empty()));
    let ter_a = first
        .iter()
        .find(|group| group["kind"] == "ter" && group["code"] == "A")
        .unwrap();
    assert_eq!(ter_a["rows"], 44);
    assert_eq!(ter_a["in_force"], true);
    // The cap of 2025 is in the table and no longer in force.
    let caps: Vec<&Value> = first.iter().filter(|group| group["kind"] == "jp_cap").collect();
    assert_eq!(caps.len(), 2);
    assert_eq!(caps.iter().filter(|group| group["in_force"] == true).count(), 1);
    let loaded = in_tenant("maju-jaya", async || {
        let ports = crate::domains::statutory::ports();
        let scope = TenantScope::of(&tenant().await);
        manage_rates::overview(&ports, scope).await.unwrap().rows.len()
    })
    .await;
    assert_eq!(loaded, defaults().len());
    assert_eq!(audited("statutory.defaults_loaded").await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_rate_is_added_from_a_day_and_never_written_over(app: Application) {
    // The new rate starts on 2027-01-01; what is in force is judged by this day, not by the machine's.
    app.travel_to("2026-12-14T03:00:00Z".parse::<Timestamp>().unwrap());
    let platform = platform();
    let _fake = platform.serve();
    joins(&platform, "sub-tina", "Tina Wulan");
    let manager = Person::with(&app, &platform, "sub-tina", &MANAGER).await;
    manager
        .post(&app, "/statutory/default-rates", json!({}))
        .await
        .assert_redirect_back_without_errors();
    let new = json!({
        "kind": "ptkp", "code": "TK/0", "effective_from": "2027-01-01", "value": "60.000.000",
        "source": "PMK baru", "note": "contoh",
    });

    manager
        .post(&app, "/statutory/rates", new.clone())
        .await
        .assert_redirect_back_without_errors();
    // The same kind, code and day is refused, so that the first row is never changed.
    manager
        .post(&app, "/statutory/rates", new.clone())
        .await
        .assert_redirect_back_with_errors(&["effective_from"]);
    let groups = manager.list(&app, "/statutory/rates", "groups").await;
    let ptkp: Vec<&Value> = groups
        .iter()
        .filter(|g| g["kind"] == "ptkp" && g["code"] == "TK/0")
        .collect();
    assert_eq!(ptkp.len(), 2);
    assert_eq!(ptkp[0]["effective_from"], "2027-01-01");
    assert_eq!(ptkp[0]["verified"], false);
    assert_eq!(ptkp[0]["in_force"], false);
    assert_eq!(
        ptkp[1]["value"],
        crate::domains::reimbursement::request_reimbursement::rupiah(54_000_000)
    );
    assert_eq!(ptkp[1]["in_force"], true);
    let flagged = manager
        .get(&app, "/statutory/rates")
        .await
        .assert_inertia()
        .prop("unverified")
        .cloned();
    // The new row, and the default 20% for no NPWP that is not confirmed for the monthly table.
    assert_eq!(flagged, Some(json!(2)));

    for (body, field) in [
        (
            json!({ "kind": "ptkp", "code": "K/I/0", "effective_from": "2027-02-01", "value": "1", "source": "x" }),
            "value",
        ),
        (
            json!({ "kind": "health_cap", "code": "-", "effective_from": "2027-02-01", "value": "abc", "source": "x" }),
            "value",
        ),
        (
            json!({ "kind": "ter", "code": "A", "effective_from": "2027-02-01", "value": "1", "source": "x" }),
            "value",
        ),
        (
            json!({ "kind": "nothing", "code": "-", "effective_from": "2027-02-01", "value": "1", "source": "x" }),
            "value",
        ),
        (
            json!({ "kind": "jkm", "code": "-", "effective_from": "2027-02-01", "value": "101", "source": "x" }),
            "value",
        ),
    ] {
        manager
            .post(&app, "/statutory/rates", body)
            .await
            .assert_redirect_back_with_errors(&[field]);
    }
    manager
        .post(
            &app,
            "/statutory/rates",
            json!({ "kind": "jkm", "code": "-", "effective_from": "2027-02-01", "value": "0,3" }),
        )
        .await
        .assert_redirect_back_with_errors(&["source"]);
    manager
        .post(
            &app,
            "/statutory/rates",
            json!({ "kind": "jkm", "code": "-", "effective_from": "2027-02-01", "value": "0,45", "source": "PP baru", "verified": true }),
        )
        .await
        .assert_redirect_back_without_errors();
    in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&tenant().await);
        let rows = manage_rates::overview(&crate::domains::statutory::ports(), scope)
            .await
            .unwrap()
            .rows;
        let added = rows
            .iter()
            .find(|row| row.kind == RateKind::Jkm && row.value == 45)
            .unwrap();
        assert!(added.verified);
    })
    .await;
    assert_eq!(audited("statutory.rates_added").await.len(), 2);
}

#[laravel::test(app = create)]
async fn a_table_is_read_line_by_line_and_must_hang_together(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    joins(&platform, "sub-tina", "Tina Wulan");
    let manager = Person::with(&app, &platform, "sub-tina", &MANAGER).await;
    let table = |text: &str| json!({ "kind": "tax_layer", "code": "-", "effective_from": "2030-01-01", "text": text, "source": "UU baru" });

    for (text, field) in [
        ("60000000;5\n250000000;15", "text"),
        ("abc;5\n;10", "text"),
        ("200;5\n100;10\n;15", "text"),
        ("", "text"),
    ] {
        manager
            .post(&app, "/statutory/rate-tables", table(text))
            .await
            .assert_redirect_back_with_errors(&[field]);
    }
    manager
        .post(&app, "/statutory/rate-tables", table("60000000;5\n250000000;15\n;25"))
        .await
        .assert_redirect_back_without_errors();
    manager
        .post(&app, "/statutory/rate-tables", table(";5"))
        .await
        .assert_redirect_back_with_errors(&["effective_from"]);
    let groups = manager.list(&app, "/statutory/rates", "groups").await;
    assert_eq!(groups[0]["kind"], "tax_layer");
    assert_eq!(groups[0]["rows"], 3);
}

#[test]
fn a_table_text_gets_the_start_of_each_row_from_the_one_before() {
    let layers = manage_rates::parse_table(RateKind::TaxLayer, "60000000;5\n250000000;15\n;25,5").unwrap();
    assert_eq!(
        layers
            .iter()
            .map(|row| (row.lower, row.upper, row.value))
            .collect::<Vec<_>>(),
        [
            (0, Some(60_000_000), 500),
            (60_000_000, Some(250_000_000), 1_500),
            (250_000_000, None, 2_550),
        ]
    );
    // A monthly table starts each row the rupiah after the one before.
    let ter = manage_rates::parse_table(RateKind::Ter, "5400000;0\n5650000;0,25\n;34").unwrap();
    assert_eq!(
        ter.iter().map(|row| row.lower).collect::<Vec<_>>(),
        [0, 5_400_001, 5_650_001]
    );

    assert_eq!(
        manage_rates::parse_table(RateKind::Ter, "5400000;0"),
        Err(StatutoryRefusal::BrokenTable)
    );
    assert_eq!(
        manage_rates::parse_table(RateKind::Ter, "x"),
        Err(StatutoryRefusal::BadTable(1))
    );
    assert_eq!(
        manage_rates::parse_table(RateKind::Ter, "1;0,255\n;1"),
        Err(StatutoryRefusal::BadTable(1))
    );
    assert_eq!(
        manage_rates::parse_table(RateKind::Ter, "1;101\n;1"),
        Err(StatutoryRefusal::BadTable(1))
    );
}

#[laravel::test(app = create)]
async fn the_switch_needs_rates_and_a_class_of_risk(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    joins(&platform, "sub-tina", "Tina Wulan");
    let manager = Person::with(&app, &platform, "sub-tina", &MANAGER).await;

    manager
        .put(&app, "/statutory/settings", json!({ "enabled": true, "risk_class": 1 }))
        .await
        .assert_redirect_back_with_errors(&["enabled"]);
    manager
        .put(
            &app,
            "/statutory/settings",
            json!({ "enabled": false, "risk_class": 6 }),
        )
        .await
        .assert_redirect_back_with_errors(&["risk_class"]);
    manager
        .post(&app, "/statutory/default-rates", json!({}))
        .await
        .assert_redirect_back_without_errors();
    manager
        .put(&app, "/statutory/settings", json!({ "enabled": true, "risk_class": 3 }))
        .await
        .assert_redirect_back_without_errors();

    let settings = manager
        .get(&app, "/statutory/rates")
        .await
        .assert_inertia()
        .prop("settings")
        .cloned();
    assert_eq!(settings, Some(json!({ "enabled": true, "risk_class": 3 })));
    let trail = audited("statutory.settings_saved").await;
    assert_eq!(trail.len(), 1);
    assert_eq!(trail[0]["enabled"], true);
}

#[laravel::test(app = create)]
async fn an_employee_keeps_a_tax_status_and_the_contributions_they_are_left_out_of(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    joins(&platform, "sub-tina", "Tina Wulan");
    let manager = Person::with(&app, &platform, "sub-tina", &MANAGER).await;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", None).await;
    let path = format!("/statutory/employees/{budi}");

    let listed = manager.list(&app, "/statutory/employees", "employees").await;
    assert_eq!(listed[0]["status"], Value::Null);
    manager.put(&app, &path, json!({ "status": "K/1", "tax_borne": true, "left_out[0][kind]": "jp", "left_out[0][reason]": "Usia di atas batas" }))
        .await
        .assert_redirect_back_without_errors();
    let listed = manager.list(&app, "/statutory/employees", "employees").await;
    assert_eq!(listed[0]["status"], "K/1");
    assert_eq!(listed[0]["tax_borne"], true);
    assert_eq!(
        listed[0]["left_out"],
        json!([{ "kind": "jp", "reason": "Usia di atas batas" }])
    );

    // The status is written to the person's record, where the rest of their tax numbers live.
    let identity = in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&tenant().await);
        crate::domains::employees::manage_identity::tax_profiles(&crate::domains::employees::ports(), scope)
            .await
            .unwrap()
    })
    .await;
    assert_eq!(identity[&budi].ptkp_status.as_deref(), Some("K/1"));

    // Saving again replaces what was kept: no exclusion, the status cleared.
    manager
        .put(&app, &path, json!({ "status": "", "tax_borne": false }))
        .await
        .assert_redirect_back_without_errors();
    let listed = manager.list(&app, "/statutory/employees", "employees").await;
    assert_eq!(
        (listed[0]["status"].clone(), listed[0]["left_out"].clone()),
        (Value::Null, json!([]))
    );

    for (body, field) in [
        (json!({ "status": "K/I/0" }), "status"),
        (
            json!({ "status": "TK/0", "left_out[0][kind]": "jp", "left_out[0][reason]": " " }),
            "left_out.0.reason",
        ),
        (
            json!({ "status": "TK/0", "left_out[0][kind]": "pajak", "left_out[0][reason]": "x" }),
            "left_out",
        ),
    ] {
        manager
            .put(&app, &path, body)
            .await
            .assert_redirect_back_with_errors(&[field]);
    }
    manager
        .put(&app, "/statutory/employees/9999", json!({ "status": "TK/0" }))
        .await
        .assert_redirect_back_with_errors(&["status"]);

    // The trail says what kind of change it was, never the numbers.
    let trail = audited("statutory.employee_saved").await;
    assert_eq!(trail.len(), 2);
    assert!(!trail[0].to_string().contains("K/1"));
}

#[laravel::test(app = create)]
async fn a_holiday_is_added_and_removed(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    joins(&platform, "sub-tina", "Tina Wulan");
    let manager = Person::with(&app, &platform, "sub-tina", &MANAGER).await;
    let new = json!({ "name": "Idul Fitri 1448", "holiday_on": "2027-03-10", "period": "2027-03" });

    manager
        .post(
            &app,
            "/statutory/holidays",
            json!({ "name": "x", "holiday_on": "2027-03-10", "period": "maret" }),
        )
        .await
        .assert_redirect_back_with_errors(&["period"]);
    manager
        .post(&app, "/statutory/holidays", new)
        .await
        .assert_redirect_back_without_errors();
    let listed = manager.list(&app, "/statutory/holidays", "holidays").await;
    assert_eq!(listed.len(), 1);
    let id = listed[0]["id"].as_u64().unwrap();
    manager
        .delete(&app, &format!("/statutory/holidays/{id}"))
        .await
        .assert_redirect_back_without_errors();
    manager
        .delete(&app, &format!("/statutory/holidays/{id}"))
        .await
        .assert_redirect_back_with_errors(&["holiday"]);
    assert!(manager.list(&app, "/statutory/holidays", "holidays").await.is_empty());
    assert_eq!(
        audited("statutory.thr_added").await.len() + audited("statutory.thr_removed").await.len(),
        2
    );
}
