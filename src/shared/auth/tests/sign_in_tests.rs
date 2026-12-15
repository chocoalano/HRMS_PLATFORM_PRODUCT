use crate::testing::fixtures as common;

use crate::domains::employees::records::Employee;
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantContext};
use common::{create, platform, push_event, sign_in, tenant_id};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sso_sas::{Account, Identity};

const ACCESS_DENIED: &str =
    "Masuk dibatalkan, atau akun Anda belum diberi akses ke aplikasi ini. Hubungi admin organisasi Anda.";
const SIGN_IN_FAILED: &str =
    "Masuk tidak berhasil. Coba lagi, atau hubungi admin organisasi Anda bila masalahnya berlanjut.";

async fn user_by_sub(sub: &str) -> laravel::Result<User> {
    Ok(User::first_where(User::sub.eq(sub)).await?.expect("the user exists"))
}

#[laravel::test(app = create)]
async fn login_redirects_to_the_platform(app: Application) {
    common::in_tenant("maju-jaya", async || {
        app.get("/login")
            .await
            .assert_redirect_contains("/auth/sso-sas/redirect");
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_guest_is_sent_to_login(app: Application) {
    common::in_tenant("maju-jaya", async || {
        app.get("/dashboard").await.assert_redirect_contains("/login");
        app.get("/").await.assert_ok().assert_inertia().component("Welcome");
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_signed_in_person_is_taken_from_the_welcome_page_to_the_dashboard(app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let platform = platform();
        let _fake = platform.serve();

        let signed_in = sign_in(&app, &platform, "sub-budi").await;
        app.get("/")
            .with_cookies_from(&signed_in)
            .await
            .assert_redirect_contains("/dashboard");
        app.get("/dashboard")
            .with_cookies_from(&signed_in)
            .await
            .assert_ok()
            .assert_inertia()
            .component("Dashboard");

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn signing_in_creates_the_user_by_sub_and_updates_it_later(app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let platform = platform();
        let _fake = platform.serve();

        let first = sign_in(&app, &platform, "sub-sari").await;
        first.assert_redirect();
        let user = user_by_sub("sub-sari").await?;
        assert_eq!(user.name, "Sari Wijaya");
        assert_eq!(user.email, "sari@example.test");
        assert!(user.email_verified);
        first.assert_authenticated_as(&user);

        platform.rename("sub-sari", "Sari Kusuma");
        sign_in(&app, &platform, "sub-sari").await;

        assert_eq!(User::query().count().await?, 1);
        assert_eq!(user_by_sub("sub-sari").await?.name, "Sari Kusuma");

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn a_refused_sign_in_is_explained_on_the_welcome_page(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();

        let start = app.get("/auth/sso-sas/redirect").await;
        let refused = app
            .get("/auth/sso-sas/callback?error=access_denied")
            .with_cookies_from(&start)
            .await;
        refused.assert_redirect();

        let welcome = app.get("/").with_cookies_from(&refused).await;
        welcome
            .assert_ok()
            .assert_inertia()
            .component("Welcome")
            .equals("sign_in_error", ACCESS_DENIED);
        welcome.assert_dont_see("access_denied");

        // It is said once, and a plain visit says nothing.
        app.get("/")
            .with_cookies_from(&welcome)
            .await
            .assert_inertia()
            .equals("sign_in_error", Value::Null);
        app.get("/")
            .await
            .assert_ok()
            .assert_inertia()
            .equals("sign_in_error", Value::Null);
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_unknown_sign_in_error_gets_a_general_message(app: Application) {
    common::in_tenant("maju-jaya", async || {
        app.get("/")
            .with_session(json!({ "sso_sas.error": "<script>kode_aneh</script>" }))
            .await
            .assert_ok()
            .assert_dont_see("kode_aneh")
            .assert_inertia()
            .equals("sign_in_error", SIGN_IN_FAILED);
    })
    .await;
}

#[laravel::test(app = create)]
async fn there_is_no_register_route(app: Application) {
    common::in_tenant("maju-jaya", async || {
        app.get("/register").await.assert_not_found();
        app.post("/register").await.assert_not_found();
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_suspended_account_event_marks_the_user(app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let platform = platform();
        let _fake = platform.serve();
        sign_in(&app, &platform, "sub-sari").await;

        push_event(&app, &platform.event_token("sub-sari", "account-suspended", json!({})))
            .await
            .assert_status(202);
        assert!(user_by_sub("sub-sari").await?.suspended);

        push_event(&app, &platform.event_token("sub-sari", "account-restored", json!({})))
            .await
            .assert_status(202);
        assert!(!user_by_sub("sub-sari").await?.suspended);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn an_account_deleted_event_anonymises_the_user_and_unlinks_the_employee(
    app: Application,
) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let platform = platform();
        let _fake = platform.serve();
        sign_in(&app, &platform, "sub-sari").await;
        sign_in(&app, &platform, "sub-budi").await;
        let sari = user_by_sub("sub-sari").await?;
        let budi = user_by_sub("sub-budi").await?;

        let tenant = create!(Tenant {
            sso_tenant_id: tenant_id("maju-jaya"),
            name: "Maju Jaya",
        })
        .await?;
        let employee = create!(Employee {
            tenant_id: tenant.id,
            employee_number: "EMP-001",
            full_name: "Sari Wijaya",
            user_id: Some(sari.id),
        })
        .await?;
        let other = create!(Employee {
            tenant_id: tenant.id,
            employee_number: "EMP-002",
            full_name: "Budi Santoso",
            user_id: Some(budi.id),
        })
        .await?;
        // Sari also has a record in a second tenant.
        let sentosa = create!(Tenant {
            sso_tenant_id: tenant_id("sentosa"),
            name: "Sentosa",
        })
        .await?;
        let elsewhere = common::in_tenant("sentosa", async || {
            create!(Employee {
                tenant_id: sentosa.id,
                employee_number: "S-007",
                full_name: "Sari W.",
                user_id: Some(sari.id),
            })
            .await
        })
        .await?;

        push_event(&app, &platform.event_token("sub-sari", "account-deleted", json!({})))
            .await
            .assert_status(202);

        let gone = user_by_sub("sub-sari").await?;
        assert!(gone.deleted_at.is_some());
        assert_eq!(gone.name, "Akun dihapus");
        assert!(!gone.email.contains("sari"));
        assert!(!gone.email_verified);

        let kept = Employee::find(employee.id).await?.expect("the employee stays");
        assert_eq!(kept.user_id, None);
        assert_eq!(kept.full_name, "Sari Wijaya");
        assert_eq!(Employee::find(other.id).await?.unwrap().user_id, Some(budi.id));

        // Each tenant's trail, in its own database, says its record let go of the account, and why;
        // nobody did it by hand.
        for (slug, tenant, number) in [("maju-jaya", &tenant, "EMP-001"), ("sentosa", &sentosa, "S-007")] {
            let unlinked = common::in_tenant(slug, async || {
                AuditEvent::query()
                    .filter(AuditEvent::action.eq("employee.account_unlinked"))
                    .get()
                    .await
            })
            .await?;
            assert_eq!(unlinked.len(), 1, "{slug}");
            assert_eq!(unlinked[0].tenant_id, tenant.id);
            assert_eq!(unlinked[0].subject.as_deref(), Some(number));
            assert_eq!(unlinked[0].actor_user_id, None);
            assert_eq!(
                unlinked[0].meta.0,
                json!({ "user_id": sari.id, "reason": "account_deleted" })
            );
        }
        let elsewhere = common::in_tenant("sentosa", async || Employee::find(elsewhere.id).await).await?;
        assert_eq!(elsewhere.unwrap().user_id, None);

        let untouched = user_by_sub("sub-budi").await?;
        assert_eq!(untouched.name, "Budi Santoso");
        assert!(untouched.deleted_at.is_none());

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn revoked_platform_access_ends_the_session(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();

        let signed_in = sign_in(&app, &platform, "sub-budi").await;
        app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();

        // The platform tells the application when someone loses every tenant; asking again alone would not end it.
        platform.grant("sub-budi", vec![]);
        push_event(
            &app,
            &platform.event_token("sub-budi", "access-changed", json!({ "tenants": [] })),
        )
        .await
        .assert_status(202);

        app.get("/dashboard")
            .with_cookies_from(&signed_in)
            .await
            .assert_redirect_contains("/auth/sso-sas/redirect");
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_deleted_account_is_not_filled_in_again_by_a_later_sync(app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let platform = platform();
        let _fake = platform.serve();
        sign_in(&app, &platform, "sub-budi").await;
        push_event(&app, &platform.event_token("sub-budi", "account-deleted", json!({})))
            .await
            .assert_status(202);
        let gone = user_by_sub("sub-budi").await?;

        let synced = User::sync(&Identity {
            sub: "sub-budi".to_owned(),
            name: Some("Sari Wijaya".to_owned()),
            email: Some("sari@example.test".to_owned()),
            email_verified: true,
            tenants: vec![],
        })
        .await?;

        assert_eq!(synced.id, gone.id);
        let after = user_by_sub("sub-budi").await?;
        assert_eq!(after.name, "Akun dihapus");
        assert_eq!(after.email, gone.email);
        assert!(!after.email_verified);
        assert!(after.deleted_at.is_some());

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn one_unreachable_organization_does_not_keep_a_deleted_accounts_name(app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let platform = platform();
        let _fake = platform.serve();
        sign_in(&app, &platform, "sub-sari").await;
        let sari = user_by_sub("sub-sari").await?;
        // Listed first, so that it is met first.
        create!(Tenant {
            sso_tenant_id: tenant_id("sentosa"),
            name: "Sentosa",
        })
        .await?;
        let tenant = create!(Tenant {
            sso_tenant_id: tenant_id("maju-jaya"),
            name: "Maju Jaya",
        })
        .await?;
        let employee = create!(Employee {
            tenant_id: tenant.id,
            employee_number: "EMP-001",
            full_name: "Sari Wijaya",
            user_id: Some(sari.id),
        })
        .await?;
        let mut broken = crate::testing::server();
        broken.set_path(TenantContext::of(tenant_id("sentosa"))?.database());
        crate::testing::psql(&broken, "DROP TABLE hrms.outbox_events;").expect("the script runs");

        let answer = push_event(&app, &platform.event_token("sub-sari", "account-deleted", json!({}))).await;

        assert_ne!(answer.status(), 202, "the platform is to try again");
        assert_eq!(user_by_sub("sub-sari").await?.name, "Akun dihapus");
        assert_eq!(Employee::find(employee.id).await?.expect("stays").user_id, None);

        Ok(())
    })
    .await
}
