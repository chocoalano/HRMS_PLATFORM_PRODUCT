//! What the audit trail says about each entry, and that an entry stays as written.

use crate::shared::audit::{self, AuditEvent};
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{create, in_tenant, platform, sign_in, tenant_id};
use laravel::db::Json;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::json;

async fn local_tenant() -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")),
        create!(Tenant { name: "maju-jaya", .. }),
    )
    .await
    .unwrap()
}

async fn trail() -> Vec<AuditEvent> {
    AuditEvent::query().order_by(AuditEvent::id.asc()).get().await.unwrap()
}

#[laravel::test(app = create)]
async fn an_entry_can_be_neither_changed_nor_removed(_app: Application) {
    in_tenant("maju-jaya", async || {
        let tenant = local_tenant().await;
        audit::record(
            &tenant,
            None,
            "employee.created",
            "E-001",
            json!({ "fields": ["full_name"] }),
        )
        .await
        .unwrap();

        let changed = update!(AuditEvent::query() {
            meta: Json(json!({}))
        })
        .await;
        let removed = AuditEvent::query().delete().await;
        let emptied = laravel::db::query!("TRUNCATE audit_events").statement().await;

        assert!(changed.is_err(), "an entry was changed");
        assert!(removed.is_err(), "an entry was removed");
        assert!(emptied.is_err(), "the trail was emptied");
        let kept = trail().await;
        assert_eq!(kept.len(), 1);
        assert_eq!(*kept[0].meta, json!({ "fields": ["full_name"] }));
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_entry_names_the_platform_account_and_the_request_behind_it(app: Application) {
    in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in(&app, &platform, "sub-budi").await;
        app.get("/dashboard").with_cookies_from(&budi).await.assert_ok();
        let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        access::sync_access(
            &user,
            &local_tenant().await,
            &[],
            &[permission::EMPLOYEES_EXPORT.to_owned()],
        )
        .await
        .unwrap();

        // The caller ties two requests together with one id of its own.
        for _ in 0..2 {
            app.get("/employee-exports?format=csv&purpose=Rekap+audit+internal")
                .header("x-correlation-id", "import-batch-7")
                .with_cookies_from(&budi)
                .await
                .assert_ok();
        }

        let entries = trail().await;
        assert_eq!(entries.len(), 2);
        for entry in &entries {
            assert_eq!(entry.actor_sub.as_deref(), Some("sub-budi"));
            assert_eq!(entry.correlation_id.as_deref(), Some("import-batch-7"));
        }
        let causes: Vec<&str> = entries
            .iter()
            .filter_map(|entry| entry.causation_id.as_deref())
            .collect();
        assert_eq!(causes.len(), 2, "each entry names its request");
        assert_ne!(causes[0], causes[1]);
        assert!(!causes.contains(&"import-batch-7"));
    })
    .await;
}

/// What the catalog says of the trail's table: its triggers, or its indexes.
async fn catalog(what: &str) -> Vec<String> {
    in_tenant("maju-jaya", async || {
        let statement = match what {
            "triggers" => laravel::db::query!(
                "SELECT tgname::text AS value FROM pg_trigger WHERE tgrelid = 'hrms.audit_events'::regclass AND NOT tgisinternal ORDER BY 1"
            ),
            _ => laravel::db::query!(
                "SELECT indexdef AS value FROM pg_indexes WHERE schemaname = 'hrms' AND tablename = 'audit_events'"
            ),
        };

        statement
            .select()
            .await
            .unwrap()
            .into_iter()
            .map(|row| row.try_get::<String>("value").unwrap())
            .collect()
    })
    .await
}

#[laravel::test(app = create)]
async fn access_is_written_with_its_purpose_and_a_plain_record_without(_app: Application) {
    in_tenant("maju-jaya", async || {
        let tenant = local_tenant().await;
        audit::record(&tenant, None, "employee.created", "employee:1", json!({}))
            .await
            .unwrap();
        audit::record_change(
            &tenant,
            None,
            "employee.updated",
            "employee:1",
            json!({}),
            Some(&json!({ "a": 1 })),
            Some(&json!({ "a": 2 })),
        )
        .await
        .unwrap();
        audit::record_access(
            &tenant,
            None,
            "employee.identity_viewed",
            "employee:1",
            Some("Verifikasi BPJS"),
            json!({ "fields": ["nik"] }),
        )
        .await
        .unwrap();
        // No purpose, a blank one, and one too long for the column.
        audit::record_access(&tenant, None, "payroll.payslip_viewed", "payroll:1", None, json!({}))
            .await
            .unwrap();
        audit::record_access(
            &tenant,
            None,
            "payroll.payslip_viewed",
            "payroll:2",
            Some("   "),
            json!({}),
        )
        .await
        .unwrap();
        audit::record_access(
            &tenant,
            None,
            "payroll.payslip_viewed",
            "payroll:3",
            Some(&"x".repeat(500)),
            json!({}),
        )
        .await
        .unwrap();

        let kept = trail().await;
        let purposes: Vec<Option<&str>> = kept.iter().map(|entry| entry.purpose.as_deref()).collect();
        let long = "x".repeat(audit::PURPOSE_LENGTH);
        assert_eq!(
            purposes,
            [None, None, Some("Verifikasi BPJS"), None, None, Some(long.as_str())]
        );
        // `record_change` still keeps the fingerprints, as it did.
        assert!(kept[1].before_hash.is_some() && kept[1].after_hash.is_some());
        assert!(kept[2].before_hash.is_none() && kept[2].after_hash.is_none());
        // An access is written with the request behind it, as any entry is.
        assert!(kept[2].correlation_id.is_some());
    })
    .await;
}

#[laravel::test(app = create)]
async fn audit_stays_append_only_after_migration(_app: Application) {
    in_tenant("maju-jaya", async || {
        let tenant = local_tenant().await;
        // An insert with the new column works...
        audit::record_access(
            &tenant,
            None,
            "employee.identity_viewed",
            "employee:1",
            Some("Verifikasi"),
            json!({}),
        )
        .await
        .unwrap();

        // ...and neither that column nor any other changes afterwards, nor does the row go, nor the trail.
        let changed = update!(AuditEvent::query() {
            purpose: Some("Lain".to_owned())
        })
        .await;
        let removed = AuditEvent::query().delete().await;
        let emptied = laravel::db::query!("TRUNCATE audit_events").statement().await;
        assert!(changed.is_err(), "the purpose of an entry was changed");
        assert!(removed.is_err(), "an entry was removed");
        assert!(emptied.is_err(), "the trail was emptied");
        let kept = trail().await;
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].purpose.as_deref(), Some("Verifikasi"));
    })
    .await;

    // The refusal is the table's own: both triggers are still on it.
    let triggers = catalog("triggers").await;
    assert_eq!(triggers, ["audit_events_append_only", "audit_events_no_truncate"]);
}

#[laravel::test(app = create)]
async fn the_trail_has_the_indexes_the_readers_and_the_detectors_need(_app: Application) {
    let definitions = catalog("indexes").await;

    for columns in [
        "(tenant_id, action, id)",
        "(tenant_id, actor_sub, id)",
        "(tenant_id, correlation_id)",
    ] {
        assert!(
            definitions.iter().any(|definition| definition.ends_with(columns)),
            "no index on {columns}: {definitions:#?}"
        );
    }
}
