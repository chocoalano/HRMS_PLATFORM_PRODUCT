//! What a reader of the trail is shown: each row masked by what the taxonomy and the reader's own
//! rights allow, the trail searched by actor, action, kind, object, time and correlation id, paged by a
//! cursor, and the chain of one correlation id. Another tenant's rows are not there.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use super::audience_tests::user;
use crate::domains::analytics::application::ports::Viewers as _;
use crate::domains::analytics::domain::taxonomy::{Category, Object};
use crate::domains::analytics::domain::trail::{
    CHAIN_LIMIT, DEFAULT_LIMIT, Directory, HopSource, MAX_LIMIT, Raw, Staff, TrailFilter, TrailRefusal, Viewer, mask,
};
use crate::domains::analytics::infrastructure::viewers::ReaderViewers;
use crate::domains::analytics::{ports, read_trail};
use crate::domains::integrations::{self, Draft, EndpointCommand, manage_endpoint};
use crate::shared::audit::{self, AuditEvent};
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::events::{self, OutboxEvent, resume_correlation};
use crate::shared::tenancy::{Tenant, TenantScope, branch_access};
use crate::testing::fixtures::workforce::{Person, employee, joins, tenant};
use crate::testing::fixtures::{add_branch, create, in_tenant, platform, tenant_id};

pub(super) const AUDITOR: &str = "sub-auditor";
pub(super) const NAMELESS: &str = "sub-tanpa-nama";
pub(super) const KEEPER: &str = "sub-penjaga";
pub(super) const OUTSIDER: &str = "sub-tamu";

pub(super) fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

/// Who reads and who keeps, and who may do neither.
pub(super) async fn staff(app: &Application, platform: &sso_sas::testing::FakePlatform) {
    for (sub, name) in [
        (AUDITOR, "Auditor Intan"),
        (NAMELESS, "Auditor Tanpa Nama"),
        (KEEPER, "Penjaga Jejak"),
        (OUTSIDER, "Tamu"),
        ("sub-dewi", "Dewi Lestari"),
        ("sub-eko", "Eko Prasetyo"),
    ] {
        joins(platform, sub, name);
    }
    Person::with(
        app,
        platform,
        AUDITOR,
        &[permission::AUDIT_VIEW, permission::EMPLOYEES_VIEW],
    )
    .await;
    Person::with(app, platform, NAMELESS, &[permission::AUDIT_VIEW]).await;
    Person::with(
        app,
        platform,
        KEEPER,
        &[permission::AUDIT_VIEW, permission::AUDIT_MANAGE],
    )
    .await;
    Person::with(app, platform, OUTSIDER, &[permission::ANALYTICS_VIEW]).await;
}

pub(super) async fn other_tenant() -> Tenant {
    match Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("sentosa")))
        .await
        .unwrap()
    {
        Some(found) => found,
        None => create!(Tenant {
            sso_tenant_id: tenant_id("sentosa"),
            name: "sentosa",
        })
        .await
        .unwrap(),
    }
}

/// A row of the trail as a domain writes one: who, what, about what, together with which others, when.
#[allow(clippy::too_many_arguments)]
pub(super) async fn row(
    tenant: &Tenant,
    by: Option<&str>,
    action: &str,
    subject: Option<&str>,
    meta: Value,
    correlation: Option<&str>,
    when: &str,
) -> u64 {
    create!(AuditEvent {
        tenant_id: tenant.id,
        actor_sub: by.map(str::to_owned),
        action: action.to_owned(),
        subject: subject.map(str::to_owned),
        meta: Json(meta),
        correlation_id: correlation.map(str::to_owned),
        created_at: at(when),
    })
    .await
    .unwrap()
    .id
}

fn raw(action: &str, subject: Option<&str>, meta: Value) -> Raw {
    Raw {
        id: 7,
        action: action.to_owned(),
        subject: subject.map(str::to_owned),
        actor_sub: Some("sub-dewi".to_owned()),
        correlation_id: Some("c-1".to_owned()),
        purpose: None,
        meta,
        before_hash: None,
        after_hash: None,
        created_at: at("2026-12-14T03:00:00Z"),
    }
}

fn everyone() -> Viewer {
    Viewer {
        names: true,
        seen: None,
    }
}

fn staffed() -> Directory {
    Directory {
        accounts: HashMap::from([("sub-dewi".to_owned(), "Dewi Lestari".to_owned())]),
        people: HashMap::from([
            (
                7,
                Staff {
                    number: "E-7".to_owned(),
                    name: "Joko Widodo".to_owned(),
                },
            ),
            (
                8,
                Staff {
                    number: "E-8".to_owned(),
                    name: "Kiki Amelia".to_owned(),
                },
            ),
        ]),
    }
}

#[test]
fn unknown_action_hides_meta() {
    let entry = mask(
        raw(
            "nowhere.exploded",
            None,
            json!({ "count": 3, "rahasia": "gaji 50 juta" }),
        ),
        &everyone(),
        &staffed(),
    );

    assert_eq!(entry.meta, None);
    assert_eq!(entry.label, None);
    assert_eq!(entry.category, None);
    assert!(!entry.sensitive);
    // The row is still there, by the action as it was written.
    assert_eq!(entry.action, "nowhere.exploded");
}

#[test]
fn meta_shows_only_keys_the_taxonomy_allows() {
    let entry = mask(
        raw(
            "employee.exported",
            Some("employees"),
            json!({
                "format": "csv",
                "count": 12,
                "email": "dewi@example.test",
                "filters": { "department": "RAHASIA" },
                "note": "gaji Dewi 50 juta",
            }),
        ),
        &everyone(),
        &staffed(),
    );
    let meta = entry.meta.expect("some of it is shown");
    assert_eq!(Value::Object(meta), json!({ "count": 12, "format": "csv" }));

    // What a key allows is a plain value: a nested object under an allowed key is not shown, a long
    // text is cut, and a long list is cut.
    let long = "x".repeat(300);
    let many: Vec<u32> = (0..50).collect();
    let entry = mask(
        raw(
            "employee.exported",
            None,
            json!({ "fields": many, "status": long, "kind": { "a": 1 }, "rows": 4 }),
        ),
        &everyone(),
        &staffed(),
    );
    let meta = entry.meta.expect("some of it is shown");
    assert_eq!(meta["fields"].as_array().unwrap().len(), 20);
    assert_eq!(meta["status"].as_str().unwrap().chars().count(), 120);
    assert!(!meta.contains_key("kind"));
    assert_eq!(meta["rows"], json!(4));

    // An action that says what its keys are is held to them, not to the common ones.
    let entry = mask(
        raw(
            "audit.correction_recorded",
            Some("audit_event:3"),
            json!({ "audit_event_id": 3, "kind": "annotation", "reason": "alasan pribadi", "count": 1 }),
        ),
        &everyone(),
        &staffed(),
    );
    assert_eq!(
        Value::Object(entry.meta.unwrap()),
        json!({ "audit_event_id": 3, "kind": "annotation" })
    );

    // A classified action none of whose keys are allowed shows an empty `meta`, not the whole.
    let entry = mask(
        raw("employee.created", Some("employee:7"), json!({ "full_name": "Joko" })),
        &everyone(),
        &staffed(),
    );
    assert_eq!(entry.meta, Some(serde_json::Map::new()));
}

#[test]
fn hashes_are_truncated_and_carry_no_value() {
    let hash = "9f2c4e7a1b3d5f60a8c2e4d6f8b0a2c4e6d8f0a2b4c6d8e0f2a4b6c8d0e2f4a6";
    let mut row = raw(
        "employee.updated",
        Some("employee:7"),
        json!({ "fields": ["full_name"] }),
    );
    row.before_hash = Some(hash.to_owned());
    row.after_hash = Some(hash.chars().rev().collect());

    let entry = mask(row, &everyone(), &staffed());

    assert_eq!(entry.before.as_deref(), Some("9f2c4e7a"));
    assert_eq!(entry.after.as_deref().map(str::len), Some(8));
    let shown = format!("{entry:?}");
    assert!(!shown.contains(&hash[..20]), "a long run of the fingerprint is shown");
    // No fingerprint, none shown.
    let entry = mask(raw("employee.updated", None, json!({})), &everyone(), &staffed());
    assert_eq!((entry.before, entry.after), (None, None));
}

#[test]
fn employee_name_shown_only_with_employees_view_and_in_scope() {
    let row = || raw("employee.identity_viewed", Some("employee:7"), json!({}));

    // Holds employees.view and the employee is in the view: the number and the name.
    let entry = mask(row(), &everyone(), &staffed());
    let subject = entry.subject.unwrap();
    assert_eq!(subject.text, "E-7");
    assert_eq!(subject.name.as_deref(), Some("Joko Widodo"));
    assert_eq!((subject.kind.as_deref(), subject.id), (Some("employee"), Some(7)));

    // No employees.view: only the number.
    let blind = Viewer {
        names: false,
        seen: None,
    };
    let subject = mask(row(), &blind, &staffed()).subject.unwrap();
    assert_eq!(subject.text, "E-7");
    assert_eq!(subject.name, None);

    // employees.view, but the view does not reach this employee: only the number.
    let limited = Viewer {
        names: true,
        seen: Some(Arc::new(HashSet::from([8]))),
    };
    let subject = mask(row(), &limited, &staffed()).subject.unwrap();
    assert_eq!(subject.text, "E-7");
    assert_eq!(subject.name, None);
    // ...and the one it does reach is named.
    let other = raw("employee.identity_viewed", Some("employee:8"), json!({}));
    assert_eq!(
        mask(other, &limited, &staffed()).subject.unwrap().name.as_deref(),
        Some("Kiki Amelia")
    );

    // The name appears nowhere else in what is shown to the reader without it.
    let shown = format!("{:?}", mask(row(), &blind, &staffed()));
    assert!(!shown.contains("Joko"), "{shown}");

    // An employee the directory does not know is shown as the subject was written, without a name.
    let gone = raw("employee.identity_viewed", Some("employee:99"), json!({}));
    let subject = mask(gone, &everyone(), &staffed()).subject.unwrap();
    assert_eq!(subject.text, "employee:99");
    assert_eq!(subject.name, None);
}

#[test]
fn what_is_not_an_employee_is_shown_as_written_and_the_actor_by_name() {
    let entry = mask(
        raw("analytics.report_run", Some("analytics_export:1"), json!({})),
        &everyone(),
        &staffed(),
    );
    let subject = entry.subject.unwrap();
    assert_eq!(subject.text, "analytics_export:1");
    assert_eq!(subject.name, None);
    assert_eq!(entry.label.as_deref(), Some("Laporan khusus dijalankan"));
    assert_eq!(entry.category, Some(Category::Access));
    let actor = entry.actor.unwrap();
    assert_eq!(
        (actor.sub.as_str(), actor.name.as_deref()),
        ("sub-dewi", Some("Dewi Lestari"))
    );

    // An account that is gone is the platform's id; the system is no one.
    let mut lonely = raw("employee.created", None, json!({}));
    lonely.actor_sub = Some("sub-hilang".to_owned());
    let actor = mask(lonely, &everyone(), &staffed()).actor.unwrap();
    assert_eq!((actor.sub.as_str(), actor.name), ("sub-hilang", None));
    let mut by_system = raw("leave.accrued", None, json!({}));
    by_system.actor_sub = None;
    assert_eq!(mask(by_system, &everyone(), &staffed()).actor, None);

    // A subject that only looks like an object is not one.
    for text in ["employee:abc", "employees", "E-7"] {
        let entry = mask(raw("employee.created", Some(text), json!({})), &everyone(), &staffed());
        assert_eq!(entry.subject.unwrap().text, text);
    }
}

#[test]
fn the_filter_says_which_actions_and_how_many_rows() {
    let any = TrailFilter::default();
    assert_eq!(any.actions(), None);
    assert_eq!(any.bounded(), DEFAULT_LIMIT);
    assert_eq!(
        TrailFilter {
            limit: 1,
            ..any.clone()
        }
        .bounded(),
        1
    );
    assert_eq!(
        TrailFilter {
            limit: 100_000,
            ..any.clone()
        }
        .bounded(),
        MAX_LIMIT
    );

    let action = Some("employee.updated".to_owned());
    let named = TrailFilter {
        action: action.clone(),
        ..any.clone()
    };
    assert_eq!(named.actions(), Some(vec!["employee.updated".to_owned()]));
    let kind = TrailFilter {
        category: Some(Category::Export),
        ..any.clone()
    };
    let exports = kind.actions().unwrap();
    assert!(exports.contains(&"employee.exported".to_owned()));
    assert!(!exports.contains(&"employee.updated".to_owned()));
    // An action that is not of the kind asked for matches nothing; one of it matches itself.
    let both = TrailFilter {
        action,
        category: Some(Category::Export),
        ..any.clone()
    };
    assert_eq!(both.actions(), Some(Vec::new()));
    let same = TrailFilter {
        action: Some("employee.exported".to_owned()),
        category: Some(Category::Export),
        ..any.clone()
    };
    assert_eq!(same.actions(), Some(vec!["employee.exported".to_owned()]));
    let object = TrailFilter {
        object: Some(Object {
            kind: "employee".to_owned(),
            id: 7,
        }),
        ..any
    };
    assert_eq!(object.subject().as_deref(), Some("employee:7"));
}

struct Seeded {
    r1: u64,
    r2: u64,
    r3: u64,
    r4: u64,
    r5: u64,
}

/// Five rows of this tenant and one of another that looks like the first.
async fn seed() -> Seeded {
    let maju = tenant().await;
    let sentosa = other_tenant().await;
    in_tenant("maju-jaya", async || {
        let r1 = row(
            &maju,
            Some("sub-dewi"),
            "employee.updated",
            Some("employee:1"),
            json!({ "fields": ["full_name"] }),
            Some("c-1"),
            "2026-12-01T03:00:00Z",
        )
        .await;
        let r2 = row(
            &maju,
            Some("sub-eko"),
            "leave.approved",
            Some("leave_request:5"),
            json!({}),
            Some("c-2"),
            "2026-12-02T03:00:00Z",
        )
        .await;
        let r3 = row(
            &maju,
            Some("sub-dewi"),
            "employee.exported",
            Some("employees"),
            json!({ "count": 12 }),
            Some("c-3"),
            "2026-12-03T03:00:00Z",
        )
        .await;
        let r4 = row(
            &maju,
            Some("sub-eko"),
            "employee.identity_viewed",
            Some("employee:1"),
            json!({}),
            Some("c-1"),
            "2026-12-04T03:00:00Z",
        )
        .await;
        let r5 = row(
            &maju,
            Some("sub-dewi"),
            "payroll.exported",
            Some("payroll:2026-12"),
            json!({ "rows": 40 }),
            Some("c-5"),
            "2026-12-05T03:00:00Z",
        )
        .await;
        row(
            &sentosa,
            Some("sub-dewi"),
            "employee.updated",
            Some("employee:1"),
            json!({}),
            Some("c-1"),
            "2026-12-02T03:00:00Z",
        )
        .await;

        Seeded { r1, r2, r3, r4, r5 }
    })
    .await
}

async fn find(sub: &str, filter: TrailFilter) -> Result<Vec<u64>, TrailRefusal> {
    let actor = user(sub).await;
    let tenant = tenant().await;
    in_tenant("maju-jaya", async || {
        read_trail::search(&ports(), &tenant, &actor, filter)
            .await
            .unwrap()
            .map(|page| page.entries.iter().map(|entry| entry.id).collect())
    })
    .await
}

#[laravel::test(app = create)]
async fn search_filters_actor_action_category_object_time_correlation(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    staff(&app, &platform).await;
    let s = seed().await;
    let any = TrailFilter::default;

    let by = |sub: &str| TrailFilter {
        by_sub: Some(sub.to_owned()),
        ..any()
    };
    // The newest first, and nothing of the other tenant, whichever way it is asked for.
    assert_eq!(find(AUDITOR, any()).await.unwrap(), [s.r5, s.r4, s.r3, s.r2, s.r1]);
    assert_eq!(find(AUDITOR, by("sub-dewi")).await.unwrap(), [s.r5, s.r3, s.r1]);
    assert_eq!(find(AUDITOR, by("sub-nobody")).await.unwrap(), Vec::<u64>::new());
    let action = TrailFilter {
        action: Some("employee.updated".to_owned()),
        ..any()
    };
    assert_eq!(find(AUDITOR, action).await.unwrap(), [s.r1]);
    let kind = |category| TrailFilter {
        category: Some(category),
        ..any()
    };
    assert_eq!(find(AUDITOR, kind(Category::Export)).await.unwrap(), [s.r5, s.r3]);
    assert_eq!(find(AUDITOR, kind(Category::Access)).await.unwrap(), [s.r4]);
    assert_eq!(
        find(AUDITOR, kind(Category::Security)).await.unwrap(),
        Vec::<u64>::new()
    );
    let object = TrailFilter {
        object: Some(Object {
            kind: "employee".to_owned(),
            id: 1,
        }),
        ..any()
    };
    assert_eq!(find(AUDITOR, object).await.unwrap(), [s.r4, s.r1]);
    let between = TrailFilter {
        from: Some(at("2026-12-02T00:00:00Z")),
        until: Some(at("2026-12-04T03:00:00Z")),
        ..any()
    };
    // Both ends are in.
    assert_eq!(find(AUDITOR, between).await.unwrap(), [s.r4, s.r3, s.r2]);
    let correlated = TrailFilter {
        correlation_id: Some("c-1".to_owned()),
        ..any()
    };
    assert_eq!(find(AUDITOR, correlated).await.unwrap(), [s.r4, s.r1]);
    // Filters narrow one another.
    let both = TrailFilter {
        by_sub: Some("sub-eko".to_owned()),
        category: Some(Category::Access),
        ..any()
    };
    assert_eq!(find(AUDITOR, both).await.unwrap(), [s.r4]);
    let none = TrailFilter {
        action: Some("employee.updated".to_owned()),
        category: Some(Category::Export),
        ..any()
    };
    assert_eq!(find(AUDITOR, none).await.unwrap(), Vec::<u64>::new());
    // An action nobody classified can still be asked for by its name.
    let id = in_tenant("maju-jaya", async || {
        row(
            &tenant().await,
            Some("sub-dewi"),
            "nowhere.exploded",
            None,
            json!({ "count": 1 }),
            None,
            "2026-12-06T03:00:00Z",
        )
        .await
    })
    .await;
    let strange = TrailFilter {
        action: Some("nowhere.exploded".to_owned()),
        ..any()
    };
    assert_eq!(find(AUDITOR, strange).await.unwrap(), [id]);
}

#[laravel::test(app = create)]
async fn search_pages_by_cursor_newest_first_and_ends(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    staff(&app, &platform).await;
    let s = seed().await;
    let actor = user(AUDITOR).await;
    let tenant = tenant().await;

    let page = |before: Option<u64>| {
        let actor = actor.clone();
        let tenant = tenant.clone();
        async move {
            in_tenant("maju-jaya", async || {
                let filter = TrailFilter {
                    before,
                    limit: 2,
                    ..TrailFilter::default()
                };
                read_trail::search(&ports(), &tenant, &actor, filter)
                    .await
                    .unwrap()
                    .unwrap()
            })
            .await
        }
    };
    let first = page(None).await;
    assert_eq!(
        first.entries.iter().map(|entry| entry.id).collect::<Vec<_>>(),
        [s.r5, s.r4]
    );
    assert_eq!(first.next, Some(s.r4));
    let second = page(first.next).await;
    assert_eq!(
        second.entries.iter().map(|entry| entry.id).collect::<Vec<_>>(),
        [s.r3, s.r2]
    );
    assert_eq!(second.next, Some(s.r2));
    let third = page(second.next).await;
    assert_eq!(third.entries.iter().map(|entry| entry.id).collect::<Vec<_>>(), [s.r1]);
    assert_eq!(third.next, None);
}

#[laravel::test(app = create)]
async fn what_search_gives_is_masked_with_the_names_the_reader_may_have(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    staff(&app, &platform).await;
    Person::with(&app, &platform, "sub-dewi", &[permission::SELF_VIEW]).await;
    let dewi = employee("E-1", "Dewi Lestari", "2023-01-02", Some("sub-dewi")).await;
    let maju = tenant().await;
    in_tenant("maju-jaya", async || {
        row(
            &maju,
            Some("sub-dewi"),
            "employee.identity_viewed",
            Some(&format!("employee:{dewi}")),
            json!({ "email": "dewi@example.test", "count": 1 }),
            None,
            "2026-12-04T03:00:00Z",
        )
        .await;
        row(
            &maju,
            Some("sub-eko"),
            "nowhere.exploded",
            None,
            json!({ "rahasia": "gaji 50 juta" }),
            None,
            "2026-12-05T03:00:00Z",
        )
        .await;
    })
    .await;
    let read = |sub: &'static str| {
        let maju = maju.clone();
        async move {
            let actor = user(sub).await;
            in_tenant("maju-jaya", async || {
                read_trail::search(&ports(), &maju, &actor, TrailFilter::default())
                    .await
                    .unwrap()
                    .unwrap()
                    .entries
            })
            .await
        }
    };

    // The reader who holds employees.view is given the name beside the number.
    let named = read(AUDITOR).await;
    let seen = named
        .iter()
        .find(|entry| entry.action == "employee.identity_viewed")
        .unwrap();
    let subject = seen.subject.as_ref().unwrap();
    assert_eq!(subject.text, "E-1");
    assert_eq!(subject.name.as_deref(), Some("Dewi Lestari"));
    assert_eq!(seen.actor.as_ref().unwrap().name.as_deref(), Some("Dewi Lestari"));
    assert_eq!(seen.meta.as_ref().unwrap().get("count"), Some(&json!(1)));
    assert!(!seen.meta.as_ref().unwrap().contains_key("email"));
    let strange = named.iter().find(|entry| entry.action == "nowhere.exploded").unwrap();
    assert_eq!(strange.meta, None);

    // The one who does not is given the number, and nothing of the name anywhere.
    let plain = read(NAMELESS).await;
    let seen = plain
        .iter()
        .find(|entry| entry.action == "employee.identity_viewed")
        .unwrap();
    let subject = seen.subject.as_ref().unwrap();
    assert_eq!((subject.text.as_str(), subject.name.as_deref()), ("E-1", None));
    assert!(!format!("{:?}", subject).contains("Lestari"));
}

#[laravel::test(app = create)]
async fn viewer_without_audit_view_gets_403(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    staff(&app, &platform).await;
    seed().await;
    // A person limited to a branch does not hold the permission at all: it is the company's.
    let barat = add_branch("maju-jaya", "MAJU", "Cabang Barat", false);
    let limited = user(NAMELESS).await;
    let scope = TenantScope::of(&tenant().await);
    in_tenant("maju-jaya", async || {
        branch_access::save(scope, limited.id, &[barat]).await.unwrap();
    })
    .await;

    // Holds analytics.view, not audit.view; and the one limited to a branch.
    for sub in [OUTSIDER, NAMELESS] {
        assert_eq!(
            find(sub, TrailFilter::default()).await,
            Err(TrailRefusal::NotAllowed),
            "{sub} read the trail"
        );
        let actor = user(sub).await;
        let tenant = tenant().await;
        let chain = in_tenant("maju-jaya", async || {
            read_trail::chain(&ports(), &tenant, &actor, "c-1").await.unwrap()
        })
        .await;
        assert!(matches!(chain, Err(TrailRefusal::NotAllowed)), "{sub} read a chain");
    }
    // Whoever holds it reads.
    assert!(find(AUDITOR, TrailFilter::default()).await.is_ok());
    // The refusal reaches a client as 403, and says what it is in Indonesian.
    assert_eq!(
        crate::domains::analytics::delivery::http::responses::trail_status(TrailRefusal::NotAllowed),
        (403, "forbidden")
    );
    assert!(TrailRefusal::NotAllowed.message().contains("jejak audit"));
}

#[laravel::test(app = create)]
async fn another_tenants_row_with_the_same_correlation_id_and_object_is_not_found(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    staff(&app, &platform).await;
    let s = seed().await;

    // The row of the other tenant has the correlation id and the object of the first: it is not found.
    let correlated = TrailFilter {
        correlation_id: Some("c-1".to_owned()),
        ..TrailFilter::default()
    };
    assert_eq!(find(AUDITOR, correlated).await.unwrap(), [s.r4, s.r1]);
    let tenant = tenant().await;
    let actor = user(AUDITOR).await;
    let chain = in_tenant("maju-jaya", async || {
        read_trail::chain(&ports(), &tenant, &actor, "c-1")
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    assert_eq!(
        chain.audit.iter().map(|entry| entry.id).collect::<Vec<_>>(),
        [s.r1, s.r4],
        "the chain of c-1 is this tenant's two rows, the oldest first"
    );
}

#[laravel::test(app = create)]
async fn chain_returns_audit_outbox_and_deliveries_for_one_correlation_id(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    staff(&app, &platform).await;
    let maju = tenant().await;
    let sentosa = other_tenant().await;
    let actor = user(KEEPER).await;
    let me = user(AUDITOR).await;

    in_tenant("maju-jaya", async || {
        // The accounting system is registered, so that a delivery is made.
        let saved = manage_endpoint::save(
            &integrations::ports(),
            &maju,
            &actor,
            EndpointCommand {
                url: "https://akuntansi.example.test/hrms/events".to_owned(),
                signing_secret: Some("rahasia-penandatangan-akuntansi-01".to_owned()),
                active: true,
            },
        )
        .await
        .unwrap();
        assert!(saved.is_ok());

        // Everything done under one correlation id: a row of the trail, an event, a delivery.
        resume_correlation("kasus-42");
        audit::record(
            &maju,
            Some(&actor),
            "payroll.exported",
            "payroll:2026-12",
            json!({ "rows": 40 }),
        )
        .await
        .unwrap();
        events::publish(
            &maju,
            Some(&actor),
            "hrms.payroll.exported.v1",
            "payroll:2026-12",
            json!({ "gaji": 123456789 }),
        )
        .await
        .unwrap();
        let queued = integrations::deliver_events::enqueue(
            &integrations::ports(),
            &maju,
            &Draft {
                event_name: "hrms.payroll.cutoff_exported.v1".to_owned(),
                idempotency_key: "kunci-kasus-42".to_owned(),
                subject: "payroll:2026-12".to_owned(),
                payload: json!({ "total": 16250000 }),
            },
        )
        .await
        .unwrap();
        assert!(queued);
        // Something else, under another id, and the same id in another tenant.
        resume_correlation("kasus-43");
        audit::record(&maju, Some(&actor), "payroll.exported", "payroll:2026-11", json!({}))
            .await
            .unwrap();
        resume_correlation("kasus-42");
        row(
            &sentosa,
            Some("sub-dewi"),
            "payroll.exported",
            Some("payroll:RAHASIA"),
            json!({}),
            Some("kasus-42"),
            "2026-12-05T03:00:00Z",
        )
        .await;
        create!(OutboxEvent {
            event_id: "e-lain".to_owned(),
            tenant_id: sentosa.id,
            tenant_public_id: sentosa.sso_tenant_id.clone(),
            name: "hrms.rahasia.v1".to_owned(),
            subject: "rahasia:1".to_owned(),
            payload: Json(json!({})),
            correlation_id: Some("kasus-42".to_owned()),
        })
        .await
        .unwrap();
    })
    .await;

    let chain = in_tenant("maju-jaya", async || {
        read_trail::chain(&ports(), &maju, &me, "kasus-42")
            .await
            .unwrap()
            .unwrap()
    })
    .await;

    assert_eq!(chain.correlation_id, "kasus-42");
    // Only what carried the id: the saving of the endpoint was done under another.
    let actions: Vec<&str> = chain.audit.iter().map(|entry| entry.action.as_str()).collect();
    assert_eq!(actions, ["payroll.exported"]);
    let sources: Vec<(HopSource, &str)> = chain.hops.iter().map(|hop| (hop.source, hop.name.as_str())).collect();
    assert_eq!(
        sources,
        [
            (HopSource::Outbox, "hrms.payroll.exported.v1"),
            (HopSource::Delivery, "hrms.payroll.cutoff_exported.v1"),
        ]
    );
    let outbox = &chain.hops[0];
    assert_eq!(outbox.subject.text, "payroll:2026-12");
    assert_eq!(outbox.state, "pending");
    let delivery = &chain.hops[1];
    assert_eq!(delivery.state, "pending");
    assert_eq!(delivery.attempts, 0);
    // Neither the payload of the event nor the body of the delivery, nor the other tenant, is in it.
    let shown = format!("{chain:?}");
    for secret in ["123456789", "16250000", "RAHASIA", "rahasia:1", "kasus-43"] {
        assert!(!shown.contains(secret), "{secret} is shown: {shown}");
    }
    // An id that left nothing is an empty chain, not an error.
    let none = in_tenant("maju-jaya", async || {
        read_trail::chain(&ports(), &maju, &me, "tak-ada")
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    assert!(none.audit.is_empty() && none.hops.is_empty());
    const { assert!(CHAIN_LIMIT >= 100) };
}

/// `read_trail` already refuses whoever the platform has suspended (they hold nothing); the names are
/// refused on their own account too, for whoever asks the viewer directly.
#[laravel::test(app = create)]
async fn a_reader_the_platform_has_suspended_is_given_no_names(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    staff(&app, &platform).await;
    let (maju, actor) = (tenant().await, user(AUDITOR).await);
    let before = in_tenant("maju-jaya", async || ReaderViewers.of(&maju, &actor).await.unwrap()).await;
    assert!(before.names, "the one who holds employees.view is given names");

    update!(User::query().filter(User::id.eq(actor.id)) { suspended: true })
        .await
        .unwrap();
    let after = in_tenant("maju-jaya", async || ReaderViewers.of(&maju, &actor).await.unwrap()).await;
    assert!(!after.names, "the one the platform has suspended is given none");
}
