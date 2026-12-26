//! The pages of the trail, the chain of one correlation id, the findings of unusual access, who holds
//! what, and how long rows are kept. They are the use cases of K9 and K10 behind a signed-in session:
//! reading is `audit.view`, changing anything is `audit.manage` and nothing less, a row of the trail is
//! never changed (a correction is another row), and a page carries only what a reader may see.

use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::{Value, json};

use super::audience_tests::user;
use super::trail_tests::{AUDITOR, KEEPER, NAMELESS, OUTSIDER, at, other_tenant, row};
use crate::domains::analytics::domain::anomaly::Hit;
use crate::domains::analytics::domain::repositories::AnomalyRepository as _;
use crate::domains::analytics::domain::repositories::GovernanceRepository as _;
use crate::domains::analytics::infrastructure::postgres_anomaly_repository::PostgresAnomalyRepository;
use crate::domains::analytics::infrastructure::postgres_governance_repository::PostgresGovernanceRepository;
use crate::domains::analytics::infrastructure::records::{AnalyticsAnomalyFinding, AuditCorrection};
use crate::domains::analytics::{
    Category, CorrectionKind, FindingStatus, HoldScope, NewCorrection, NewHold, PlaceHold, Rule, Severity,
    govern_audit, ports,
};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::access::permission;
use crate::testing::fixtures::workforce::{Person, employee, joins, tenant};
use crate::testing::fixtures::{create, in_tenant, platform, tenant_id};
use sso_sas::testing::FakePlatform;

/// Who may do what: the auditor reads and sees names of staff, the reader only reads, the keeper reads
/// and keeps, the writer may keep and not read, and the outsider holds neither.
struct Staff {
    auditor: Person,
    reader: Person,
    keeper: Person,
    writer: Person,
    outsider: Person,
}

const WRITER: &str = "sub-penulis";

impl Staff {
    async fn open(app: &Application, platform: &FakePlatform) -> Self {
        for (sub, name) in [
            (AUDITOR, "Auditor Intan"),
            (NAMELESS, "Auditor Tanpa Nama"),
            (KEEPER, "Penjaga Jejak"),
            (OUTSIDER, "Tamu"),
            (WRITER, "Penulis Saja"),
        ] {
            joins(platform, sub, name);
        }

        Self {
            auditor: Person::with(
                app,
                platform,
                AUDITOR,
                &[permission::AUDIT_VIEW, permission::EMPLOYEES_VIEW],
            )
            .await,
            reader: Person::with(app, platform, NAMELESS, &[permission::AUDIT_VIEW]).await,
            keeper: Person::with(
                app,
                platform,
                KEEPER,
                &[permission::AUDIT_VIEW, permission::AUDIT_MANAGE],
            )
            .await,
            writer: Person::with(app, platform, WRITER, &[permission::AUDIT_MANAGE]).await,
            outsider: Person::with(app, platform, OUTSIDER, &[permission::ANALYTICS_VIEW]).await,
        }
    }
}

/// A write from a page, as the browser's client sends it: JSON, saying which tenant it was opened for.
fn stamped(mut body: Value) -> Value {
    body["tenant"] = json!(tenant_id("maju-jaya"));

    body
}

fn post(app: &Application, who: &Person, path: &str, body: Value) -> TestRequest {
    app.post(path)
        .with_cookies_from(&who.cookies)
        .from("/audit/trail")
        .header("accept", "application/json")
        .json(stamped(body))
}

fn put(app: &Application, who: &Person, path: &str, body: Value) -> TestRequest {
    app.put(path)
        .with_cookies_from(&who.cookies)
        .from("/audit/trail")
        .header("accept", "application/json")
        .json(stamped(body))
}

async fn open(app: &Application, who: &Person, path: &str) -> TestResponse {
    who.get(app, path).await
}

const WHEN: &str = "2026-12-14T05:00:00Z";

/// A row of the trail of Maju Jaya.
async fn written(by: &str, action: &str, subject: Option<&str>, meta: Value, correlation: Option<&str>) -> u64 {
    let (by, action, subject, correlation) = (
        by.to_owned(),
        action.to_owned(),
        subject.map(str::to_owned),
        correlation.map(str::to_owned),
    );
    let tenant = tenant().await;
    in_tenant("maju-jaya", async || {
        row(
            &tenant,
            Some(&by),
            &action,
            subject.as_deref(),
            meta,
            correlation.as_deref(),
            WHEN,
        )
        .await
    })
    .await
}

/// A page of the trail with its deferred props loaded.
async fn trail_page(app: &Application, who: &Person, query: &str) -> laravel::inertia::AssertablePage {
    open(app, who, &format!("/audit/trail{query}"))
        .await
        .assert_ok()
        .assert_inertia()
        .load_deferred_props()
        .await
}

async fn rows_of_audit() -> Vec<AuditEvent> {
    in_tenant("maju-jaya", async || {
        AuditEvent::query().order_by(AuditEvent::id.asc()).get().await.unwrap()
    })
    .await
}

async fn notes() -> usize {
    in_tenant("maju-jaya", async || {
        AuditCorrection::query().count().await.unwrap() as usize
    })
    .await
}

fn hit(actor: &str, severity: Severity) -> Hit {
    Hit {
        rule: Rule::Burst,
        actor_sub: actor.to_owned(),
        window_start: at("2026-12-14T03:00:00Z"),
        window_end: at("2026-12-14T03:10:00Z"),
        count: 31,
        severity,
        evidence: vec![1, 2, 3],
    }
}

/// A finding of the tenant, as the scan keeps it; its public id.
async fn finding(actor: &str) -> String {
    let scope = crate::shared::tenancy::TenantScope::of(&tenant().await);
    let hit = hit(actor, Severity::High);
    in_tenant("maju-jaya", async || {
        PostgresAnomalyRepository
            .record(scope, &hit)
            .await
            .unwrap()
            .unwrap()
            .public_id
    })
    .await
}

/// Everything the page and its deferred props carry, as one text.
fn text_of(page: &laravel::inertia::AssertablePage) -> String {
    serde_json::to_string(&page.page().props).unwrap()
}

// Who may open what.

#[laravel::test(app = create)]
async fn the_pages_need_audit_view_and_nothing_less(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let staff = Staff::open(&app, &platform).await;
    let pages = [
        ("/audit/trail", "analytics/audit/Trail"),
        ("/audit/trail/chain/c-1", "analytics/audit/Chain"),
        ("/audit/anomalies", "analytics/audit/Anomalies"),
        ("/audit/privileges", "analytics/audit/Privileges"),
        ("/audit/retention", "analytics/audit/Retention"),
    ];

    for (path, component) in pages {
        // Whoever reads sees the page; keeping alone is not reading, and analytics is not the trail.
        for denied in [&staff.outsider, &staff.writer] {
            open(&app, denied, path).await.assert_status(403);
        }
        for allowed in [&staff.auditor, &staff.reader, &staff.keeper] {
            open(&app, allowed, path)
                .await
                .assert_ok()
                .assert_inertia()
                .component(component);
        }
    }
}

#[laravel::test(app = create)]
async fn keeping_the_trail_is_audit_manage_and_not_audit_view(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let staff = Staff::open(&app, &platform).await;
    let event = written(AUDITOR, "employee.updated", Some("employee:1"), json!({}), None).await;
    let found = finding(AUDITOR).await;
    let placed = {
        let (keeper, tenant) = (user(KEEPER).await, tenant().await);
        in_tenant("maju-jaya", async || {
            govern_audit::place_hold(
                &ports(),
                &tenant,
                &keeper,
                PlaceHold {
                    scope: HoldScope::Actor(AUDITOR.to_owned()),
                    reason: "Penyelidikan".to_owned(),
                },
            )
            .await
            .unwrap()
            .unwrap()
            .id
        })
        .await
    };
    let before = rows_of_audit().await.len();

    // Those who read, and those who do neither, are refused every write, and nothing is written.
    for who in [&staff.reader, &staff.auditor, &staff.outsider] {
        post(
            &app,
            who,
            &format!("/audit/trail/{event}/corrections"),
            json!({ "kind": "annotation", "reason": "Salah tulis" }),
        )
        .await
        .assert_status(403);
        put(
            &app,
            who,
            &format!("/audit/anomalies/{found}"),
            json!({ "decision": "acknowledge", "note": "Sudah dicek" }),
        )
        .await
        .assert_status(403);
        put(&app, who, "/audit/retention/security", json!({ "years": 7 }))
            .await
            .assert_status(403);
        post(
            &app,
            who,
            "/audit/retention/holds",
            json!({ "scope": "actor", "actor_sub": AUDITOR, "reason": "Tahan" }),
        )
        .await
        .assert_status(403);
        put(
            &app,
            who,
            &format!("/audit/retention/holds/{placed}"),
            json!({ "reason": "Lepas" }),
        )
        .await
        .assert_status(403);
    }
    assert_eq!(notes().await, 0, "a note was written for someone who may not");
    assert_eq!(rows_of_audit().await.len(), before, "a refused write left a row");
    let scope = crate::shared::tenancy::TenantScope::of(&tenant().await);
    let (rules, holds, still) = in_tenant("maju-jaya", async || {
        (
            PostgresGovernanceRepository.rules(scope).await.unwrap(),
            PostgresGovernanceRepository.holds(scope, false).await.unwrap(),
            PostgresAnomalyRepository.find(scope, &found).await.unwrap().unwrap(),
        )
    })
    .await;
    assert!(rules.is_empty());
    assert_eq!(holds.len(), 1, "the hold was released by someone who may not");
    assert_eq!(still.status, FindingStatus::Open);

    // The keeper may do each of them; the page that follows says so.
    post(
        &app,
        &staff.keeper,
        &format!("/audit/trail/{event}/corrections"),
        json!({ "kind": "annotation", "reason": "Salah tulis" }),
    )
    .await
    .assert_redirect();
    put(
        &app,
        &staff.keeper,
        &format!("/audit/anomalies/{found}"),
        json!({ "decision": "acknowledge", "note": "Sudah dicek" }),
    )
    .await
    .assert_redirect();
    put(&app, &staff.keeper, "/audit/retention/security", json!({ "years": 7 }))
        .await
        .assert_redirect();
    post(
        &app,
        &staff.keeper,
        "/audit/retention/holds",
        json!({ "scope": "object", "object_kind": "employee", "object_id": 1, "reason": "Sengketa" }),
    )
    .await
    .assert_redirect();
    put(
        &app,
        &staff.keeper,
        &format!("/audit/retention/holds/{placed}"),
        json!({ "reason": "Selesai" }),
    )
    .await
    .assert_redirect();
    assert_eq!(notes().await, 1);
    let (rules, in_force) = in_tenant("maju-jaya", async || {
        (
            PostgresGovernanceRepository.rules(scope).await.unwrap(),
            PostgresGovernanceRepository.holds(scope, false).await.unwrap(),
        )
    })
    .await;
    assert_eq!(rules.len(), 1);
    assert_eq!(in_force.len(), 1, "one hold was released and one was placed");

    // The page of the keeper offers the writes; the page of the reader does not.
    let own = open(&app, &staff.keeper, "/audit/retention").await.assert_inertia();
    own.equals("can.manage", true);
    let others = open(&app, &staff.reader, "/audit/retention").await.assert_inertia();
    others.equals("can.manage", false);
}

// The trail, and what a reader of it is shown.

#[laravel::test(app = create)]
async fn the_trail_is_filtered_and_every_row_comes_masked(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let staff = Staff::open(&app, &platform).await;
    let dewi = employee("E-1", "Dewi Lestari", "2023-01-02", None).await;
    let subject = format!("employee:{dewi}");
    written(
        AUDITOR,
        "employee.updated",
        Some(&subject),
        json!({ "changed": ["phone"], "gaji-rahasia-777": 9, "nik": "3201-rahasia" }),
        Some("c-1"),
    )
    .await;
    written(
        KEEPER,
        "zzz.unknown_action",
        None,
        json!({ "bocor": "rahasia-tak-dikenal" }),
        Some("c-2"),
    )
    .await;
    written(AUDITOR, "employee.exported", None, json!({ "rows": 3 }), None).await;

    // The page is a deferred prop, and it is not on the first answer.
    open(&app, &staff.auditor, "/audit/trail")
        .await
        .assert_ok()
        .assert_inertia()
        .has("categories")
        .missing("trail");

    let everything = trail_page(&app, &staff.auditor, "").await;
    assert!(everything.page().props["trail"]["entries"].as_array().unwrap().len() >= 3);
    let by_actor = trail_page(&app, &staff.auditor, &format!("?actor={AUDITOR}&category=export")).await;
    by_actor.has_count("trail.entries", 1);
    trail_page(&app, &staff.auditor, &format!("?actor={KEEPER}&category=export"))
        .await
        .has_count("trail.entries", 0);
    let by_category = trail_page(&app, &staff.auditor, "?category=export").await;
    by_category
        .has_count("trail.entries", 1)
        .equals("trail.entries.0.action", "employee.exported");
    let by_action = trail_page(&app, &staff.auditor, "?action=employee.updated").await;
    by_action.has_count("trail.entries", 1);
    let by_object = trail_page(&app, &staff.auditor, &format!("?object={subject}")).await;
    by_object.has_count("trail.entries", 1);
    let by_chain = trail_page(&app, &staff.auditor, "?correlation_id=c-2").await;
    by_chain.has_count("trail.entries", 1);
    // A day is the company's day; the row was written in the middle of the 14th.
    trail_page(
        &app,
        &staff.auditor,
        "?from=2026-12-14&until=2026-12-14&action=employee.updated",
    )
    .await
    .has_count("trail.entries", 1);
    trail_page(
        &app,
        &staff.auditor,
        "?from=2026-12-15&until=2026-12-16&action=employee.updated",
    )
    .await
    .has_count("trail.entries", 0);
    // The filter says what it was, so that the form can show it.
    open(&app, &staff.auditor, "/audit/trail?category=export")
        .await
        .assert_inertia()
        .equals("filters.category", "export");

    // What comes of the row: the action in words, the person by number and name, and only the keys the
    // taxonomy lets through. What is not let through is nowhere on the page.
    let updated = by_action.page().props["trail"]["entries"][0].clone();
    assert_eq!(updated["label"], "Data karyawan diubah");
    assert_eq!(updated["category"], "change");
    assert_eq!(updated["subject"]["text"], "E-1");
    assert_eq!(updated["subject"]["name"], "Dewi Lestari");
    assert_eq!(updated["actor"]["name"], "Auditor Intan");
    assert_eq!(updated["meta"], json!({ "changed": ["phone"] }));
    let unknown = trail_page(&app, &staff.auditor, "?correlation_id=c-2").await;
    assert!(
        unknown.page().props["trail"]["entries"][0]["meta"].is_null(),
        "the meta of an action nobody classified is shown"
    );
    for loaded in [&everything, &by_category, &by_action, &unknown] {
        let text = text_of(loaded);
        for secret in ["gaji-rahasia-777", "3201-rahasia", "rahasia-tak-dikenal"] {
            assert!(!text.contains(secret), "`{secret}` reached the page");
        }
    }

    // Whoever may not look at employees is not told the name, only the number.
    let nameless = trail_page(&app, &staff.reader, "?action=employee.updated").await;
    let masked = nameless.page().props["trail"]["entries"][0].clone();
    assert_eq!(masked["subject"]["text"], "E-1");
    assert!(masked["subject"]["name"].is_null());

    // A filter that is not one is told, and nothing is read for it.
    let bad = open(&app, &staff.auditor, "/audit/trail?category=bukan-kategori")
        .await
        .assert_ok()
        .assert_inertia();
    bad.has("problem");
    bad.load_deferred_props().await.has_count("trail.entries", 0);
}

#[laravel::test(app = create)]
async fn a_long_trail_comes_in_pages_by_cursor(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let staff = Staff::open(&app, &platform).await;
    for _ in 0..3 {
        written(AUDITOR, "employee.exported", None, json!({}), None).await;
    }
    let first = open(&app, &staff.auditor, "/audit/trail?limit=2")
        .await
        .assert_ok()
        .assert_inertia()
        .load_deferred_props()
        .await;
    first.has_count("trail.entries", 2);
    let next = first.page().props["trail"]["next"]
        .as_u64()
        .expect("there is a next page");
    let second = open(&app, &staff.auditor, &format!("/audit/trail?limit=2&before={next}"))
        .await
        .assert_ok()
        .assert_inertia()
        .load_deferred_props()
        .await;
    // The two the staff's own sign-ins wrote are older still, so what follows is at least the last row.
    assert!(!second.page().props["trail"]["entries"].as_array().unwrap().is_empty());
    assert!(
        second.page().props["trail"]["entries"][0]["id"].as_u64().unwrap() < next,
        "the next page does not go on from the cursor"
    );
}

#[laravel::test(app = create)]
async fn the_chain_of_a_correlation_id_is_read_oldest_first(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let staff = Staff::open(&app, &platform).await;
    let first = written(AUDITOR, "employee.updated", None, json!({}), Some("c-1")).await;
    let last = written(KEEPER, "employee.exported", None, json!({}), Some("c-1")).await;
    written(KEEPER, "employee.exported", None, json!({}), Some("c-2")).await;

    let page = open(&app, &staff.auditor, "/audit/trail/chain/c-1")
        .await
        .assert_ok()
        .assert_inertia();
    page.equals("correlation_id", "c-1").missing("chain");
    let loaded = page.load_deferred_props().await;
    loaded
        .has_count("chain.audit", 2)
        .equals("chain.audit.0.id", first)
        .equals("chain.audit.1.id", last)
        .has_count("chain.hops", 0);
}

// Notes beside rows.

#[laravel::test(app = create)]
async fn a_correction_adds_a_note_and_never_touches_the_row(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let staff = Staff::open(&app, &platform).await;
    let event = written(
        AUDITOR,
        "employee.updated",
        Some("employee:1"),
        json!({ "changed": ["phone"] }),
        None,
    )
    .await;
    let original = rows_of_audit().await.into_iter().find(|one| one.id == event).unwrap();
    let before = rows_of_audit().await.len();

    // A reason is the point of a note.
    for body in [
        json!({ "kind": "annotation", "reason": "" }),
        json!({ "kind": "annotation", "reason": "  " }),
        json!({ "kind": "annotation" }),
        json!({ "kind": "annotation", "reason": "x".repeat(501) }),
        json!({ "kind": "mengubah", "reason": "Salah" }),
    ] {
        post(&app, &staff.keeper, &format!("/audit/trail/{event}/corrections"), body)
            .await
            .assert_status(422);
    }
    post(
        &app,
        &staff.keeper,
        "/audit/trail/999999/corrections",
        json!({ "kind": "annotation", "reason": "Tidak ada" }),
    )
    .await
    .assert_status(404);
    assert_eq!(notes().await, 0);

    post(
        &app,
        &staff.keeper,
        &format!("/audit/trail/{event}/corrections"),
        json!({ "kind": "supersedes", "reason": "Yang benar nomor lain" }),
    )
    .await
    .assert_redirect();

    // The row is as it was; the only rows added are the note and the line that says it was written.
    let after = rows_of_audit().await;
    let same = after.iter().find(|one| one.id == event).unwrap();
    assert_eq!(same.action, original.action);
    assert_eq!(same.subject, original.subject);
    assert_eq!(same.meta.0, original.meta.0);
    assert_eq!(same.created_at, original.created_at);
    assert_eq!(after.len(), before + 1);
    let said = after.last().unwrap();
    assert_eq!(said.action, "audit.correction_recorded");
    assert!(
        !said.meta.0.to_string().contains("nomor lain"),
        "the reason is in the trail"
    );
    assert_eq!(notes().await, 1);

    // The note is read beside the row.
    let page = open(&app, &staff.auditor, "/audit/trail?action=employee.updated")
        .await
        .assert_ok()
        .assert_inertia()
        .load_deferred_props()
        .await;
    page.equals("trail.entries.0.corrections.0.kind", "supersedes")
        .equals("trail.entries.0.corrections.0.reason", "Yang benar nomor lain");

    // Nothing the application offers changes or removes a row; the database refuses it too.
    for what in ["update", "delete", "truncate", "update a note"] {
        let refused = in_tenant("maju-jaya", async || match what {
            "update" => laravel::db::query!("UPDATE audit_events SET action = 'x'")
                .statement()
                .await
                .is_err(),
            "delete" => laravel::db::query!("DELETE FROM audit_events")
                .statement()
                .await
                .is_err(),
            "truncate" => laravel::db::query!("TRUNCATE audit_events").statement().await.is_err(),
            _ => laravel::db::query!("UPDATE audit_corrections SET reason = 'x'")
                .statement()
                .await
                .is_err(),
        })
        .await;
        assert!(refused, "{what} was let through");
    }
    for verb in ["put", "delete"] {
        let path = format!("/audit/trail/{event}");
        let request = match verb {
            "put" => put(&app, &staff.keeper, &path, json!({ "action": "x" })),
            _ => app
                .delete(&path)
                .with_cookies_from(&staff.keeper.cookies)
                .from("/audit/trail")
                .header("accept", "application/json")
                .json(stamped(json!({}))),
        };
        let answer = request.await;
        assert!(
            [404, 405].contains(&answer.status().as_u16()),
            "{verb} on a row of the trail answered {}",
            answer.status()
        );
    }
}

// Findings of unusual access.

#[laravel::test(app = create)]
async fn a_finding_is_acknowledged_with_a_note_and_once(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let staff = Staff::open(&app, &platform).await;
    let found = finding(AUDITOR).await;
    let other = finding(KEEPER).await;

    let listed = open(&app, &staff.reader, "/audit/anomalies")
        .await
        .assert_ok()
        .assert_inertia();
    listed.has("rules").missing("findings");
    let loaded = listed.load_deferred_props().await;
    loaded
        .has_count("findings", 2)
        .equals("findings.0.status", "open")
        .equals("findings.0.severity", "high");
    let theirs = loaded.page().props["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["id"] == other.as_str())
        .expect("the finding of the keeper is listed")
        .clone();
    assert_eq!(theirs["actor"]["name"], "Penjaga Jejak");
    assert_eq!(theirs["rule_label"], "Lonjakan akses");
    // A page of one status only.
    let acknowledged = open(&app, &staff.reader, "/audit/anomalies?status=acknowledged")
        .await
        .assert_inertia()
        .load_deferred_props()
        .await;
    acknowledged.has_count("findings", 0);

    // A note is wanted, and what is not a decision is not taken.
    for body in [
        json!({ "decision": "acknowledge", "note": "" }),
        json!({ "decision": "acknowledge", "note": "x".repeat(501) }),
        json!({ "decision": "hapus", "note": "Ok" }),
    ] {
        put(&app, &staff.keeper, &format!("/audit/anomalies/{found}"), body)
            .await
            .assert_status(422);
    }
    put(
        &app,
        &staff.keeper,
        "/audit/anomalies/tidak-ada",
        json!({ "decision": "dismiss", "note": "Ok" }),
    )
    .await
    .assert_status(404);

    put(
        &app,
        &staff.keeper,
        &format!("/audit/anomalies/{found}"),
        json!({ "decision": "acknowledge", "note": "Sudah dicek dengan atasan" }),
    )
    .await
    .assert_redirect();
    put(
        &app,
        &staff.keeper,
        &format!("/audit/anomalies/{other}"),
        json!({ "decision": "dismiss", "note": "Pekerjaan audit rutin" }),
    )
    .await
    .assert_redirect();
    // Decided once.
    put(
        &app,
        &staff.keeper,
        &format!("/audit/anomalies/{found}"),
        json!({ "decision": "dismiss", "note": "Lagi" }),
    )
    .await
    .assert_status(422);

    let after = open(&app, &staff.reader, "/audit/anomalies?status=acknowledged")
        .await
        .assert_inertia()
        .load_deferred_props()
        .await;
    after
        .has_count("findings", 1)
        .equals("findings.0.note", "Sudah dicek dengan atasan")
        .equals("findings.0.handled_by", "Penjaga Jejak");
    let kept = rows_of_audit().await;
    assert!(kept.iter().any(|one| one.action == "analytics.anomaly_acknowledged"));
    assert!(kept.iter().any(|one| one.action == "analytics.anomaly_dismissed"));
}

// Who holds what.

#[laravel::test(app = create)]
async fn the_report_of_privileges_names_people_and_says_what_was_given_by_name(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let staff = Staff::open(&app, &platform).await;

    let page = open(&app, &staff.reader, "/audit/privileges")
        .await
        .assert_ok()
        .assert_inertia();
    page.missing("report");
    let loaded = page.load_deferred_props().await;
    let lines = loaded.page().props["report"]["lines"].as_array().unwrap().clone();
    assert_eq!(lines.len(), 10, "every sensitive permission has a line, held or not");
    let line = lines
        .iter()
        .find(|line| line["permission"] == "audit.manage")
        .expect("the line of audit.manage");
    let holders: Vec<&str> = line["holders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|holder| holder["name"].as_str().unwrap())
        .collect();
    // Given to people by name, not by a role.
    assert!(holders.contains(&"Penjaga Jejak"), "{holders:?}");
    let keeper = line["holders"]
        .as_array()
        .unwrap()
        .iter()
        .find(|holder| holder["name"] == "Penjaga Jejak")
        .unwrap();
    assert_eq!(keeper["routes"][0]["kind"], "direct");
    // The page names people and carries no account number or id.
    let text = text_of(&loaded);
    assert!(!text.contains("sub-"), "an account id reached the page: {text}");
    assert!(!text.contains("user_id"));
}

// How long rows are kept.

#[laravel::test(app = create)]
async fn retention_is_set_by_category_and_held_rows_are_not_counted_as_disposable(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let staff = Staff::open(&app, &platform).await;
    let tenant_row = tenant().await;
    // Two old rows of one kind; the other is about an object that is under a hold.
    in_tenant("maju-jaya", async || {
        for subject in ["employee:1", "employee:2"] {
            row(
                &tenant_row,
                Some(AUDITOR),
                "employee.exported",
                Some(subject),
                json!({}),
                None,
                "2015-03-02T05:00:00Z",
            )
            .await;
        }
    })
    .await;

    // Nothing is counted before there is a rule.
    let none = open(&app, &staff.reader, "/audit/retention")
        .await
        .assert_ok()
        .assert_inertia();
    none.has("limits").missing("rules").missing("disposable");
    let loaded = none.load_deferred_props().await;
    loaded
        .has_count("rules", 7)
        .has_count("holds", 0)
        .equals("disposable.total", 0);
    assert!(
        loaded.page().props["rules"]
            .as_array()
            .unwrap()
            .iter()
            .all(|rule| rule["years"].is_null()),
        "a category has a rule nobody wrote"
    );

    // Under the floor, over the ceiling, and a word, are not kept.
    for years in [json!(4), json!(51), json!("lima")] {
        put(
            &app,
            &staff.keeper,
            "/audit/retention/export",
            json!({ "years": years }),
        )
        .await
        .assert_status(422);
    }
    put(
        &app,
        &staff.keeper,
        "/audit/retention/bukan-kategori",
        json!({ "years": 7 }),
    )
    .await
    .assert_status(404);
    put(&app, &staff.keeper, "/audit/retention/export", json!({ "years": 5 }))
        .await
        .assert_redirect();
    let counted = open(&app, &staff.reader, "/audit/retention")
        .await
        .assert_inertia()
        .load_deferred_props()
        .await;
    counted
        .equals("disposable.total", 2)
        .equals("disposable.months.0.month", "2015-03")
        .equals("disposable.months.0.label", "Ekspor");
    let rule = counted.page().props["rules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["category"] == "export")
        .unwrap()
        .clone();
    assert_eq!(rule["years"], 5);
    assert_eq!(rule["set_by"], "Penjaga Jejak");

    // A hold on one object keeps its rows out of the count; releasing it brings them back.
    post(
        &app,
        &staff.keeper,
        "/audit/retention/holds",
        json!({ "scope": "object", "object_kind": "employee", "object_id": 1, "reason": "Sengketa PHK" }),
    )
    .await
    .assert_redirect();
    let held = open(&app, &staff.reader, "/audit/retention")
        .await
        .assert_inertia()
        .load_deferred_props()
        .await;
    held.equals("disposable.total", 1)
        .has_count("holds", 1)
        .equals("holds.0.scope.kind", "object")
        .equals("holds.0.scope.object", "employee:1")
        .equals("holds.0.placed_by", "Penjaga Jejak");
    let hold = held.page().props["holds"][0]["id"].as_u64().unwrap();
    for body in [json!({ "reason": "" }), json!({})] {
        put(&app, &staff.keeper, &format!("/audit/retention/holds/{hold}"), body)
            .await
            .assert_status(422);
    }
    put(
        &app,
        &staff.keeper,
        &format!("/audit/retention/holds/{hold}"),
        json!({ "reason": "Perkara selesai" }),
    )
    .await
    .assert_redirect();
    put(
        &app,
        &staff.keeper,
        &format!("/audit/retention/holds/{hold}"),
        json!({ "reason": "Lagi" }),
    )
    .await
    .assert_status(422);
    put(
        &app,
        &staff.keeper,
        "/audit/retention/holds/9999",
        json!({ "reason": "Tidak ada" }),
    )
    .await
    .assert_status(404);
    let freed = open(&app, &staff.reader, "/audit/retention")
        .await
        .assert_inertia()
        .load_deferred_props()
        .await;
    freed.equals("disposable.total", 2);
    freed
        .has_count("holds", 1)
        .equals("holds.0.released.reason", "Perkara selesai");

    // A hold needs a reason and a scope that says what it keeps.
    for body in [
        json!({ "scope": "object", "object_kind": "employee", "object_id": 1, "reason": "" }),
        json!({ "scope": "object", "reason": "Tanpa objek" }),
        json!({ "scope": "period", "from": "2026-12-20", "until": "2026-12-01", "reason": "Terbalik" }),
        json!({ "scope": "tidak", "reason": "Salah" }),
    ] {
        post(&app, &staff.keeper, "/audit/retention/holds", body)
            .await
            .assert_status(422);
    }
    post(
        &app,
        &staff.keeper,
        "/audit/retention/holds",
        json!({ "scope": "period", "from": "2026-12-01", "until": "2026-12-31", "reason": "Audit tahunan" }),
    )
    .await
    .assert_redirect();

    // The application removes nothing: the old rows are still there.
    let old = rows_of_audit()
        .await
        .into_iter()
        .filter(|one| one.created_at < at("2016-01-01T00:00:00Z"))
        .count();
    assert_eq!(old, 2, "a row of the trail was removed");
}

// What a page carries.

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

#[laravel::test(app = create)]
async fn props_carry_no_secret_no_restricted_field_and_no_unmasked_meta(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let staff = Staff::open(&app, &platform).await;
    let dewi = employee("E-1", "Dewi Lestari", "2023-01-02", None).await;
    written(
        AUDITOR,
        "employee.updated",
        Some(&format!("employee:{dewi}")),
        json!({ "changed": ["phone"], "bank_account": "rahasia-rekening", "password": "rahasia-sandi" }),
        Some("c-1"),
    )
    .await;
    written(
        KEEPER,
        "zzz.unknown_action",
        None,
        json!({ "token": "rahasia-token" }),
        Some("c-1"),
    )
    .await;
    finding(AUDITOR).await;
    let tenant_row = tenant().await;
    let scope = crate::shared::tenancy::TenantScope::of(&tenant_row);
    in_tenant("maju-jaya", async || {
        PostgresGovernanceRepository
            .add_hold(
                scope,
                NewHold {
                    scope: HoldScope::Actor(AUDITOR.to_owned()),
                    reason: "Penyelidikan".to_owned(),
                    placed_by_sub: KEEPER.to_owned(),
                },
            )
            .await
            .unwrap();
    })
    .await;

    let forbidden = [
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
        "payload",
        "body",
        "placed_by_sub",
        "set_by_sub",
        "handled_by_sub",
        "by_sub",
        "user_id",
        "before_hash",
        "after_hash",
    ];
    let mut seen = 0;
    for (path, accounts) in [
        ("/audit/trail", true),
        ("/audit/trail/chain/c-1", true),
        ("/audit/anomalies", true),
        ("/audit/privileges", false),
        ("/audit/retention", false),
    ] {
        for who in [&staff.auditor, &staff.keeper] {
            let page = open(&app, who, path).await.assert_ok().assert_inertia();
            let loaded = page.load_deferred_props().await;
            for props in [&page.page().props, &loaded.page().props] {
                let mut names = Vec::new();
                for (name, value) in props
                    .iter()
                    .filter(|(name, _)| !["auth", "appName"].contains(&name.as_str()))
                {
                    keys(value, &mut names);
                    let text = serde_json::to_string(value).unwrap();
                    for secret in ["rahasia-rekening", "rahasia-sandi", "rahasia-token"] {
                        assert!(!text.contains(secret), "{path}: `{name}` shows `{secret}`");
                    }
                    assert!(!text.contains("tenants/"), "{path}: `{name}` shows a vault path");
                    if !accounts {
                        assert!(!text.contains("sub-"), "{path}: `{name}` shows an account id: {text}");
                    }
                    seen += 1;
                }
                for key in names {
                    assert!(!forbidden.contains(&key.as_str()), "{path}: a prop carries `{key}`");
                }
            }
        }
    }
    assert!(seen > 20, "the pages carried almost nothing: {seen}");
}

// Another tenant's rows.

#[laravel::test(app = create)]
async fn pages_show_no_row_finding_or_hold_of_another_tenant(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let staff = Staff::open(&app, &platform).await;
    written(AUDITOR, "employee.exported", None, json!({}), Some("c-1")).await;
    let mine = finding(AUDITOR).await;
    let sentosa = other_tenant().await;
    let scope = crate::shared::tenancy::TenantScope::of(&sentosa);
    // Rows of another tenant in this very database, as a leak would leave them.
    let (foreign_event, foreign_finding) = in_tenant("maju-jaya", async || {
        let event = row(
            &sentosa,
            Some("sub-orang-sentosa"),
            "employee.exported",
            None,
            json!({}),
            Some("c-1"),
            WHEN,
        )
        .await;
        row(
            &sentosa,
            Some("sub-orang-sentosa"),
            "employee.updated",
            None,
            json!({}),
            Some("c-sentosa"),
            WHEN,
        )
        .await;
        PostgresGovernanceRepository
            .add_correction(
                scope,
                NewCorrection {
                    audit_event_id: event,
                    kind: CorrectionKind::Annotation,
                    reason: "Catatan Sentosa".to_owned(),
                    by_sub: "sub-orang-sentosa".to_owned(),
                },
            )
            .await
            .unwrap();
        PostgresGovernanceRepository
            .add_hold(
                scope,
                NewHold {
                    scope: HoldScope::Actor("sub-orang-sentosa".to_owned()),
                    reason: "Tahan Sentosa".to_owned(),
                    placed_by_sub: "sub-orang-sentosa".to_owned(),
                },
            )
            .await
            .unwrap();
        PostgresGovernanceRepository
            .save_rule(scope, Category::Export, 9, "sub-orang-sentosa")
            .await
            .unwrap();
        let found = PostgresAnomalyRepository
            .record(scope, &hit("sub-orang-sentosa", Severity::High))
            .await
            .unwrap()
            .unwrap();

        (event, found.public_id)
    })
    .await;

    let trail = open(&app, &staff.keeper, "/audit/trail")
        .await
        .assert_ok()
        .assert_inertia()
        .load_deferred_props()
        .await;
    let text = text_of(&trail);
    assert!(!text.contains("sentosa") && !text.contains("Sentosa"), "{text}");
    assert!(
        trail.page().props["trail"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["id"].as_u64() != Some(foreign_event))
    );
    let chain = open(&app, &staff.keeper, "/audit/trail/chain/c-1")
        .await
        .assert_inertia()
        .load_deferred_props()
        .await;
    chain.has_count("chain.audit", 1);
    open(&app, &staff.keeper, "/audit/trail/chain/c-sentosa")
        .await
        .assert_inertia()
        .load_deferred_props()
        .await
        .has_count("chain.audit", 0);
    let anomalies = open(&app, &staff.keeper, "/audit/anomalies")
        .await
        .assert_inertia()
        .load_deferred_props()
        .await;
    anomalies.has_count("findings", 1).equals("findings.0.id", mine.clone());
    let retention = open(&app, &staff.keeper, "/audit/retention")
        .await
        .assert_inertia()
        .load_deferred_props()
        .await;
    retention.has_count("holds", 0);
    assert!(
        retention.page().props["rules"]
            .as_array()
            .unwrap()
            .iter()
            .all(|rule| rule["years"].is_null()),
        "a rule of another tenant was read"
    );
    assert!(!text_of(&retention).contains("Sentosa"));

    // Nor may the keeper write on what is another tenant's.
    post(
        &app,
        &staff.keeper,
        &format!("/audit/trail/{foreign_event}/corrections"),
        json!({ "kind": "annotation", "reason": "Bukan milik kita" }),
    )
    .await
    .assert_status(404);
    put(
        &app,
        &staff.keeper,
        &format!("/audit/anomalies/{foreign_finding}"),
        json!({ "decision": "acknowledge", "note": "Bukan milik kita" }),
    )
    .await
    .assert_status(404);
    let untouched = in_tenant("maju-jaya", async || {
        AnalyticsAnomalyFinding::query()
            .filter(AnalyticsAnomalyFinding::public_id.eq(foreign_finding.as_str()))
            .first()
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    assert_eq!(untouched.status, "open");
}
