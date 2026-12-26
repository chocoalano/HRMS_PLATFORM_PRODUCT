//! Each tenant's HR data is in that tenant's own database. These tests say what keeps it there.

use crate::testing::fixtures as common;
use laravel::config::app::Environment;

use crate::domains::employees::records::Employee;
use crate::domains::employees::{delete_employee, link_account, ports, update_employee};
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::{self, Tenancy, TenancyError, TenantContext};
use crate::testing::SHARED_PASSWORD;
use common::{platform, sign_in, sso_tenant, tenant_id};
use laravel::Application;
use laravel::db;
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;
use sso_sas::testing::FakePlatform;

async fn local_tenant(slug: &str) -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id(slug)),
        create!(Tenant { name: slug, .. }),
    )
    .await
    .unwrap()
}

async fn employee(slug: &str, number: &str, name: &str) -> Employee {
    common::in_tenant(slug, async || {
        create!(Employee {
            tenant_id: local_tenant(slug).await.id,
            employee_number: number,
            full_name: name,
        })
        .await
        .unwrap()
    })
    .await
}

/// A session of its own, working in the tenant named.
async fn work_in(app: &Application, platform: &FakePlatform, sub: &str, slug: &str) -> TestResponse {
    let signed_in = sign_in(app, platform, sub).await;
    app.post("/workspace")
        .with_cookies_from(&signed_in)
        .form([("tenant", tenant_id(slug))])
        .await
        .assert_redirect();

    signed_in
}

async fn may_view_employees(sub: &str, slug: &str) {
    common::in_tenant(slug, async || {
        let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
        crate::shared::auth::access::sync_access(&user, &local_tenant(slug).await, &[], &["employees.view".to_owned()])
            .await
            .unwrap();
    })
    .await
}

/// Changes a tenant's database as its administrator, the way a bad restore or a mistake would.
fn as_administrator(slug: &str, script: &str) {
    let mut url = crate::testing::server();
    url.set_path(TenantContext::of(tenant_id(slug)).unwrap().database());

    crate::testing::psql(&url, script).expect("the script runs");
}

#[laravel::test(app = create)]
async fn the_same_id_in_two_tenants_is_each_tenants_own_record(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let in_maju = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
    let in_sentosa = work_in(&app, &platform, "sub-sari", "sentosa").await;
    may_view_employees("sub-sari", "maju-jaya").await;
    may_view_employees("sub-sari", "sentosa").await;
    let andi = employee("maju-jaya", "E-001", "Andi Maju").await;
    let orang = employee("sentosa", "E-001", "Orang Sentosa").await;
    assert_eq!(andi.id, orang.id);

    app.get(format!("/employees/{}", andi.id))
        .with_cookies_from(&in_maju)
        .await
        .assert_ok()
        .assert_see("Andi Maju")
        .assert_dont_see("Orang Sentosa");
    app.get(format!("/employees/{}", orang.id))
        .with_cookies_from(&in_sentosa)
        .await
        .assert_ok()
        .assert_see("Orang Sentosa")
        .assert_dont_see("Andi Maju");
}

#[laravel::test(app = create)]
async fn requests_for_two_tenants_at_once_never_see_each_others_rows(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let in_maju = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
    let in_sentosa = work_in(&app, &platform, "sub-sari", "sentosa").await;
    may_view_employees("sub-sari", "maju-jaya").await;
    may_view_employees("sub-sari", "sentosa").await;
    employee("maju-jaya", "E-001", "Andi Maju").await;
    employee("sentosa", "S-001", "Orang Sentosa").await;

    for _ in 0..5 {
        let (maju, sentosa, again) = tokio::join!(
            app.get("/employees").with_cookies_from(&in_maju),
            app.get("/employees").with_cookies_from(&in_sentosa),
            app.get("/employees").with_cookies_from(&in_maju),
        );
        for page in [maju, again] {
            page.assert_ok()
                .assert_see("Andi Maju")
                .assert_dont_see("Orang Sentosa");
        }
        sentosa
            .assert_ok()
            .assert_see("Orang Sentosa")
            .assert_dont_see("Andi Maju");
    }
}

#[laravel::test(app = create)]
async fn interleaved_tenant_work_keeps_its_own_tenant(_app: Application) -> laravel::Result<()> {
    employee("maju-jaya", "E-001", "Andi Maju").await;
    employee("sentosa", "S-001", "Orang Sentosa").await;
    let maju = local_tenant("maju-jaya").await;
    let sentosa = local_tenant("sentosa").await;

    let look = |tenant: Tenant, expected: &'static str| async move {
        tenancy::run(&tenant, async || {
            for _ in 0..10 {
                // No filter at all: the database in scope holds one tenant's rows.
                let rows = Employee::query().get().await?;
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].full_name, expected);
                assert_eq!(tenancy::current()?.tenant_id(), tenant.sso_tenant_id);
                tokio::task::yield_now().await;
            }

            Ok(())
        })
        .await
    };

    let (first, second, third, fourth) = tokio::join!(
        look(maju.clone(), "Andi Maju"),
        look(sentosa.clone(), "Orang Sentosa"),
        look(maju.clone(), "Andi Maju"),
        look(sentosa.clone(), "Orang Sentosa"),
    );
    first?;
    second?;
    third?;
    fourth
}

#[laravel::test(app = create)]
async fn without_a_tenant_in_scope_there_is_no_tenant_data(_app: Application) {
    let sentosa = local_tenant("sentosa").await;
    assert!(matches!(tenancy::current(), Err(TenancyError::NoContext)));

    // Work that fails leaves no tenant behind either.
    let failed: laravel::Result<()> = tenancy::run(&sentosa, async || Err(laravel::abort_with(418, "gagal"))).await;
    assert!(failed.is_err());
    assert!(matches!(tenancy::current(), Err(TenancyError::NoContext)));

    // Last: on PostgreSQL a failed statement ends the test's transaction on that connection.
    let error = Employee::query().count().await.unwrap_err();
    assert!(format!("{error:?}").contains("employees"), "{error:?}");
}

#[laravel::test(app = create)]
async fn work_that_is_cancelled_leaves_no_tenant_behind(_app: Application) {
    let maju = local_tenant("maju-jaya").await;
    let before = current_database().await;

    let cancelled = tokio::time::timeout(
        std::time::Duration::from_millis(200),
        tenancy::run(&maju, async || {
            std::future::pending::<()>().await;
            Ok(())
        }),
    )
    .await;

    assert!(cancelled.is_err());
    assert!(matches!(tenancy::current(), Err(TenancyError::NoContext)));
    assert_eq!(current_database().await, before);
}

#[laravel::test(app = one_pool_at_a_time)]
async fn an_evicted_or_reopened_pool_still_reaches_only_its_own_tenant(_app: Application) -> laravel::Result<()> {
    let maju = local_tenant("maju-jaya").await;
    let sentosa = local_tenant("sentosa").await;

    // With room for one pool, each switch drops the other tenant's and opens this one anew.
    for _ in 0..3 {
        for tenant in [&maju, &sentosa] {
            let expected = TenantContext::of(&tenant.sso_tenant_id)?;
            tenancy::run(tenant, async || {
                assert_eq!(current_database().await, expected.database());
                Ok(())
            })
            .await?;
        }
    }

    // A pool that reconnects checks the identity again, as after a restore.
    let lease = tenancy::connection(&TenantContext::of(&sentosa.sso_tenant_id)?)?;
    as_administrator(
        "sentosa",
        "UPDATE tenancy.tenant_identity SET tenant_id = gen_random_uuid();",
    );
    laravel::db::manager().purge(lease.name());

    assert!(tenancy::run(&sentosa, async || Ok(())).await.is_err());

    Ok(())
}

#[laravel::test(app = one_pool_at_a_time)]
async fn a_pool_that_work_is_using_is_not_evicted(_app: Application) -> laravel::Result<()> {
    let maju = local_tenant("maju-jaya").await;
    let sentosa = local_tenant("sentosa").await;
    let pool = |tenant: &Tenant| {
        let context = TenantContext::of(&tenant.sso_tenant_id).unwrap();
        format!("tenant:{}", context.database())
    };
    let open = |name: &str| {
        laravel::db::manager()
            .connection_names()
            .iter()
            .any(|open| open == name)
    };

    // Another tenant arrives while this one's work is halfway, with room for one pool only.
    tenancy::run(&maju, async || {
        tenancy::run(&sentosa, async || Ok(())).await?;
        let context = TenantContext::of(&maju.sso_tenant_id)?;
        assert_eq!(current_database().await, context.database());
        Ok(())
    })
    .await?;

    // Once nothing uses it, it makes room like any other.
    tenancy::run(&sentosa, async || Ok(())).await?;
    assert!(!open(&pool(&maju)));
    assert!(open(&pool(&sentosa)));

    // Work that is dropped halfway lets go of its pool too.
    let cancelled = tokio::time::timeout(
        std::time::Duration::from_millis(200),
        tenancy::run(&maju, async || {
            std::future::pending::<()>().await;
            Ok(())
        }),
    )
    .await;
    assert!(cancelled.is_err());
    tenancy::run(&sentosa, async || Ok(())).await?;
    assert!(!open(&pool(&maju)));

    Ok(())
}

/// A row carrying another tenant's id stands for what a bad restore or import could leave behind.
/// No write may reach it, whatever the caller believes about it.
#[laravel::test(app = create)]
async fn no_write_reaches_a_row_of_another_tenant_id(_app: Application) -> laravel::Result<()> {
    let maju = local_tenant("maju-jaya").await;
    let user = create!(User {
        sub: "sub-dewi",
        name: "Dewi",
        email: "dewi@example.test",
    })
    .await?;

    common::in_tenant("maju-jaya", async || {
        let mut row = create!(Employee {
            tenant_id: maju.id + 1000,
            employee_number: "X-1",
            full_name: "Milik Tenant Lain",
        })
        .await?;
        // What a caller holds when it takes the row for this tenant's.
        let claimed = |row: &Employee| {
            let mut employee: crate::domains::employees::Employee = row.clone().into();
            employee.tenant_id = maju.id;
            employee
        };
        let stored = async |id: u64| Employee::find_or_fail(id).await;
        let mut touched = Vec::new();

        tenancy::run(&maju, async || {
            let (ports, scope) = (ports(), TenantScope::of(&maju));
            if link_account::link(&ports, scope, &mut claimed(&row), user.id).await? {
                touched.push("attach");
            }
            update!(row { user_id: Some(user.id) }).await?;
            link_account::unlink(&ports, scope, &mut claimed(&row)).await?;
            if stored(row.id).await?.user_id != Some(user.id) {
                touched.push("detach");
            }
            update!(row { user_id: Some(user.id) }).await?;
            link_account::release(&ports, &maju, user.id).await?;
            if stored(row.id).await?.user_id != Some(user.id) {
                touched.push("release");
            }

            let mut unlinked = claimed(&row);
            unlinked.user_id = None;
            let contact = Some("0800".to_owned());
            let _ = update_employee::contact(&ports, &maju, &user, unlinked.clone(), contact, None).await;
            if stored(row.id).await?.phone.is_some() {
                touched.push("save");
            }
            let _ = delete_employee::run(&ports, &maju, &user, unlinked, "Uji".to_owned()).await;
            if stored(row.id).await?.deleted_at.is_some() {
                touched.push("delete");
            }
            Ok(())
        })
        .await?;

        assert_eq!(touched, Vec::<&str>::new());
        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn a_spawned_task_does_not_inherit_the_tenant(_app: Application) -> laravel::Result<()> {
    let maju = local_tenant("maju-jaya").await;

    tenancy::run(&maju, async || {
        let spawned = tokio::spawn(async { tenancy::current() }).await.expect("the task ends");
        assert!(matches!(spawned, Err(TenancyError::NoContext)));

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn a_tenant_is_named_only_by_the_platforms_uuid(_app: Application) {
    for not_an_id in [
        "",
        "maju-jaya",
        "../postgres",
        "6f1c2a52-8d0e-4c1b-9a57-3e0d1b7a4c1'",
        "postgres",
    ] {
        assert!(matches!(
            TenantContext::of(not_an_id),
            Err(TenancyError::InvalidTenant(_))
        ));
    }

    let maju = TenantContext::of(tenant_id("maju-jaya")).unwrap();
    assert_eq!(maju, TenantContext::of(&tenant_id("maju-jaya").to_uppercase()).unwrap());
    let sentosa = TenantContext::of(tenant_id("sentosa")).unwrap();
    assert_ne!(maju.database(), sentosa.database());
    assert_ne!(maju.role(), sentosa.role());
    assert!(maju.database().len() <= 63 && maju.role().len() <= 63);
}

#[laravel::test(app = create)]
async fn a_database_that_is_not_the_tenants_is_refused(app: Application) {
    // Before anything connects: one database claims another tenant, one lost its marker.
    as_administrator(
        "sentosa",
        "UPDATE tenancy.tenant_identity SET tenant_id = gen_random_uuid();",
    );
    as_administrator("kencana", "DELETE FROM tenancy.tenant_identity;");

    for slug in ["sentosa", "kencana"] {
        let tenant = local_tenant(slug).await;
        let mut ran = false;
        let refused = tenancy::run(&tenant, async || {
            ran = true;
            Ok(())
        })
        .await;
        assert!(refused.is_err(), "{slug}");
        assert!(!ran, "{slug}");
    }

    let platform = platform();
    let _fake = platform.serve();
    let signed_in = work_in(&app, &platform, "sub-sari", "sentosa").await;
    let page = app.get("/employees").with_cookies_from(&signed_in).await;
    page.assert_status(503)
        .assert_dont_see(SHARED_PASSWORD)
        .assert_dont_see("tenant identity");

    // Another tenant is not affected, and nothing fell back to it meanwhile.
    app.post("/workspace")
        .with_cookies_from(&signed_in)
        .form([("tenant", tenant_id("maju-jaya"))])
        .await
        .assert_redirect();
    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();
}

/// Debug mode shows its own page for a server error, so this one runs as production does.
fn without_debug() -> Application {
    common::configure(&FakePlatform::new())
        .with_envs([("APP_DEBUG", "false")])
        .create()
}

#[laravel::test(app = without_debug)]
async fn the_503_page_of_a_tenant_that_is_not_ready_has_a_way_out(app: Application) {
    as_administrator("kencana", "DELETE FROM tenancy.tenant_identity;");
    let platform = platform();
    platform.grant("sub-sari", vec![sso_tenant("kencana", "user")]);
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-sari").await;

    // Who is signed in but no organisation: how the error page knows to offer choosing another
    // one, on a page that needs no tenant database.
    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_status(503)
        .assert_inertia()
        .component("Error")
        .scope("auth", |auth| {
            auth.has("user.email").equals("tenant", json!(null)).etc()
        });
    app.get("/workspaces").with_cookies_from(&signed_in).await.assert_ok();
}

#[laravel::test(app = create)]
async fn a_tenant_without_a_database_is_refused(_app: Application) {
    let unknown = create!(Tenant {
        sso_tenant_id: "3b1f0c9e-6a2d-4f5b-8c7e-1d2a3b4c5d6e",
        name: "Belum disiapkan",
    })
    .await
    .unwrap();

    let mut ran = false;
    let refused = tenancy::run(&unknown, async || {
        ran = true;
        Ok(())
    })
    .await;

    assert!(refused.is_err());
    assert!(!ran);
}

#[laravel::test(app = create)]
async fn the_shared_password_is_not_in_the_settings_dump(_app: Application) {
    let dump = format!("{:?}", laravel::config().section::<Tenancy>());

    assert!(!dump.contains(SHARED_PASSWORD), "{dump}");
}

#[laravel::test(app = create)]
async fn a_weak_or_unsafe_shared_password_stops_the_application(_app: Application) {
    for value in [
        "short-password",
        "has spaces and is long enough to pass",
        "p@ss/word?sslmode=disable&x=1",
    ] {
        let application = crate::testing::configure()
            .with_env("TENANCY_SHARED_PASSWORD", value)
            .create();
        let refused = application.boot().await;

        let error = format!("{:?}", refused.expect_err("the application must not start"));
        assert!(error.contains("TENANCY_SHARED_PASSWORD"), "{error}");
        assert!(!error.contains(value), "the value is not repeated");
    }
}

async fn current_database() -> String {
    let name: Option<String> = laravel::db::query!("SELECT current_database()::text")
        .scalar()
        .await
        .unwrap();

    name.expect("PostgreSQL names the database")
}

fn create() -> Application {
    common::create()
}

fn one_pool_at_a_time() -> Application {
    common::configure(&FakePlatform::new())
        .with_env("TENANCY_POOL_LIMIT", "1")
        .create()
}

#[laravel::test(app = create)]
async fn every_tenant_migration_file_ran_and_the_application_cannot_rewrite_the_record(_app: Application) {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("database/tenant");
    let mut files: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();

    common::in_tenant("maju-jaya", async || {
        let recorded: Vec<String> = db::query!("SELECT migration FROM migrations ORDER BY migration")
            .select()
            .await
            .unwrap()
            .into_iter()
            .map(|row| format!("{}.rs", row.try_get::<String>("migration").unwrap()))
            .collect();
        assert_eq!(recorded, files);

        let deleted = db::query!("DELETE FROM migrations").statement().await;
        assert!(deleted.is_err(), "the runtime role only reads the record");
    })
    .await;
}

/// A tenant the platform has not migrated yet is not ready: it must not fail half way through a write.
#[laravel::test(app = create)]
async fn a_database_behind_the_latest_migration_is_not_ready(app: Application) {
    as_administrator("sentosa", "DROP TABLE hrms.outbox_events;");
    as_administrator("kencana", "ALTER TABLE hrms.audit_events DROP COLUMN after_hash;");
    as_administrator("maju-jaya", "DROP TABLE IF EXISTS hrms.employee_identities;");
    let platform = platform();
    platform.grant(
        "sub-sari",
        vec![
            sso_tenant("sentosa", "user"),
            sso_tenant("kencana", "user"),
            sso_tenant("maju-jaya", "user"),
        ],
    );
    let _fake = platform.serve();

    for slug in ["sentosa", "kencana", "maju-jaya"] {
        let signed_in = work_in(&app, &platform, "sub-sari", slug).await;

        app.get("/dashboard")
            .with_cookies_from(&signed_in)
            .await
            .assert_status(503);
    }
}

#[laravel::test(app = create)]
async fn a_database_missing_the_newest_migration_is_not_ready(app: Application) {
    as_administrator(
        "maju-jaya",
        "DELETE FROM hrms.migrations WHERE migration = (SELECT max(migration) FROM hrms.migrations);",
    );
    let platform = platform();
    platform.grant("sub-sari", vec![sso_tenant("maju-jaya", "user")]);
    let _fake = platform.serve();

    let signed_in = work_in(&app, &platform, "sub-sari", "maju-jaya").await;

    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_status(503);
}

#[test]
fn readiness_asks_for_the_newest_migration() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("database/tenant");
    let newest = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .max()
        .unwrap();

    assert_eq!(newest, format!("{}.rs", tenancy::NEWEST_MIGRATION));
}

fn reached_over(sslmode: &str) -> Tenancy {
    Tenancy {
        shared_password: SHARED_PASSWORD.to_owned(),
        host: "db.internal".to_owned(),
        port: 5432,
        sslmode: sslmode.to_owned(),
        prefix: "esas".to_owned(),
        pool_max: 3,
        pool_idle_timeout: 60,
        pool_limit: 50,
        acquire_timeout: 10,
        connection_budget: 60,
    }
}

#[test]
fn what_the_database_said_tells_a_busy_server_from_a_database_that_is_not_ready() {
    let busy = [
        "couldn't acquire a connection to database `tenant:x`: PoolTimedOut",
        "error returned from database: sorry, too many clients already",
        "remaining connection slots are reserved for roles with the SUPERUSER attribute",
    ];
    for said in busy {
        assert_eq!(tenancy::Failure::of(said), tenancy::Failure::Busy, "{said}");
    }

    assert_eq!(
        tenancy::Failure::of("error returned from database: tenant schema is not ready"),
        tenancy::Failure::NotReady
    );
    assert_eq!(
        tenancy::Failure::of("connection refused (os error 61)"),
        tenancy::Failure::NotReady
    );
    // Being another tenant's outranks a busy word in the same message.
    assert_eq!(
        tenancy::Failure::of("tenant identity mismatch; PoolTimedOut"),
        tenancy::Failure::Mismatch
    );
}

#[test]
fn the_pools_kept_never_hold_more_connections_than_the_budget() {
    let kept = |pool_max, pool_limit, connection_budget| {
        Tenancy {
            pool_max,
            pool_limit,
            connection_budget,
            ..reached_over("verify-full")
        }
        .pools_kept()
    };

    assert_eq!(kept(3, 50, 60), 20, "the budget caps the limit");
    assert_eq!(kept(3, 5, 60), 5, "a smaller limit stays");
    assert_eq!(kept(3, 50, 3), 1, "one pool is always kept");
    assert!(kept(4, 50, 100) * 4 <= 100);
}

#[test]
fn pool_settings_that_leave_no_tenant_able_to_work_are_refused() {
    let with = |change: fn(&mut Tenancy)| {
        let mut settings = reached_over("verify-full");
        change(&mut settings);
        settings.check()
    };

    assert!(with(|_| {}).is_ok());
    for refused in [
        with(|settings| settings.pool_max = 0),
        with(|settings| settings.pool_limit = 0),
        with(|settings| settings.acquire_timeout = 0),
        with(|settings| settings.acquire_timeout = 121),
        with(|settings| settings.connection_budget = 2),
    ] {
        assert!(matches!(refused, Err(TenancyError::BadPools { .. })), "{refused:?}");
    }
}

#[test]
fn a_production_deployment_must_verify_the_database_certificate() {
    for weak in ["disable", "allow", "prefer", "require", "verify-ca"] {
        assert!(matches!(
            reached_over(weak).check_for(&Environment::Production),
            Err(TenancyError::WeakTransport(_))
        ));
        assert!(reached_over(weak).check_for(&Environment::Local).is_ok(), "{weak}");
    }

    assert!(reached_over("verify-full").check_for(&Environment::Production).is_ok());
}

/// Without `testing::configure`, which empties the database and so refuses to run as production.
fn a_production_app_over_an_unverified_connection() -> Application {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs(FakePlatform::new().env())
        .with_envs([
            ("APP_ENV", "production"),
            ("APP_KEY", "base64:MDEyMzQ1Njc4OTAxMjM0NTY3ODkwMTIzNDU2Nzg5MDE="),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("TENANCY_DB_SSLMODE", "require"),
        ])
        .with_env("TENANCY_SHARED_PASSWORD", SHARED_PASSWORD)
        .with_env("DATABASE_URL", crate::testing::server().to_string())
        .create()
}

#[tokio::test]
async fn the_application_does_not_start_like_that() {
    let app = a_production_app_over_an_unverified_connection();

    let error = app.boot().await.expect_err("it must not boot");

    assert!(format!("{error:#}").contains("verify-full"), "{error:#}");
}
