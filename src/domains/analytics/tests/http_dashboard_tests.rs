//! The dashboard, the page of one metric, and the catalog, behind a signed-in session: who may open
//! what, what the cards carry, who may certify, and that no page carries what must not leave the server.

use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::audience_tests::{HR_VIEW, VIEW, World, world};
use crate::domains::analytics::{CertState, MetricKey, manage_catalog, ports};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::workforce::{Person, joins};
use crate::testing::fixtures::{in_tenant, platform, tenant_id};

const MANAGER: &str = "sub-manajer";

struct Staff {
    world: World,
    /// Holds analytics and the records of people.
    hr: Person,
    /// Sees only what a team has.
    team: Person,
    /// Holds the analytics view and nobody to look at.
    plain: Person,
    /// Holds employees and not analytics.
    outsider: Person,
    /// Holds the analytics view and manages it.
    manager: Person,
}

impl Staff {
    async fn open(app: &Application, platform: &FakePlatform) -> Self {
        let world = world(app, platform).await;
        joins(platform, MANAGER, "Manajer Analitik");

        Self {
            hr: Person::with(app, platform, "sub-sari", &HR_VIEW).await,
            team: Person::with(app, platform, "sub-eko", &VIEW).await,
            plain: Person::with(app, platform, "sub-tamu", &VIEW).await,
            outsider: Person::with(app, platform, "sub-budi", &[permission::EMPLOYEES_VIEW]).await,
            manager: Person::with(
                app,
                platform,
                MANAGER,
                &[permission::ANALYTICS_VIEW, permission::ANALYTICS_MANAGE],
            )
            .await,
            world,
        }
    }
}

fn put(app: &Application, who: &Person, path: &str, body: Value) -> TestRequest {
    let mut body = body;
    body["tenant"] = json!(tenant_id("maju-jaya"));

    app.put(path)
        .with_cookies_from(&who.cookies)
        .from("/analytics/catalog")
        .header("accept", "application/json")
        .json(body)
}

fn keys(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                found.push(key.clone());
                keys(inner, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| keys(item, found)),
        _ => {}
    }
}

fn strings(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::String(text) => found.push(text.clone()),
        Value::Object(map) => map.values().for_each(|inner| strings(inner, found)),
        Value::Array(items) => items.iter().for_each(|item| strings(item, found)),
        _ => {}
    }
}

/// Everything a page carries, with what it loads after, as one value.
async fn carried(response: TestResponse) -> Value {
    let page = response.assert_ok().assert_inertia();
    let loaded = page.load_deferred_props().await;
    let mut all = serde_json::to_value(&page.page().props).unwrap();
    for (name, value) in &loaded.page().props {
        all[name] = value.clone();
    }
    // The signed-in person is the layout's, not the page's.
    all.as_object_mut().expect("props by name").remove("auth");

    all
}

const FORBIDDEN: [&str; 21] = [
    "restricted",
    "employee_id",
    "branch_id",
    "department_id",
    "tenant_id",
    "owner_sub",
    "certified_by_sub",
    "snapshot_id",
    "sub",
    "user_id",
    "password",
    "secret",
    "token",
    "nik",
    "npwp",
    "bpjs",
    "bank_account",
    "base_salary",
    "gross_salary",
    "number",
    "email",
];

fn assert_clean(path: &str, props: &Value) {
    let mut names = Vec::new();
    keys(props, &mut names);
    for key in names {
        assert!(!FORBIDDEN.contains(&key.as_str()), "{path} carries `{key}`");
    }
    let mut texts = Vec::new();
    strings(props, &mut texts);
    for text in texts {
        // The people of the company are counted, never named.
        for person in [
            "Dewi Lestari",
            "Eko Prasetyo",
            "Fani Rahma",
            "Gita Savitri",
            "Hana Putri",
            "E-1",
            "E-2",
        ] {
            assert!(!text.contains(person), "{path} names {person}");
        }
        assert!(!text.contains("tenants/"), "{path} shows a vault path");
    }
}

fn cards(props: &Value) -> Vec<&Value> {
    props["cards"].as_array().expect("cards").iter().collect()
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn catalog_and_metric_pages_need_analytics_view_and_certifying_needs_manage(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let staff = Staff::open(&app, &platform).await;
    let scope = TenantScope::of(&staff.world.tenant);

    // Someone who holds no analytics view is shut out of both pages and of both writes.
    for path in ["/analytics/catalog", "/analytics/metrics/headcount"] {
        staff.outsider.get(&app, path).await.assert_status(403);
    }
    put(&app, &staff.outsider, "/analytics/catalog/headcount", json!({}))
        .await
        .assert_status(403);
    put(
        &app,
        &staff.outsider,
        "/analytics/catalog/headcount/owner",
        json!({ "owner": "sub-sari" }),
    )
    .await
    .assert_status(403);

    // Looking is not managing: whoever may look may read the catalog, and may not change it.
    staff.hr.get(&app, "/analytics/catalog").await.assert_ok();
    put(&app, &staff.hr, "/analytics/catalog/headcount", json!({}))
        .await
        .assert_status(403);
    put(
        &app,
        &staff.hr,
        "/analytics/catalog/headcount/owner",
        json!({ "owner": "sub-sari" }),
    )
    .await
    .assert_status(403);
    put(&app, &staff.plain, "/analytics/catalog/headcount", json!({}))
        .await
        .assert_status(403);
    let kept = || async {
        in_tenant("maju-jaya", async || {
            manage_catalog::catalog(&ports(), scope).await.unwrap()
        })
        .await
    };
    assert!(
        kept().await.iter().all(|entry| entry.certification.is_none()),
        "nothing was written for someone who may not"
    );

    // Someone who sees no one but themselves may read the catalog, and is refused a metric that is not theirs.
    staff.plain.get(&app, "/analytics/catalog").await.assert_ok();
    staff
        .plain
        .get(&app, "/analytics/metrics/headcount")
        .await
        .assert_status(403);

    // The manager names an owner, then certifies; a metric nobody answers for is not certified.
    put(&app, &staff.manager, "/analytics/catalog/headcount", json!({}))
        .await
        .assert_status(422);
    put(
        &app,
        &staff.manager,
        "/analytics/catalog/headcount/owner",
        json!({ "owner": "sub-nobody" }),
    )
    .await
    .assert_status(422);
    put(
        &app,
        &staff.manager,
        "/analytics/catalog/headcount/owner",
        json!({ "owner": "sub-sari" }),
    )
    .await
    .assert_redirect();
    put(&app, &staff.manager, "/analytics/catalog/headcount", json!({}))
        .await
        .assert_redirect();
    put(&app, &staff.manager, "/analytics/catalog/nope", json!({}))
        .await
        .assert_status(404);
    // Money is certified against a figure someone holds, and says which.
    put(
        &app,
        &staff.manager,
        "/analytics/catalog/payroll_variance/owner",
        json!({ "owner": "sub-sari" }),
    )
    .await
    .assert_redirect();
    put(&app, &staff.manager, "/analytics/catalog/payroll_variance", json!({}))
        .await
        .assert_status(422);
    put(
        &app,
        &staff.manager,
        "/analytics/catalog/payroll_variance",
        json!({ "validation_note": "Cocok dengan pembukuan November" }),
    )
    .await
    .assert_redirect();
    // A body that names more than it may is refused whole.
    put(
        &app,
        &staff.manager,
        "/analytics/catalog/joiners",
        json!({ "tenant_id": 9, "state": "certified" }),
    )
    .await
    .assert_status(422);

    let after = kept().await;
    let state = |key: MetricKey| after.iter().find(|entry| entry.definition.key == key).unwrap().state;
    assert_eq!(state(MetricKey::Headcount), CertState::Certified);
    assert_eq!(state(MetricKey::PayrollVariance), CertState::Certified);
    assert_eq!(state(MetricKey::Joiners), CertState::Draft);
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn dashboard_page_shows_counts_start_and_the_cards_of_the_persona_it_offers(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let staff = Staff::open(&app, &platform).await;

    // The counts and the steps are still there, now with the board and its cards.
    let page = staff.hr.get(&app, "/dashboard").await.assert_ok().assert_inertia();
    page.component("Dashboard");
    assert_eq!(page.prop("counts.all").and_then(Value::as_u64), Some(8));
    assert!(page.prop("start").is_some_and(|start| start.is_array()));
    assert_eq!(page.prop("board.persona"), Some(&json!("hr")));
    assert_eq!(page.prop("board.offered"), Some(&json!(["hr", "executive"])));
    assert_eq!(page.prop("board.audience"), Some(&json!("company")));
    assert_eq!(
        page.prop("board.period"),
        Some(&json!({ "from": "2026-12-01", "to": "2026-12-14" }))
    );

    let loaded = carried(staff.hr.get(&app, "/dashboard").await).await;
    let names: Vec<&str> = cards(&loaded)
        .iter()
        .filter_map(|card| card["metric"].as_str())
        .collect();
    assert!(names.contains(&"headcount") && names.contains(&"turnover_rate"));
    assert!(
        !names.contains(&"payroll_variance"),
        "money is not shown before it is certified"
    );
    let headcount = cards(&loaded)
        .into_iter()
        .find(|card| card["metric"] == "headcount")
        .unwrap();
    assert_eq!(headcount["certified"], false);
    assert_eq!(headcount["state"], "ready");
    assert_eq!(
        headcount["figure"]["value"],
        json!({ "kind": "number", "value": 5.0, "unit": "people" })
    );
    assert_eq!(headcount["figure"]["trend"].as_array().map(Vec::len), Some(12));
    assert_eq!(headcount["figure"]["source"]["dataset"], "employees.roster");
    assert_clean("/dashboard", &loaded);

    // The persona asked for is taken when it is offered, and ignored when it is not.
    let page = staff
        .hr
        .get(&app, "/dashboard?persona=executive")
        .await
        .assert_ok()
        .assert_inertia();
    assert_eq!(page.prop("board.persona"), Some(&json!("executive")));
    let page = staff
        .hr
        .get(&app, "/dashboard?persona=manager")
        .await
        .assert_ok()
        .assert_inertia();
    assert_eq!(page.prop("board.persona"), Some(&json!("hr")));

    // A team lead has the team's, an ordinary employee has none, and who may not look is not given a board.
    let page = staff.team.get(&app, "/dashboard").await.assert_ok().assert_inertia();
    assert_eq!(page.prop("board.persona"), Some(&json!("manager")));
    let team = carried(staff.team.get(&app, "/dashboard").await).await;
    let headcount = cards(&team)
        .into_iter()
        .find(|card| card["metric"] == "headcount")
        .unwrap();
    assert_eq!(headcount["figure"]["value"]["value"], 1.0);
    let plain = carried(staff.plain.get(&app, "/dashboard").await).await;
    assert_eq!(plain["board"]["persona"], Value::Null);
    assert!(cards(&plain).is_empty());
    let outsider = carried(staff.outsider.get(&app, "/dashboard").await).await;
    assert_eq!(outsider["board"], Value::Null);
    assert!(cards(&outsider).is_empty());
    assert!(outsider["counts"].is_object(), "the counts are still his to see");
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn the_page_of_a_metric_hides_the_small_and_names_no_one(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let staff = Staff::open(&app, &platform).await;

    let props = carried(staff.hr.get(&app, "/analytics/metrics/headcount").await).await;
    assert_eq!(props["metric"]["key"], "headcount");
    assert_eq!(props["detail"]["card"]["metric"], "headcount");
    let branches = props["detail"]["branches"].as_array().expect("branches");
    let west = branches.iter().find(|group| group["label"] == "Cabang 1").unwrap();
    // Two people stand behind it: the number of them is told as "fewer than five", and no figure at all.
    assert_eq!(west["people"], "<5");
    assert_eq!(west["value"], Value::Null);
    let east = branches.iter().find(|group| group["label"] == "Cabang 2").unwrap();
    assert_eq!(east["people"], 6);
    assert!(
        props["detail"]["departments"]
            .as_array()
            .is_some_and(|groups| !groups.is_empty())
    );
    assert_clean("/analytics/metrics/headcount", &props);

    // Refused as the card is: narrower than the view, not yet certified, not there, not allowed.
    staff
        .team
        .get(&app, "/analytics/metrics/turnover_rate")
        .await
        .assert_status(403);
    staff
        .hr
        .get(&app, "/analytics/metrics/payroll_variance")
        .await
        .assert_status(404);
    staff.hr.get(&app, "/analytics/metrics/nope").await.assert_status(404);
    staff
        .outsider
        .get(&app, "/analytics/metrics/headcount")
        .await
        .assert_status(403);
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn the_catalog_lists_every_metric_with_its_state_and_owner_and_tells_the_manager_more(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let staff = Staff::open(&app, &platform).await;
    put(
        &app,
        &staff.manager,
        "/analytics/catalog/headcount/owner",
        json!({ "owner": "sub-sari" }),
    )
    .await
    .assert_redirect();
    put(
        &app,
        &staff.manager,
        "/analytics/catalog/headcount",
        json!({ "validation_note": "Cocok dengan daftar gaji" }),
    )
    .await
    .assert_redirect();

    let seen = carried(staff.manager.get(&app, "/analytics/catalog").await).await;
    assert_eq!(seen["can"]["manage"], true);
    let rows = seen["metrics"].as_array().expect("metrics");
    assert_eq!(rows.len(), 22);
    let headcount = rows.iter().find(|row| row["key"] == "headcount").unwrap();
    assert_eq!(headcount["state"], "certified");
    assert_eq!(headcount["standing"], "official");
    assert_eq!(headcount["owner"], "Sari Wijaya");
    assert_eq!(headcount["certified_by"], "Manajer Analitik");
    assert_eq!(headcount["certified_version"], 1);
    assert_eq!(headcount["note"], "Cocok dengan daftar gaji");
    let turnover = rows.iter().find(|row| row["key"] == "turnover_rate").unwrap();
    assert_eq!(
        (turnover["state"].as_str(), turnover["standing"].as_str()),
        (Some("draft"), Some("unofficial"))
    );
    assert_eq!(turnover["owner"], Value::Null);
    let payroll = rows.iter().find(|row| row["key"] == "payroll_gross_total").unwrap();
    assert_eq!(payroll["standing"], "hidden");
    assert!(
        seen["owners"]
            .as_array()
            .is_some_and(|owners| owners.iter().any(|owner| owner["label"] == "Sari Wijaya"))
    );

    // Whoever only looks reads the same list, without the choices of an owner and without the notes.
    let viewer = carried(staff.hr.get(&app, "/analytics/catalog").await).await;
    assert_eq!(viewer["can"]["manage"], false);
    assert_eq!(viewer["owners"], json!([]));
    let headcount = viewer["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["key"] == "headcount")
        .unwrap();
    assert_eq!(headcount["state"], "certified");
    assert_eq!(headcount["note"], Value::Null);
    assert_clean("/analytics/catalog", &viewer);
}
