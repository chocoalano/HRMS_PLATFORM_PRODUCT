//! The pages of reports, runs, exports and the log of exports. They are the use cases of the API behind
//! a signed-in session: what a person may do there is what the server finds out of them, and what a
//! page carries is only what a person may read.

use laravel::model::update;
use laravel::queue;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::ToSpan;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::audience_tests::{World, world};
use super::export_tests::{
    APPROVER, ASKER, EXPORTER, KEEPER, TRUSTED, hold, internal, ready, rows, sensitive, staff, trail,
};
use super::run_tests::work;
use crate::domains::analytics::infrastructure::postgres_grant_repository::PostgresGrantRepository;
use crate::domains::analytics::infrastructure::postgres_report_repository::PostgresReportRepository;
use crate::domains::analytics::infrastructure::postgres_run_repository::PostgresRunRepository;
use crate::domains::analytics::infrastructure::records::{AnalyticsExportRequest, AnalyticsReportDefinition};
use crate::domains::analytics::{
    Classification, ExportFormat, GrantRepository as _, NewGrant, NewReport, NewRun, ReportRepository as _, RunKind,
    RunRepository as _, Verdict, allowlist,
};
use crate::shared::auth::access::permission;
use crate::shared::notifications::InAppNotification;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::{create, in_tenant, platform, sign_in, tenant_id};
use laravel::model::create;

/// What a signed-in person is, to the pages: their cookies.
async fn login(app: &Application, platform: &FakePlatform, sub: &str) -> TestResponse {
    let cookies = sign_in(app, platform, sub).await;
    // Sari is in two tenants, and says which one she works in.
    if sub == "sub-sari" {
        app.post("/workspace")
            .with_cookies_from(&cookies)
            .form([("tenant", tenant_id("maju-jaya"))])
            .await
            .assert_redirect();
    }

    cookies
}

/// A page's own write, as the browser's client sends it: JSON, saying which tenant the page was opened for.
fn stamped(mut body: Value) -> Value {
    body["tenant"] = json!(tenant_id("maju-jaya"));

    body
}

fn post(app: &Application, who: &TestResponse, path: &str, body: Value) -> TestRequest {
    app.post(path)
        .with_cookies_from(who)
        .from("/analytics/reports")
        .json(stamped(body))
}

fn put(app: &Application, who: &TestResponse, path: &str, body: Value) -> TestRequest {
    app.put(path)
        .with_cookies_from(who)
        .from("/analytics/reports")
        .json(stamped(body))
}

fn roster_spec() -> Value {
    json!({ "dataset": "employees.roster", "fields": ["number", "name", "branch_id"] })
}

fn this_month() -> Value {
    json!({ "from": "2026-12-01", "to": "2026-12-14" })
}

fn on_branch(branch: u64) -> Value {
    json!([{ "op": "is", "field": "branch_id", "value": { "type": "int", "value": branch } }])
}

/// The company the tests of the pages share, and how its people sign in.
struct Pages<'a> {
    app: &'a Application,
    platform: &'a FakePlatform,
    world: World,
}

impl<'a> Pages<'a> {
    /// Keep the platform's answers (`platform.serve()`) and the fake disk alive for as long as this is used.
    async fn open(app: &'a Application, platform: &'a FakePlatform) -> Self {
        let world = world(app, platform).await;
        staff().await;

        Self { app, platform, world }
    }

    async fn as_(&self, sub: &str) -> TestResponse {
        login(self.app, self.platform, sub).await
    }

    fn page(&self, who: &TestResponse, path: &str) -> TestRequest {
        self.app.get(path).with_cookies_from(who)
    }
}

/// Saves a report through its page, and says which it is.
async fn composed(pages: &Pages<'_>, who: &TestResponse, name: &str, spec: Value) -> String {
    let page = post(
        pages.app,
        who,
        "/analytics/reports",
        json!({ "name": name, "spec": spec }),
    )
    .follow_redirects()
    .await
    .assert_ok()
    .assert_inertia();

    page.component("analytics/reports/Show");
    page.prop("report.id")
        .and_then(Value::as_str)
        .expect("the report is open")
        .to_owned()
}

// Who may open what.

#[laravel::test(app = create)]
async fn reports_pages_require_analytics_view(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let pages = Pages::open(&app, &platform).await;
    let made = ready(&pages.world, ASKER, internal()).await;
    let (report, run) = (made.0.definition.public_id.clone(), made.1.public_id.clone());
    // Budi may read the trail and the numbers of people, and may not look at analytics.
    let budi = pages.as_(TRUSTED).await;
    let sari = pages.as_(ASKER).await;

    for path in [
        "/analytics/reports".to_owned(),
        format!("/analytics/reports/{report}"),
        format!("/analytics/runs/{run}"),
    ] {
        pages.page(&budi, &path).await.assert_status(403);
    }
    // The file is the grant's to judge, and he has none: it is not there for him.
    pages
        .page(&budi, &format!("/analytics/runs/{run}/file?export=1"))
        .await
        .assert_status(404);
    for (path, body) in [
        (
            "/analytics/reports".to_owned(),
            json!({ "name": "X", "spec": roster_spec() }),
        ),
        (format!("/analytics/reports/{report}/previews"), json!({})),
        (format!("/analytics/reports/{report}/runs"), json!({})),
        (format!("/analytics/runs/{run}/exports"), json!({ "format": "csv" })),
    ] {
        post(pages.app, &budi, &path, body).await.assert_status(403);
    }
    put(
        pages.app,
        &budi,
        &format!("/analytics/runs/{run}/exports/1"),
        json!({ "decision": "revoke" }),
    )
    .await
    .assert_status(403);
    assert!(
        in_tenant("maju-jaya", async || AnalyticsReportDefinition::query()
            .count()
            .await
            .unwrap())
        .await
            == 1,
        "nothing was saved for someone who may not look"
    );

    pages
        .page(&sari, "/analytics/reports")
        .await
        .assert_ok()
        .assert_inertia()
        .component("analytics/reports/Index");

    // The log is for those who read the trail, and for them alone.
    pages
        .page(&budi, "/audit/exports")
        .await
        .assert_ok()
        .assert_inertia()
        .component("analytics/exports/Index");
    for sub in [ASKER, APPROVER, EXPORTER, KEEPER] {
        let person = pages.as_(sub).await;
        pages.page(&person, "/audit/exports").await.assert_status(403);
    }
}

#[laravel::test(app = create)]
async fn a_report_is_composed_run_and_followed_through_the_pages(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let pages = Pages::open(&app, &platform).await;
    let queued = queue::fake();
    let sari = pages.as_(ASKER).await;
    let report = composed(&pages, &sari, "Daftar karyawan", roster_spec()).await;

    // The list is a deferred prop, and the builder is offered the dataset's allowlist.
    let index = pages
        .page(&sari, "/analytics/reports")
        .await
        .assert_ok()
        .assert_inertia();
    index.has("datasets").missing("reports");
    let listed = index.load_deferred_props().await;
    listed
        .has_count("reports", 1)
        .equals("reports.0.name", "Daftar karyawan");
    listed
        .equals("reports.0.mine", true)
        .equals("reports.0.visibility", "private");

    // A preview comes back once, as flash, with no more than 50 rows and the view it was read through.
    let previewed = post(
        pages.app,
        &sari,
        &format!("/analytics/reports/{report}/previews"),
        json!({ "period": this_month() }),
    )
    .follow_redirects()
    .await
    .assert_ok()
    .assert_inertia();
    previewed
        .component("analytics/reports/Show")
        .has_flash("report_preview.rows");
    previewed
        .flash("report_preview.total", 8)
        .flash("report_preview.columns", json!(["number", "name", "branch_id"]))
        .flash("report_preview.effective_scope.audience", "company");
    assert!(
        previewed.page().flash["report_preview"]["rows"]
            .as_array()
            .unwrap()
            .len()
            <= 50
    );
    // It is not kept: the page asked again has no rows.
    pages
        .page(&sari, &format!("/analytics/reports/{report}"))
        .await
        .assert_ok()
        .assert_inertia()
        .missing_flash("report_preview");

    // A run is handed to a job, and its page says it is waiting.
    let run = post(
        pages.app,
        &sari,
        &format!("/analytics/reports/{report}/runs"),
        json!({ "period": this_month(), "purpose": "Rapat bulanan" }),
    )
    .follow_redirects()
    .await
    .assert_ok()
    .assert_inertia();
    run.component("analytics/runs/Show")
        .equals("run.status", "queued")
        .equals("run.kind", "run")
        .equals("run.report_id", report.clone())
        .equals("report.name", "Daftar karyawan")
        .equals("run.output_available", false);
    let id = run.prop("run.id").and_then(Value::as_str).unwrap().to_owned();
    run.deferred("default", &["exports"]);

    work(&queued).await;
    let done = pages
        .page(&sari, &format!("/analytics/runs/{id}"))
        .await
        .assert_ok()
        .assert_inertia();
    done.equals("run.status", "succeeded")
        .equals("run.row_count", 8)
        .equals("run.output_available", true)
        .equals("run.effective_scope.audience", "company");
    // What the page of a report lists of the person's runs.
    let history = pages
        .page(&sari, &format!("/analytics/reports/{report}"))
        .await
        .assert_ok()
        .assert_inertia()
        .load_deferred_props()
        .await;
    history.has_count("runs", 1).equals("runs.0.id", id.clone());

    // The run is the person's own: someone who may look at analytics finds nothing at its address.
    let dewi = pages.as_(APPROVER).await;
    pages
        .page(&dewi, &format!("/analytics/runs/{id}"))
        .await
        .assert_status(404);
    pages
        .page(&dewi, &format!("/analytics/reports/{report}"))
        .await
        .assert_status(404);
    pages
        .page(&sari, "/analytics/runs/no-such-run")
        .await
        .assert_status(404);

    // A new version, a share only the manager makes, and putting it away.
    put(
        pages.app,
        &sari,
        &format!("/analytics/reports/{report}"),
        json!({ "name": "Daftar karyawan", "spec": { "dataset": "employees.roster", "fields": ["number"] } }),
    )
    .follow_redirects()
    .await
    .assert_ok()
    .assert_inertia()
    .equals("report.version", 2);
    put(
        pages.app,
        &sari,
        &format!("/analytics/reports/{report}/visibility"),
        json!({ "visibility": "shared" }),
    )
    .await
    .assert_status(403);
    let archived = pages
        .app
        .delete(format!("/analytics/reports/{report}"))
        .with_cookies_from(&sari)
        .from("/analytics/reports")
        .json(stamped(json!({})))
        .follow_redirects()
        .await
        .assert_ok()
        .assert_inertia()
        .load_deferred_props()
        .await;
    archived.has_count("reports", 0);
}

#[laravel::test(app = create)]
async fn a_branch_holder_asking_for_another_branch_gets_nothing_through_the_pages(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let pages = Pages::open(&app, &platform).await;
    let queued = queue::fake();
    let cabang = pages.as_("sub-cabang").await;
    let report = composed(&pages, &cabang, "Cabang barat", roster_spec()).await;
    let (barat, timur) = (pages.world.barat, pages.world.timur);

    // Their own branch: two people, and the view says whose.
    post(
        pages.app,
        &cabang,
        &format!("/analytics/reports/{report}/previews"),
        json!({ "period": this_month() }),
    )
    .follow_redirects()
    .await
    .assert_ok()
    .assert_inertia()
    .flash("report_preview.total", 2)
    .flash("report_preview.effective_scope.audience", "branches")
    .flash("report_preview.effective_scope.branches", json!([barat]));

    // The other branch: no rows, and the view is still their own.
    let refused = post(
        pages.app,
        &cabang,
        &format!("/analytics/reports/{report}/previews"),
        json!({ "period": this_month(), "filters": on_branch(timur) }),
    )
    .follow_redirects()
    .await
    .assert_ok()
    .assert_inertia();
    refused
        .flash("report_preview.total", 0)
        .flash("report_preview.rows", json!([]))
        .flash("report_preview.effective_scope.branches", json!([barat]));

    // The same through a run and its job.
    let run = post(
        pages.app,
        &cabang,
        &format!("/analytics/reports/{report}/runs"),
        json!({ "period": this_month(), "filters": on_branch(timur) }),
    )
    .follow_redirects()
    .await
    .assert_ok()
    .assert_inertia();
    let id = run.prop("run.id").and_then(Value::as_str).unwrap().to_owned();
    work(&queued).await;
    pages
        .page(&cabang, &format!("/analytics/runs/{id}"))
        .await
        .assert_ok()
        .assert_inertia()
        .equals("run.status", "succeeded")
        .equals("run.row_count", 0)
        .equals("run.effective_scope.branches", json!([barat]))
        .equals("run.effective_scope.audience", "branches");

    // A view this narrow is offered no dataset of the whole company.
    let offered = pages
        .page(&cabang, "/analytics/reports")
        .await
        .assert_ok()
        .assert_inertia();
    offered
        .equals("reach.audience", "branches")
        .equals("reach.branches", json!([barat]));
    let keys: Vec<String> = offered
        .prop("datasets")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .map(|set| set["key"].as_str().unwrap().to_owned())
        .collect();
    assert!(keys.contains(&"employees.roster".to_owned()));
    assert!(!keys.iter().any(|key| key.starts_with("payroll.")), "{keys:?}");
}

#[laravel::test(app = create)]
async fn a_report_that_names_what_it_may_not_is_refused_and_nothing_is_saved(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let pages = Pages::open(&app, &platform).await;
    let sari = pages.as_(ASKER).await;
    let before = in_tenant("maju-jaya", async || {
        AnalyticsReportDefinition::query().count().await.unwrap()
    })
    .await;

    for spec in [
        json!({ "dataset": "employees.roster", "fields": ["nik"] }),
        json!({ "dataset": "payroll.person_figures", "fields": ["number", "base_salary"] }),
        json!({ "dataset": "employees.roster", "fields": ["number"], "tenant_id": 2 }),
        json!({ "dataset": "employees.roster", "fields": ["number"], "filters": [{ "op": "is", "field": "name", "branch_ids": [1], "value": { "type": "text", "value": "x" } }] }),
        json!({ "dataset": "no.such", "fields": ["number"] }),
    ] {
        post(
            pages.app,
            &sari,
            "/analytics/reports",
            json!({ "name": "Salah", "spec": spec }),
        )
        .header("accept", "application/json")
        .await
        .assert_status(422);
    }
    // A body that names a tenant or a branch of its own is refused whole.
    post(
        pages.app,
        &sari,
        "/analytics/reports",
        json!({ "name": "Salah", "spec": roster_spec(), "tenant_id": 1 }),
    )
    .header("accept", "application/json")
    .await
    .assert_status(422);
    assert_eq!(
        in_tenant("maju-jaya", async || AnalyticsReportDefinition::query()
            .count()
            .await
            .unwrap())
        .await,
        before
    );

    // A filter that is not for this report is said beside the field, and no run is written.
    let report = composed(&pages, &sari, "Sah", roster_spec()).await;
    post(
        pages.app,
        &sari,
        &format!("/analytics/reports/{report}/runs"),
        json!({ "filters": [{ "op": "is", "field": "tenant_id", "value": { "type": "int", "value": 1 } }] }),
    )
    .header("accept", "application/json")
    .await
    .assert_status(422);
    post(
        pages.app,
        &sari,
        &format!("/analytics/reports/{report}/runs"),
        json!({ "period": { "from": "2026-12-31", "to": "2026-12-01" } }),
    )
    .header("accept", "application/json")
    .await
    .assert_status(422);
}

// The file.

#[laravel::test(app = create)]
async fn run_file_is_served_only_to_requester_while_grant_valid(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let pages = Pages::open(&app, &platform).await;
    let sari = pages.as_(ASKER).await;
    let made = ready(&pages.world, ASKER, internal()).await;
    let run = made.1.public_id.clone();

    let asked = post(
        pages.app,
        &sari,
        &format!("/analytics/runs/{run}/exports"),
        json!({ "format": "csv" }),
    )
    .follow_redirects()
    .await
    .assert_ok()
    .assert_inertia();
    asked.component("analytics/runs/Show");
    let grant = rows().await[0].id;
    let listed = asked.load_deferred_props().await;
    listed
        .has_count("exports", 1)
        .equals("exports.0.id", grant)
        .equals("exports.0.status", "approved")
        .equals("exports.0.class", "internal")
        .equals("exports.0.downloads_left", 1);
    let address = format!("/analytics/runs/{run}/file?export={grant}");

    // Someone else who looks at analytics, and a call that says no grant, find nothing.
    let dewi = pages.as_(APPROVER).await;
    pages.page(&dewi, &address).await.assert_status(404);
    pages
        .page(&sari, &format!("/analytics/runs/{run}/file"))
        .await
        .assert_status(404);
    pages
        .page(&sari, &format!("/analytics/runs/{run}/file?export=999999"))
        .await
        .assert_status(404);

    // The one who asked takes it once, with the mark of the grant on it.
    let token = rows().await[0].watermark.clone().unwrap();
    let taken = pages.page(&sari, &address).await;
    taken
        .assert_ok()
        .assert_download(&format!("laporan-ekspor-{grant}.csv"))
        .assert_header_contains("cache-control", "no-store");
    assert!(taken.text().contains("RAHASIA"), "{}", taken.text());
    assert!(taken.text().contains(&token));

    // Not twice, and the second try is written down.
    pages.page(&sari, &address).await.assert_status(410);
    let written: Vec<String> = trail().await.into_iter().map(|(action, _)| action).collect();
    assert_eq!(
        written,
        [
            "analytics.report_export_requested",
            "analytics.report_export_downloaded",
            "analytics.report_export_refused"
        ]
    );

    // A grant that has lapsed is not served.
    let lapsed = post(
        pages.app,
        &sari,
        &format!("/analytics/runs/{run}/exports"),
        json!({ "format": "csv" }),
    )
    .await;
    lapsed.assert_redirect();
    let second = rows().await[1].id;
    in_tenant("maju-jaya", async || {
        update!(AnalyticsExportRequest::query().filter(AnalyticsExportRequest::id.eq(second)) {
            expires_at: Some(laravel::now().timestamp() + (-1_i64).hours()),
        })
        .await
        .unwrap();
    })
    .await;
    pages
        .page(&sari, &format!("/analytics/runs/{run}/file?export={second}"))
        .await
        .assert_status(410);

    // A grant taken back by whoever keeps the trail is not served either.
    post(
        pages.app,
        &sari,
        &format!("/analytics/runs/{run}/exports"),
        json!({ "format": "csv" }),
    )
    .await
    .assert_redirect();
    let third = rows().await[2].id;
    let tamu = pages.as_(KEEPER).await;
    put(
        pages.app,
        &tamu,
        &format!("/analytics/runs/{run}/exports/{third}"),
        json!({ "decision": "revoke" }),
    )
    .await
    .assert_redirect();
    pages
        .page(&sari, &format!("/analytics/runs/{run}/file?export={third}"))
        .await
        .assert_status(403);
}

#[laravel::test(app = create)]
async fn a_sensitive_export_waits_for_another_person_and_is_decided_on_the_page(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let pages = Pages::open(&app, &platform).await;
    let sari = pages.as_(ASKER).await;
    let made = ready(&pages.world, ASKER, sensitive()).await;
    let run = made.1.public_id.clone();
    let ask = format!("/analytics/runs/{run}/exports");

    // Money is not asked for without saying what for.
    post(pages.app, &sari, &ask, json!({ "format": "csv" }))
        .header("accept", "application/json")
        .await
        .assert_status(422);
    assert!(rows().await.is_empty());

    post(
        pages.app,
        &sari,
        &ask,
        json!({ "format": "csv", "purpose": "Rapat direksi" }),
    )
    .follow_redirects()
    .await
    .assert_ok()
    .assert_inertia()
    .component("analytics/runs/Show");
    let grant = rows().await[0].id;
    assert_eq!(rows().await[0].decision, "pending");
    let address = format!("/analytics/runs/{run}/file?export={grant}");
    pages.page(&sari, &address).await.assert_status(403);

    // Who may agree to it sees it, and the one who asked does not.
    let dewi = pages.as_(APPROVER).await;
    let waiting = pages
        .page(&dewi, "/analytics/reports")
        .await
        .assert_ok()
        .assert_inertia()
        .load_deferred_props()
        .await;
    waiting
        .has_count("awaiting", 1)
        .equals("awaiting.0.id", grant)
        .equals("awaiting.0.run_id", run.clone())
        .equals("awaiting.0.asker", "Sari Wijaya")
        .equals("awaiting.0.class", "sensitive")
        .equals("awaiting.0.purpose", "Rapat direksi");
    pages
        .page(&sari, "/analytics/reports")
        .await
        .assert_ok()
        .assert_inertia()
        .load_deferred_props()
        .await
        .has_count("awaiting", 0);
    // Eko may export and is not trusted with the numbers; the asker is neither.
    let eko = pages.as_(EXPORTER).await;
    pages
        .page(&eko, "/analytics/reports")
        .await
        .assert_ok()
        .assert_inertia()
        .load_deferred_props()
        .await
        .has_count("awaiting", 0);
    for who in [&eko, &sari] {
        put(
            pages.app,
            who,
            &format!("{ask}/{grant}"),
            json!({ "decision": "approve" }),
        )
        .await
        .assert_status(403);
    }
    assert_eq!(rows().await[0].decision, "pending");

    put(
        pages.app,
        &dewi,
        &format!("{ask}/{grant}"),
        json!({ "decision": "approve" }),
    )
    .await
    .assert_redirect();
    assert_eq!(rows().await[0].decision, "approved");
    assert_eq!(rows().await[0].decided_by_sub.as_deref(), Some(APPROVER));
    let taken = pages.page(&sari, &address).await;
    taken
        .assert_ok()
        .assert_download(&format!("laporan-ekspor-{grant}.csv"));
    assert!(taken.text().contains("RAHASIA"));
}

// What a page carries.

/// Every key under the value, however deep.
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

const OWN: [&str; 14] = [
    "tenant",
    "can",
    "datasets",
    "reach",
    "reports",
    "awaiting",
    "report",
    "runs",
    "run",
    "exports",
    "log",
    "confidential_needs_approval",
    "errors",
    "flash",
];

#[laravel::test(app = create)]
async fn inertia_props_contain_no_forbidden_fields(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let pages = Pages::open(&app, &platform).await;
    let sari = pages.as_(ASKER).await;
    let budi = pages.as_(TRUSTED).await;
    let made = ready(&pages.world, ASKER, sensitive()).await;
    let run = made.1.public_id.clone();
    let report = made.0.definition.public_id.clone();
    post(
        pages.app,
        &sari,
        &format!("/analytics/runs/{run}/exports"),
        json!({ "format": "csv", "purpose": "Rapat" }),
    )
    .await
    .assert_redirect();
    let token = rows().await[0].watermark.clone().unwrap();

    let mut seen = Vec::new();
    for (who, path) in [
        (&sari, "/analytics/reports".to_owned()),
        (&sari, format!("/analytics/reports/{report}")),
        (&sari, format!("/analytics/runs/{run}")),
        (&budi, "/audit/exports".to_owned()),
    ] {
        let page = pages.page(who, &path).await.assert_ok().assert_inertia();
        let loaded = page.load_deferred_props().await;
        for props in [&page.page().props, &loaded.page().props] {
            for (name, value) in props.iter().filter(|(name, _)| OWN.contains(&name.as_str())) {
                let mut names = Vec::new();
                keys(value, &mut names);
                let mut texts = Vec::new();
                strings(value, &mut texts);
                seen.push((path.clone(), name.clone(), names, texts));
            }
        }
    }
    assert!(seen.iter().any(|(_, name, _, _)| name == "datasets"));
    assert!(seen.iter().any(|(_, name, _, _)| name == "exports"));
    assert!(seen.iter().any(|(_, name, _, _)| name == "log"));

    let forbidden = [
        "watermark",
        "output_file",
        "restricted",
        "secret",
        "password",
        "token",
        "tenant_id",
        "employee_id",
        "nik",
        "npwp",
        "bpjs",
        "bank_account",
        "base_salary",
        "requested_by_sub",
        "owner_sub",
        "decided_by_sub",
    ];
    for (path, name, names, texts) in &seen {
        for key in names {
            assert!(!forbidden.contains(&key.as_str()), "{path}: `{name}` carries `{key}`");
        }
        for text in texts {
            assert!(
                !text.contains("tenants/"),
                "{path}: `{name}` shows a vault path: {text}"
            );
            assert!(!text.contains(&token), "{path}: `{name}` shows the mark of a file");
            assert!(!text.contains("sub-"), "{path}: `{name}` shows an account id: {text}");
        }
    }

    // What the builder is offered is the allowlist of each dataset and nothing the dataset also holds.
    let index = pages
        .page(&sari, "/analytics/reports")
        .await
        .assert_ok()
        .assert_inertia();
    let sets = index.prop("datasets").and_then(Value::as_array).unwrap().clone();
    assert_eq!(sets.len(), 14);
    for set in &sets {
        let allowed = allowlist(set["key"].as_str().unwrap()).unwrap();
        let offered: Vec<&str> = set["fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|field| field["name"].as_str().unwrap())
            .collect();
        assert_eq!(offered, allowed.names(), "{}", set["key"]);
        for field in set["fields"].as_array().unwrap() {
            assert!(["internal", "confidential", "sensitive"].contains(&field["class"].as_str().unwrap()));
        }
    }

    // A person whose view is a branch's is offered fewer of them.
    let cabang = pages.as_("sub-cabang").await;
    let narrow = pages
        .page(&cabang, "/analytics/reports")
        .await
        .assert_ok()
        .assert_inertia();
    let few = narrow.prop("datasets").and_then(Value::as_array).unwrap().len();
    assert!((1..14).contains(&few), "{few}");
}

// Another tenant's rows.

#[laravel::test(app = create)]
async fn pages_show_no_row_of_another_tenant(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let pages = Pages::open(&app, &platform).await;
    let sari = pages.as_(ASKER).await;
    let budi = pages.as_(TRUSTED).await;
    let own = ready(&pages.world, ASKER, internal()).await;
    let own_grant = {
        post(
            pages.app,
            &sari,
            &format!("/analytics/runs/{}/exports", own.1.public_id),
            json!({ "format": "csv" }),
        )
        .await
        .assert_redirect();
        rows().await[0].id
    };

    let sentosa = match Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("sentosa")))
        .await
        .unwrap()
    {
        Some(tenant) => tenant,
        None => create!(Tenant {
            sso_tenant_id: tenant_id("sentosa"),
            name: "sentosa",
        })
        .await
        .unwrap(),
    };
    // Rows of another tenant in this very database, as a leak would leave them.
    let (report, run) = in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&sentosa);
        let report = PostgresReportRepository
            .create(
                scope,
                NewReport {
                    name: "Laporan Sentosa".to_owned(),
                    owner_sub: ASKER.to_owned(),
                    spec: internal(),
                },
            )
            .await
            .unwrap();
        let run = PostgresRunRepository
            .create(
                scope,
                NewRun {
                    definition_id: report.definition.id,
                    report_version: 1,
                    dataset: "employees.roster".to_owned(),
                    kind: RunKind::Run,
                    requested_by_sub: ASKER.to_owned(),
                    params: super::run_tests::december(),
                    purpose: None,
                    correlation_id: "x".to_owned(),
                    outcome: None,
                },
            )
            .await
            .unwrap();
        PostgresGrantRepository
            .add(
                scope,
                NewGrant {
                    run_id: run.id,
                    requested_by_sub: ASKER.to_owned(),
                    purpose: "Rahasia Sentosa".to_owned(),
                    format: ExportFormat::Csv,
                    class: Classification::Sensitive,
                    verdict: Verdict::Pending,
                    decided_by_sub: None,
                    expires_at: None,
                    watermark: "tanda-sentosa".to_owned(),
                },
            )
            .await
            .unwrap();

        (report.definition.public_id, run.public_id)
    })
    .await;

    pages
        .page(&sari, &format!("/analytics/reports/{report}"))
        .await
        .assert_status(404);
    pages
        .page(&sari, &format!("/analytics/runs/{run}"))
        .await
        .assert_status(404);
    pages
        .page(&sari, &format!("/analytics/runs/{run}/file?export=1"))
        .await
        .assert_status(404);
    post(
        pages.app,
        &sari,
        &format!("/analytics/reports/{report}/runs"),
        json!({}),
    )
    .await
    .assert_status(404);

    let index = pages
        .page(&sari, "/analytics/reports")
        .await
        .assert_ok()
        .assert_inertia()
        .load_deferred_props()
        .await;
    index.has_count("reports", 1).has_count("awaiting", 0);
    assert!(!index.page().props["reports"].to_string().contains("Sentosa"));

    // Nor in the log, nor among the grants of a run.
    let log = pages
        .page(&budi, "/audit/exports")
        .await
        .assert_ok()
        .assert_inertia()
        .load_deferred_props()
        .await;
    log.has_count("log.entries", 1);
    assert!(!log.page().props["log"].to_string().contains("Sentosa"));
    let own_run = pages
        .page(&sari, &format!("/analytics/runs/{}", own.1.public_id))
        .await
        .assert_ok()
        .assert_inertia()
        .load_deferred_props()
        .await;
    own_run.has_count("exports", 1).equals("exports.0.id", own_grant);
}

// The log.

#[laravel::test(app = create)]
async fn the_log_of_exports_names_who_asked_and_what_left_without_the_gate(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let pages = Pages::open(&app, &platform).await;
    let sari = pages.as_(ASKER).await;
    let budi = pages.as_(TRUSTED).await;
    let made = ready(&pages.world, ASKER, internal()).await;
    let run = made.1.public_id.clone();
    post(
        pages.app,
        &sari,
        &format!("/analytics/runs/{run}/exports"),
        json!({ "format": "csv" }),
    )
    .await
    .assert_redirect();
    let grant = rows().await[0].id;
    pages
        .page(&sari, &format!("/analytics/runs/{run}/file?export={grant}"))
        .await
        .assert_ok();

    let log = pages
        .page(&budi, "/audit/exports")
        .await
        .assert_ok()
        .assert_inertia()
        .load_deferred_props()
        .await;
    // The request, and the file that was taken.
    log.has_count("log.entries", 2).equals("log.ungated", 0);
    log.equals("log.entries.0.source", "trail")
        .equals("log.entries.0.by", "Sari Wijaya")
        .equals("log.entries.0.run_id", run.clone())
        .equals("log.entries.1.source", "request")
        .equals("log.entries.1.class", "internal")
        .equals("log.entries.1.downloads", 1)
        .equals("log.entries.1.decision", "approved");
}

// Where those who decide about a request, and those who keep the trail, do it.

/// Sari asks for the file of a run of money, saying what for, and it waits. The run and the grant.
async fn waiting_for_someone(pages: &Pages<'_>) -> (String, u64) {
    let sari = pages.as_(ASKER).await;
    let made = ready(&pages.world, ASKER, sensitive()).await;
    let run = made.1.public_id.clone();
    post(
        pages.app,
        &sari,
        &format!("/analytics/runs/{run}/exports"),
        json!({ "format": "csv", "purpose": "Rapat direksi" }),
    )
    .await
    .assert_redirect();

    (run, rows().await[0].id)
}

#[laravel::test(app = create)]
async fn someone_who_may_agree_and_may_not_look_at_analytics_decides_and_takes_back_on_the_approvals_page(
    app: Application,
) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let pages = Pages::open(&app, &platform).await;
    // Eko is trusted with the numbers and may export, and nothing more: the reports are not his to open.
    hold(
        EXPORTER,
        &[permission::ANALYTICS_EXPORT, permission::EMPLOYEES_SENSITIVE],
    )
    .await;
    let (run, grant) = waiting_for_someone(&pages).await;
    let eko = pages.as_(EXPORTER).await;
    pages.page(&eko, "/analytics/reports").await.assert_status(403);

    // The bell that told him of it leads to where he may answer, which is not a page of reports.
    let bell = in_tenant("maju-jaya", async || {
        InAppNotification::query()
            .filter(InAppNotification::user_sub.eq(EXPORTER))
            .first()
            .await
            .unwrap()
    })
    .await
    .expect("the bell of the request");
    assert_eq!(bell.link.as_deref(), Some("/analytics/approvals"));

    let page = pages
        .page(&eko, "/analytics/approvals")
        .await
        .assert_ok()
        .assert_inertia();
    page.component("analytics/approvals/Index");
    page.equals("can.approve", true)
        .equals("can.keep", false)
        .has_count("awaiting", 1)
        .equals("awaiting.0.id", grant)
        .equals("awaiting.0.run_id", run.clone())
        .equals("awaiting.0.asker", "Sari Wijaya")
        .has_count("standing", 0);

    let decision = format!("/analytics/runs/{run}/exports/{grant}");
    put(pages.app, &eko, &decision, json!({ "decision": "approve" }))
        .await
        .assert_redirect();
    assert_eq!(rows().await[0].decided_by_sub.as_deref(), Some(EXPORTER));
    pages
        .page(&eko, "/analytics/approvals")
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("awaiting", 0)
        .has_count("standing", 1)
        .equals("standing.0.id", grant);

    put(pages.app, &eko, &decision, json!({ "decision": "revoke" }))
        .await
        .assert_redirect();
    assert!(rows().await[0].revoked_at.is_some());
    pages
        .page(&eko, "/analytics/approvals")
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("standing", 0);
    let sari = pages.as_(ASKER).await;
    pages
        .page(&sari, &format!("/analytics/runs/{run}/file?export={grant}"))
        .await
        .assert_status(403);
}

#[laravel::test(app = create)]
async fn the_approvals_page_is_for_those_who_decide_or_keep_the_trail_and_shows_each_what_is_theirs(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let pages = Pages::open(&app, &platform).await;
    let (run, grant) = waiting_for_someone(&pages).await;
    let decision = format!("/analytics/runs/{run}/exports/{grant}");
    let dewi = pages.as_(APPROVER).await;
    put(pages.app, &dewi, &decision, json!({ "decision": "approve" }))
        .await
        .assert_redirect();

    // Sari may export and is not trusted with the numbers, Budi is trusted and may not export, and Tamu
    // keeps the trail: only the last two kinds of person, and those who decide, may come in.
    hold(EXPORTER, &[permission::ANALYTICS_VIEW, permission::ANALYTICS_EXPORT]).await;
    for sub in [ASKER, TRUSTED, EXPORTER] {
        let person = pages.as_(sub).await;
        pages.page(&person, "/analytics/approvals").await.assert_status(403);
    }

    // Dewi decided it, and may take it back; another who may decide has none that is theirs.
    pages
        .page(&dewi, "/analytics/approvals")
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("standing", 1);
    hold(
        EXPORTER,
        &[permission::ANALYTICS_EXPORT, permission::EMPLOYEES_SENSITIVE],
    )
    .await;
    let eko = pages.as_(EXPORTER).await;
    pages
        .page(&eko, "/analytics/approvals")
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("standing", 0);
    put(pages.app, &eko, &decision, json!({ "decision": "revoke" }))
        .await
        .assert_status(403);
    assert!(rows().await[0].revoked_at.is_none());

    // Whoever keeps the trail sees every one that can still be taken, and takes it back.
    let tamu = pages.as_(KEEPER).await;
    let page = pages
        .page(&tamu, "/analytics/approvals")
        .await
        .assert_ok()
        .assert_inertia();
    page.equals("can.approve", false)
        .equals("can.keep", true)
        .has_count("awaiting", 0)
        .has_count("standing", 1)
        .equals("standing.0.run_id", run.clone());
    put(pages.app, &tamu, &decision, json!({ "decision": "revoke" }))
        .await
        .assert_redirect();
    assert!(rows().await[0].revoked_at.is_some());
    pages
        .page(&tamu, "/analytics/approvals")
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("standing", 0);
}

#[laravel::test(app = create)]
async fn a_grant_that_was_used_up_or_lapsed_is_no_longer_there_to_take_back(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let pages = Pages::open(&app, &platform).await;
    let (run, grant) = waiting_for_someone(&pages).await;
    let dewi = pages.as_(APPROVER).await;
    put(
        pages.app,
        &dewi,
        &format!("/analytics/runs/{run}/exports/{grant}"),
        json!({ "decision": "approve" }),
    )
    .await
    .assert_redirect();
    let standing = || async {
        let page = pages
            .page(&dewi, "/analytics/approvals")
            .await
            .assert_ok()
            .assert_inertia();
        let listed = page.prop("standing").and_then(Value::as_array).map(Vec::len);

        listed.expect("a list of what stands")
    };
    assert_eq!(standing().await, 1);

    // Taken once, it is used up.
    let sari = pages.as_(ASKER).await;
    pages
        .page(&sari, &format!("/analytics/runs/{run}/file?export={grant}"))
        .await
        .assert_ok();
    assert_eq!(standing().await, 0);

    // Another, never taken, lapses after the day it was given.
    let made = ready(&pages.world, ASKER, sensitive()).await;
    let second = made.1.public_id.clone();
    post(
        pages.app,
        &sari,
        &format!("/analytics/runs/{second}/exports"),
        json!({ "format": "csv", "purpose": "Lagi" }),
    )
    .await
    .assert_redirect();
    let next = rows().await[1].id;
    put(
        pages.app,
        &dewi,
        &format!("/analytics/runs/{second}/exports/{next}"),
        json!({ "decision": "approve" }),
    )
    .await
    .assert_redirect();
    assert_eq!(standing().await, 1);
    pages.app.travel(25.hours());
    let dewi = pages.as_(APPROVER).await;
    pages
        .page(&dewi, "/analytics/approvals")
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("standing", 0);
}
