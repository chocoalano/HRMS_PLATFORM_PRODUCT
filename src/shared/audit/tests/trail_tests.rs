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
