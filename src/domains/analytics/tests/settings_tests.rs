//! The page of what a tenant sets about watching access: who may open it and who may change it, what it
//! carries before anything was set and after, what it refuses and says where, and that one tenant's
//! numbers are never another's.

use std::collections::BTreeSet;

use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::{Value, json};

use super::trail_tests::{AUDITOR, other_tenant};
use crate::domains::analytics::infrastructure::postgres_settings_repository::PostgresSettingsRepository;
use crate::domains::analytics::infrastructure::records::AnalyticsSetting;
use crate::domains::analytics::{AccessWatch, SettingsRepository as _, Thresholds, WorkingHours};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::workforce::{Person, joins, tenant};
use crate::testing::fixtures::{create, in_tenant, platform, tenant_id};
use sso_sas::testing::FakePlatform;

const MANAGER: &str = "sub-pengelola";
const VIEWER: &str = "sub-pembaca";

struct Staff {
    manager: Person,
    viewer: Person,
    auditor: Person,
}

impl Staff {
    async fn open(app: &Application, platform: &FakePlatform) -> Self {
        for (sub, name) in [
            (MANAGER, "Pengelola Analitik"),
            (VIEWER, "Pembaca Analitik"),
            (AUDITOR, "Auditor Intan"),
        ] {
            joins(platform, sub, name);
        }

        Self {
            manager: Person::with(
                app,
                platform,
                MANAGER,
                &[permission::ANALYTICS_MANAGE, permission::ANALYTICS_VIEW],
            )
            .await,
            viewer: Person::with(app, platform, VIEWER, &[permission::ANALYTICS_VIEW]).await,
            auditor: Person::with(
                app,
                platform,
                AUDITOR,
                &[permission::AUDIT_VIEW, permission::AUDIT_MANAGE],
            )
            .await,
        }
    }
}

const PATH: &str = "/analytics/settings";

fn put(app: &Application, who: &Person, body: Value) -> TestRequest {
    let mut body = body;
    if body.get("tenant").is_none() {
        body["tenant"] = json!(tenant_id("maju-jaya"));
    }

    app.put(PATH)
        .with_cookies_from(&who.cookies)
        .from(PATH)
        .header("accept", "application/json")
        .json(body)
}

fn form(parts: Value) -> Value {
    let mut base = json!({
        "burst_accesses": 30,
        "burst_minutes": 10,
        "distinct_employees": 50,
        "refusals": 3,
        "hours_from": 7,
        "hours_until": 19,
        "weekend_rest": true,
    });
    for (key, value) in parts.as_object().cloned().unwrap_or_default() {
        base[key] = value;
    }

    base
}

async fn open(app: &Application, who: &Person) -> TestResponse {
    who.get(app, PATH).await
}

async fn loaded(app: &Application, who: &Person) -> laravel::inertia::AssertablePage {
    open(app, who)
        .await
        .assert_ok()
        .assert_inertia()
        .load_deferred_props()
        .await
}

fn props(page: &laravel::inertia::AssertablePage) -> Value {
    serde_json::to_value(&page.page().props).unwrap()
}

async fn kept() -> AccessWatch {
    let scope = TenantScope::of(&tenant().await);
    in_tenant("maju-jaya", async || {
        PostgresSettingsRepository.watch(scope).await.unwrap()
    })
    .await
}

async fn rows() -> Vec<AnalyticsSetting> {
    in_tenant("maju-jaya", async || AnalyticsSetting::query().get().await.unwrap()).await
}

async fn trail() -> Vec<AuditEvent> {
    in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq("analytics.settings_saved"))
            .get()
            .await
            .unwrap()
    })
    .await
}

fn refused_fields(response: &TestResponse) -> BTreeSet<String> {
    let body: Value = serde_json::from_str(&response.text()).expect("a JSON answer");

    body["errors"]
        .as_object()
        .map(|errors| errors.keys().cloned().collect())
        .unwrap_or_default()
}

fn keys_of(value: &Value, found: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                found.insert(key.clone());
                keys_of(inner, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| keys_of(item, found)),
        _ => {}
    }
}

#[laravel::test(app = create)]
async fn only_whoever_manages_analytics_opens_or_changes_the_settings(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let staff = Staff::open(&app, &platform).await;

    for who in [&staff.viewer, &staff.auditor] {
        open(&app, who).await.assert_status(403);
        put(&app, who, form(json!({ "burst_accesses": 40 })))
            .await
            .assert_status(403);
    }
    assert!(rows().await.is_empty(), "something was written without the permission");
    assert!(trail().await.is_empty());

    open(&app, &staff.manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("analytics/settings/Show");
}

#[laravel::test(app = create)]
async fn the_page_carries_the_codes_numbers_until_the_tenant_sets_its_own(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let staff = Staff::open(&app, &platform).await;

    let page = loaded(&app, &staff.manager).await;
    let found = props(&page);
    let defaults = json!({
        "burst_accesses": 30, "burst_minutes": 10, "distinct_employees": 50, "refusals": 3,
        "hours_from": 7, "hours_until": 19, "weekend_rest": true
    });
    assert_eq!(found["settings"], defaults);
    assert_eq!(found["defaults"], defaults);
    assert_eq!(found["customized"], false);
    assert_eq!(found["limits"]["burst_accesses"], json!([10, 200]));
    assert_eq!(found["limits"]["burst_minutes"], json!([1, 60]));
    assert_eq!(found["limits"]["distinct_employees"], json!([10, 500]));
    assert_eq!(found["limits"]["refusals"], json!([2, 20]));
    assert_eq!(found["limits"]["hours_from"], json!([0, 23]));
    assert_eq!(found["limits"]["hours_until"], json!([1, 24]));

    put(
        &app,
        &staff.manager,
        form(json!({ "burst_accesses": 45, "hours_from": 9, "weekend_rest": false })),
    )
    .await
    .assert_redirect();
    let page = loaded(&app, &staff.manager).await;
    let found = props(&page);
    assert_eq!(found["settings"]["burst_accesses"], 45);
    assert_eq!(found["settings"]["hours_from"], 9);
    assert_eq!(found["settings"]["weekend_rest"], false);
    assert_eq!(found["customized"], true);
    // What the code has stays what the code has, to be set back to.
    assert_eq!(found["defaults"], defaults);
}

#[laravel::test(app = create)]
async fn a_change_is_kept_and_written_down_by_name_and_the_same_again_writes_nothing(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let staff = Staff::open(&app, &platform).await;

    put(
        &app,
        &staff.manager,
        form(json!({ "burst_accesses": 60, "burst_minutes": 15, "hours_until": 20 })),
    )
    .await
    .assert_redirect();

    let now = kept().await;
    assert_eq!(
        now,
        AccessWatch {
            thresholds: Thresholds {
                burst_accesses: 60,
                burst_minutes: 15,
                ..Thresholds::default()
            },
            hours: WorkingHours {
                until: 20,
                ..WorkingHours::default()
            },
        }
    );
    let written = trail().await;
    assert_eq!(written.len(), 1);
    assert_eq!(
        written[0].meta.0,
        json!({ "changed": ["anomaly_burst_accesses", "anomaly_burst_minutes", "export_hours_until"] })
    );
    assert_eq!(written[0].actor_sub.as_deref(), Some(MANAGER));
    // The trail has the names and not the numbers.
    assert!(!written[0].meta.0.to_string().contains("60"));

    put(
        &app,
        &staff.manager,
        form(json!({ "burst_accesses": 60, "burst_minutes": 15, "hours_until": 20 })),
    )
    .await
    .assert_redirect();
    assert_eq!(trail().await.len(), 1);
    assert_eq!(rows().await.len(), 1);
}

#[laravel::test(app = create)]
async fn what_is_out_of_bounds_is_refused_beside_its_field_and_nothing_is_kept(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let staff = Staff::open(&app, &platform).await;

    for (field, value) in [
        ("burst_accesses", json!(9)),
        ("burst_accesses", json!(201)),
        ("burst_accesses", json!(0)),
        ("burst_accesses", json!(-5)),
        ("burst_minutes", json!(0)),
        ("burst_minutes", json!(61)),
        ("distinct_employees", json!(9)),
        ("distinct_employees", json!(501)),
        ("refusals", json!(1)),
        ("refusals", json!(21)),
        ("hours_from", json!(24)),
        ("hours_from", json!(-1)),
        ("hours_until", json!(0)),
        ("hours_until", json!(25)),
        ("burst_accesses", json!("banyak")),
        ("burst_accesses", json!(12.5)),
    ] {
        let answer = put(&app, &staff.manager, form(json!({ field: value.clone() }))).await;
        answer.assert_status(422);
        assert_eq!(
            refused_fields(&answer),
            BTreeSet::from([field.to_owned()]),
            "{field} = {value}"
        );
    }

    // Starting at or after the end is said about the hours, not about a number.
    for (from, until) in [(19, 7), (8, 8), (23, 23)] {
        let answer = put(
            &app,
            &staff.manager,
            form(json!({ "hours_from": from, "hours_until": until })),
        )
        .await;
        answer.assert_status(422);
        assert_eq!(
            refused_fields(&answer),
            BTreeSet::from(["hours".to_owned()]),
            "{from}-{until}"
        );
    }

    // Left out, or with what the form does not have: not a form.
    let mut without = form(json!({}));
    without.as_object_mut().unwrap().remove("refusals");
    put(&app, &staff.manager, without).await.assert_status(422);
    put(&app, &staff.manager, form(json!({ "privacy_threshold": 3 })))
        .await
        .assert_status(422);

    assert!(rows().await.is_empty());
    assert!(trail().await.is_empty());
    assert_eq!(kept().await, AccessWatch::default());
}

#[laravel::test(app = create)]
async fn a_form_opened_for_another_organisation_changes_nothing_here(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let staff = Staff::open(&app, &platform).await;
    let other = other_tenant().await;

    put(
        &app,
        &staff.manager,
        form(json!({ "burst_accesses": 77, "tenant": other.sso_tenant_id })),
    )
    .await
    .assert_status(409);
    assert!(rows().await.is_empty());

    // And what is saved here is not found in the other's database.
    put(&app, &staff.manager, form(json!({ "burst_accesses": 77 })))
        .await
        .assert_redirect();
    let theirs = in_tenant("sentosa", async || {
        PostgresSettingsRepository.watch(TenantScope::of(&other)).await.unwrap()
    })
    .await;
    assert_eq!(theirs, AccessWatch::default());
    assert_eq!(kept().await.thresholds.burst_accesses, 77);
}

#[laravel::test(app = create)]
async fn the_page_carries_the_settings_and_nothing_else(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let staff = Staff::open(&app, &platform).await;

    let page = loaded(&app, &staff.manager).await;
    let mut seen = BTreeSet::new();
    keys_of(&props(&page), &mut seen);
    for banned in [
        "sub",
        "user_id",
        "actor_sub",
        "privacy_threshold",
        "output_retention_days",
        "secret",
    ] {
        assert!(!seen.contains(banned), "the page carries {banned}: {seen:?}");
    }
}
