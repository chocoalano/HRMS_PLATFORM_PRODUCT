use crate::testing::fixtures as common;

/// The one that adds the analytics and audit permissions.
#[allow(clippy::duplicate_mod)]
#[path = "../../../../database/tenant/2026_12_18_130100_grant_analytics_and_audit_permissions.rs"]
mod grant_analytics_and_audit_permissions;
/// The one that adds recruitment permissions.
#[allow(clippy::duplicate_mod)]
#[path = "../../../../database/tenant/2026_12_16_140100_grant_ats_permissions.rs"]
mod grant_ats_permissions;
/// The one that adds the learning permission.
#[allow(clippy::duplicate_mod)]
#[path = "../../../../database/tenant/2026_12_17_240100_grant_lms_permission.rs"]
mod grant_lms_permission;
/// The migration that tops up roles made before attendance, leave, overtime and payroll.
// Also in the harness's `migrations!`, which gives no way to run one migration by itself.
#[allow(clippy::duplicate_mod)]
#[path = "../../../../database/tenant/2026_12_14_280000_grant_new_permissions_to_default_roles.rs"]
mod grant_new_permissions;
/// The one that adds the performance permission.
#[allow(clippy::duplicate_mod)]
#[path = "../../../../database/tenant/2026_12_17_200100_grant_performance_permission.rs"]
mod grant_performance_permission;
/// The one that adds reimbursement and cash advance permissions.
#[allow(clippy::duplicate_mod)]
#[path = "../../../../database/tenant/2026_12_15_990200_grant_task_007_permissions.rs"]
mod grant_task_007_permissions;

use crate::shared::audit;
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission, role};
use crate::shared::tenancy::Tenant;
use crate::shared::tenancy::workspace::Workspace;
use common::{create, platform, sign_in, tenant_id};
use laravel::model::{Model, create};
use laravel::testing::prelude::*;
use serde_json::json;
use spatie_permission::{PermissionConfig, Registrar, Subject, TeamRole};
use sso_sas::testing::FakePlatform;

async fn tenant(sso_tenant_id: &str) -> laravel::Result<Tenant> {
    create!(Tenant {
        sso_tenant_id: sso_tenant_id,
        name: "PT Maju Jaya",
    })
    .await
}

async fn user(sub: &str) -> laravel::Result<User> {
    create!(User {
        sub: sub,
        name: "Sari",
        email: format!("{sub}@example.test"),
    })
    .await
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// What a default role of a tenant holds, by name.
async fn holds(tenant: &Tenant, role: &str) -> laravel::Result<Vec<String>> {
    let registrar = laravel::resolve::<Registrar<TeamRole>>().await?;
    let role = registrar.find_role(role, "web", Some(&tenant.id.to_string())).await?;
    let mut held: Vec<String> = registrar
        .role(&role)
        .await?
        .permissions()
        .await?
        .into_iter()
        .map(|permission| permission.name)
        .collect();
    held.sort();

    Ok(held)
}

async fn role_count(tenant: &Tenant) -> laravel::Result<u64> {
    TeamRole::query()
        .filter(TeamRole::team_id.eq(tenant.id as i64))
        .count()
        .await
}

async fn person(sub: &str) -> laravel::Result<User> {
    User::query().filter(User::sub.eq(sub)).first_or_fail().await
}

async fn local_tenant(slug: &str) -> laravel::Result<Tenant> {
    Tenant::query()
        .filter(Tenant::sso_tenant_id.eq(tenant_id(slug)))
        .first_or_fail()
        .await
}

#[laravel::test(app = create)]
async fn default_roles_hold_the_documented_permissions(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant(tenant_id("maju-jaya")).await?;
        access::ensure_tenant(&tenant).await?;

        assert_eq!(holds(&tenant, "employee").await?, ["self.update", "self.view"]);
        assert_eq!(
            holds(&tenant, "hr_officer").await?,
            [
                "analytics.view",
                "announcements.manage",
                "ats.recruit",
                "ats.request",
                "attendance.manage",
                "attendance.view",
                "employees.create",
                "employees.export",
                "employees.import",
                "employees.update",
                "employees.view",
                "leave.manage",
                "notifications.manage",
                "overtime.manage",
                "reimbursement.manage",
            ]
        );
        assert_eq!(
            holds(&tenant, "hr_manager").await?,
            [
                "analytics.export",
                "analytics.manage",
                "analytics.view",
                "announcements.manage",
                "ats.manage",
                "ats.recruit",
                "ats.request",
                "attendance.approve",
                "attendance.manage",
                "attendance.view",
                "cash_advance.manage",
                "employees.create",
                "employees.delete",
                "employees.export",
                "employees.import",
                "employees.update",
                "employees.view",
                "leave.manage",
                "lms.manage",
                "notifications.manage",
                "overtime.manage",
                "payroll.manage",
                "performance.manage",
                "reimbursement.manage",
                "statutory.manage",
            ]
        );
        assert_eq!(role_count(&tenant).await?, 3);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn no_default_role_holds_permissions_manage(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant(tenant_id("maju-jaya")).await?;
        access::ensure_tenant(&tenant).await?;

        for name in role::ALL {
            assert!(
                !holds(&tenant, name)
                    .await?
                    .contains(&permission::PERMISSIONS_MANAGE.to_owned())
            );
        }

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn permissions_in_one_tenant_do_not_apply_in_another(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let first = tenant(tenant_id("maju-jaya")).await?;
        let second = tenant(tenant_id("sentosa")).await?;
        let person = user("sub-1").await?;

        access::sync_access(&person, &first, &names(&["hr_officer"]), &[]).await?;

        assert!(access::can(&person, &first, permission::EMPLOYEES_VIEW).await?);
        assert!(!access::can(&person, &second, permission::EMPLOYEES_VIEW).await?);
        assert_eq!(access::roles(&person, &first).await?, ["hr_officer"]);
        assert!(access::roles(&person, &second).await?.is_empty());

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn a_direct_grant_in_one_tenant_does_not_apply_in_another(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let first = tenant(tenant_id("maju-jaya")).await?;
        let second = tenant(tenant_id("sentosa")).await?;
        let person = user("sub-1").await?;

        access::sync_access(&person, &first, &[], &names(&["employees.export"])).await?;

        assert!(access::can(&person, &first, permission::EMPLOYEES_EXPORT).await?);
        assert!(!access::can(&person, &second, permission::EMPLOYEES_EXPORT).await?);
        assert_eq!(access::direct_permissions(&person, &first).await?, ["employees.export"]);
        assert!(access::direct_permissions(&person, &second).await?.is_empty());

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn a_platform_admin_gets_permissions_manage_and_inviting_only(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant(tenant_id("maju-jaya")).await?;
        let admin = Workspace {
            user: user("sub-1").await?,
            tenant,
            is_admin: true,
            console: true,
            restricted: false,
        };

        assert!(admin.can(permission::PERMISSIONS_MANAGE).await?);
        assert!(admin.can(permission::EMPLOYEES_INVITE).await?);
        for other in permission::ALL
            .into_iter()
            .filter(|name| ![permission::PERMISSIONS_MANAGE, permission::EMPLOYEES_INVITE].contains(name))
        {
            assert!(!admin.can(other).await?, "{other} must be granted explicitly");
        }
        admin.authorize(permission::PERMISSIONS_MANAGE).await?;
        assert!(admin.authorize(permission::EMPLOYEES_VIEW).await.is_err());

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn permissions_manage_is_not_given_to_someone_who_is_not_an_admin(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant(tenant_id("maju-jaya")).await?;
        let member = Workspace {
            user: user("sub-1").await?,
            tenant,
            is_admin: false,
            console: true,
            restricted: false,
        };
        access::sync_access(&member.user, &member.tenant, &names(&["hr_manager"]), &[]).await?;

        assert!(!member.can(permission::PERMISSIONS_MANAGE).await?);
        assert!(member.can(permission::EMPLOYEES_DELETE).await?);

        member.authorize(permission::EMPLOYEES_DELETE).await?;

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn permissions_manage_can_be_granted_directly(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant(tenant_id("maju-jaya")).await?;
        let member = Workspace {
            user: user("sub-1").await?,
            tenant,
            is_admin: false,
            console: true,
            restricted: false,
        };
        access::sync_access(&member.user, &member.tenant, &[], &names(&["permissions.manage"])).await?;

        assert!(member.can(permission::PERMISSIONS_MANAGE).await?);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn first_visit_gives_the_employee_role_once(app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let platform = platform();
        let _fake = platform.serve();

        let signed_in = sign_in(&app, &platform, "sub-budi").await;
        for _ in 0..2 {
            app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();
        }

        let (budi, tenant) = (person("sub-budi").await?, local_tenant("maju-jaya").await?);
        assert_eq!(access::roles(&budi, &tenant).await?, ["employee"]);
        assert!(access::can(&budi, &tenant, permission::SELF_VIEW).await?);
        assert!(!access::can(&budi, &tenant, permission::EMPLOYEES_VIEW).await?);
        assert_eq!(role_count(&tenant).await?, 3);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn removing_every_role_is_not_undone_by_the_next_visit(app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let platform = platform();
        let _fake = platform.serve();

        let signed_in = sign_in(&app, &platform, "sub-budi").await;
        app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();

        let (budi, tenant) = (person("sub-budi").await?, local_tenant("maju-jaya").await?);
        access::sync_access(&budi, &tenant, &[], &[]).await?;
        assert!(access::roles(&budi, &tenant).await?.is_empty());

        app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();
        app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();

        assert!(access::roles(&budi, &tenant).await?.is_empty());
        assert!(!access::can(&budi, &tenant, permission::SELF_VIEW).await?);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn the_employee_role_is_given_in_each_tenant_on_its_own_first_visit(app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let platform = platform();
        let _fake = platform.serve();

        let signed_in = sign_in(&app, &platform, "sub-sari").await;
        app.post("/workspace")
            .with_cookies_from(&signed_in)
            .form([("tenant", tenant_id("maju-jaya"))])
            .await;
        app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();

        let sari = person("sub-sari").await?;
        let first = local_tenant("maju-jaya").await?;
        assert_eq!(
            common::in_tenant("maju-jaya", async || access::roles(&sari, &first).await).await?,
            ["employee"]
        );

        app.post("/workspace")
            .with_cookies_from(&signed_in)
            .form([("tenant", tenant_id("sentosa"))])
            .await;
        app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();

        let second = local_tenant("sentosa").await?;
        assert_eq!(
            common::in_tenant("sentosa", async || access::roles(&sari, &second).await).await?,
            ["employee"]
        );
        assert_eq!(
            common::in_tenant("maju-jaya", async || access::roles(&sari, &first).await).await?,
            ["employee"]
        );

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn two_first_requests_at_once_give_one_role_and_seed_once(app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let platform = platform();
        let _fake = platform.serve();

        let signed_in = sign_in(&app, &platform, "sub-budi").await;
        let (one, two) = tokio::join!(
            app.get("/dashboard").with_cookies_from(&signed_in),
            app.get("/dashboard").with_cookies_from(&signed_in),
        );
        one.assert_ok();
        two.assert_ok();

        let (budi, tenant) = (person("sub-budi").await?, local_tenant("maju-jaya").await?);
        assert_eq!(access::roles(&budi, &tenant).await?, ["employee"]);
        assert_eq!(role_count(&tenant).await?, 3);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn ensure_tenant_is_idempotent(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant(tenant_id("maju-jaya")).await?;
        let other = self::tenant(tenant_id("sentosa")).await?;

        access::ensure_tenant(&tenant).await?;
        access::ensure_tenant(&tenant).await?;
        let (a, b, c) = tokio::join!(
            access::ensure_tenant(&other),
            access::ensure_tenant(&other),
            access::ensure_tenant(&other),
        );
        a?;
        b?;
        c?;

        assert_eq!(role_count(&tenant).await?, 3);
        assert_eq!(role_count(&other).await?, 3);
        assert_eq!(holds(&tenant, "hr_manager").await?.len(), 25);
        assert_eq!(holds(&other, "hr_manager").await?.len(), 25);

        let permissions = spatie_permission::Permission::query().count().await?;
        assert_eq!(permissions, 38);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn unknown_names_are_ignored_by_sync_access(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant(tenant_id("maju-jaya")).await?;
        let person = user("sub-1").await?;

        access::sync_access(
            &person,
            &tenant,
            &names(&["hr_officer", "superuser"]),
            &names(&["employees.export", "employees.fly", ""]),
        )
        .await?;

        assert_eq!(access::roles(&person, &tenant).await?, ["hr_officer"]);
        assert_eq!(
            access::direct_permissions(&person, &tenant).await?,
            ["employees.export"]
        );
        assert!(!access::can(&person, &tenant, "employees.fly").await?);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn sync_access_replaces_what_the_tenant_held_and_nothing_elsewhere(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let first = tenant(tenant_id("maju-jaya")).await?;
        let second = tenant(tenant_id("sentosa")).await?;
        let person = user("sub-1").await?;
        let other = user("sub-2").await?;

        access::sync_access(
            &person,
            &first,
            &names(&["hr_manager"]),
            &names(&["permissions.manage"]),
        )
        .await?;
        access::sync_access(&person, &second, &names(&["hr_officer"]), &names(&["self.view"])).await?;
        access::sync_access(&other, &first, &names(&["employee"]), &[]).await?;

        access::sync_access(&person, &first, &names(&["employee"]), &[]).await?;

        assert_eq!(access::roles(&person, &first).await?, ["employee"]);
        assert!(access::direct_permissions(&person, &first).await?.is_empty());
        assert_eq!(access::roles(&person, &second).await?, ["hr_officer"]);
        assert_eq!(access::direct_permissions(&person, &second).await?, ["self.view"]);
        assert_eq!(access::roles(&other, &first).await?, ["employee"]);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn a_user_without_roles_holds_nothing(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant(tenant_id("maju-jaya")).await?;
        let person = user("sub-1").await?;
        access::ensure_tenant(&tenant).await?;

        assert!(access::roles(&person, &tenant).await?.is_empty());
        for name in permission::ALL {
            assert!(!access::can(&person, &tenant, name).await?);
        }
        assert!(!access::can(&person, &tenant, "not.a.permission").await?);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn audit_record_is_scoped_to_the_tenant(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let first = tenant(tenant_id("maju-jaya")).await?;
        let second = tenant(tenant_id("sentosa")).await?;
        let actor = user("sub-1").await?;

        audit::record(
            &first,
            Some(&actor),
            "access.changed",
            "user:7",
            json!({ "roles": ["hr_officer"] }),
        )
        .await?;
        audit::record(&second, None, "employees.imported", "import:1", json!({})).await?;

        let in_first = AuditEvent::query()
            .filter(AuditEvent::tenant_id.eq(first.id))
            .get()
            .await?;
        assert_eq!(in_first.len(), 1);
        assert_eq!(in_first[0].action, "access.changed");
        assert_eq!(in_first[0].actor_user_id, Some(actor.id));
        assert_eq!(in_first[0].subject.as_deref(), Some("user:7"));
        assert_eq!(in_first[0].meta.0, json!({ "roles": ["hr_officer"] }));

        let in_second = AuditEvent::query()
            .filter(AuditEvent::tenant_id.eq(second.id))
            .get()
            .await?;
        assert_eq!(in_second.len(), 1);
        assert_eq!(in_second[0].actor_user_id, None);
        assert_eq!(in_second[0].action, "employees.imported");

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn ensure_tenant_completes_the_permissions_a_role_already_partly_holds(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant(tenant_id("maju-jaya")).await?;
        access::ensure_tenant(&tenant).await?;

        // What a request that got there first, or a crashed one, leaves behind.
        let registrar = laravel::resolve::<Registrar<TeamRole>>().await?;
        let team = tenant.id.to_string();
        let manager = registrar.find_role("hr_manager", "web", Some(&team)).await?;
        let officer = registrar.find_role("hr_officer", "web", Some(&team)).await?;
        registrar
            .role(&manager)
            .await?
            .sync_permissions(["employees.view", "employees.create"])
            .await?;
        registrar
            .role(&officer)
            .await?
            .sync_permissions(Vec::<String>::new())
            .await?;

        access::ensure_tenant(&tenant).await?;

        assert_eq!(holds(&tenant, "hr_manager").await?.len(), 25);
        assert_eq!(holds(&tenant, "hr_officer").await?.len(), 15);
        assert_eq!(holds(&tenant, "employee").await?, ["self.update", "self.view"]);
        assert_eq!(role_count(&tenant).await?, 3);

        Ok(())
    })
    .await
}

/// The lost race itself cannot be staged on SQLite, which runs one writer at a time. What decides
/// the outcome is how a unique violation is met, so that is driven here with a real one.
#[laravel::test(app = create)]
async fn a_lost_race_is_retried_once_and_only_once(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let id = tenant_id("maju-jaya");
        tenant(id).await?;

        let mut attempts = 0;
        let settled = access::once_more_on_race(|| {
            attempts += 1;
            let first = attempts == 1;
            async move { if first { tenant(id).await.map(|_| ()) } else { Ok(()) } }
        })
        .await;
        assert!(settled.is_ok());
        assert_eq!(attempts, 2);

        let mut attempts = 0;
        let failed = access::once_more_on_race(|| {
            attempts += 1;
            async { tenant(id).await.map(|_| ()) }
        })
        .await;
        assert!(failed.is_err());
        assert_eq!(attempts, 2);

        let mut attempts = 0;
        let other = access::once_more_on_race(|| {
            attempts += 1;
            async { Err::<(), _>(laravel::Error::msg("not a race")) }
        })
        .await;
        assert!(other.is_err());
        assert_eq!(attempts, 1);

        Ok(())
    })
    .await
}

/// The application as a deployment that sets `PERMISSION_WILDCARD=true` would start it.
fn create_with_wildcards_asked_for() -> Application {
    common::configure(&FakePlatform::new())
        .with_env("PERMISSION_WILDCARD", "true")
        .create()
}

#[laravel::test(app = create_with_wildcards_asked_for)]
async fn wildcard_permissions_stay_off_whatever_the_environment_says(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        assert!(
            !laravel::config()
                .section::<PermissionConfig>()
                .enable_wildcard_permission
        );

        // A grant named `employees`, written past HRMS (another application sharing the tables), would
        // cover every `employees.*` permission if names were read as wildcards. It covers nothing.
        let maju = tenant(tenant_id("maju-jaya")).await?;
        access::ensure_tenant(&maju).await?;
        let person = user("sub-1").await?;
        let registrar = laravel::resolve::<Registrar<TeamRole>>().await?;
        registrar.find_or_create_permission("employees", "web").await?;
        registrar
            .user(Subject::new(User::META.morph, person.id, "web").for_team(maju.id))?
            .give_permission_to("employees")
            .await?;

        assert!(!access::can(&person, &maju, permission::EMPLOYEES_VIEW).await?);
        assert!(!access::can(&person, &maju, permission::EMPLOYEES_DELETE).await?);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn roles_made_earlier_are_given_the_newer_permissions_by_migration(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant(tenant_id("maju-jaya")).await?;
        access::ensure_tenant(&tenant).await?;
        let officer = holds(&tenant, "hr_officer").await?;
        let manager = holds(&tenant, "hr_manager").await?;
        // As a tenant set up before these permissions existed has them.
        laravel::db::query!("DELETE FROM permissions WHERE name ~ '^(attendance|leave|overtime|payroll)[.]'")
            .statement()
            .await?;
        // `announcements.manage`, `notifications.manage`, `statutory.manage`, `performance.manage`,
        // `lms.manage`, the three `ats.*` and the three `analytics.*` stay: later migrations grant them.
        assert_eq!(holds(&tenant, "hr_manager").await?.len(), 19);

        // Twice, for a migration must not mind what is already there.
        let mut tx = laravel::db::begin().await?;
        grant_new_permissions::migrate(&mut tx).await?;
        grant_new_permissions::migrate(&mut tx).await?;
        tx.commit().await?;

        assert_eq!(holds(&tenant, "hr_officer").await?, officer);
        assert_eq!(holds(&tenant, "hr_manager").await?, manager);
        assert_eq!(holds(&tenant, "employee").await?, ["self.update", "self.view"]);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn the_migration_adds_nothing_to_a_tenant_without_roles(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let mut tx = laravel::db::begin().await?;
        grant_new_permissions::migrate(&mut tx).await?;
        tx.commit().await?;

        assert_eq!(spatie_permission::Permission::query().count().await?, 0);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn roles_made_earlier_are_given_reimbursement_and_cash_advance_by_migration(
    _app: Application,
) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant(tenant_id("maju-jaya")).await?;
        access::ensure_tenant(&tenant).await?;
        let officer = holds(&tenant, "hr_officer").await?;
        let manager = holds(&tenant, "hr_manager").await?;
        laravel::db::query!("DELETE FROM permissions WHERE name IN ('reimbursement.manage', 'cash_advance.manage')")
            .statement()
            .await?;
        assert_eq!(holds(&tenant, "hr_officer").await?.len(), officer.len() - 1);

        let mut tx = laravel::db::begin().await?;
        grant_task_007_permissions::migrate(&mut tx).await?;
        grant_task_007_permissions::migrate(&mut tx).await?;
        tx.commit().await?;

        assert_eq!(holds(&tenant, "hr_officer").await?, officer);
        assert_eq!(holds(&tenant, "hr_manager").await?, manager);
        for role in role::ALL {
            let held = holds(&tenant, role).await?;
            assert!(!held.contains(&"payroll.lock".to_owned()) && !held.contains(&"payroll.reopen".to_owned()));
        }

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn roles_made_earlier_are_given_recruitment_by_migration(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant(tenant_id("maju-jaya")).await?;
        access::ensure_tenant(&tenant).await?;
        let officer = holds(&tenant, "hr_officer").await?;
        let manager = holds(&tenant, "hr_manager").await?;
        laravel::db::query!("DELETE FROM permissions WHERE name LIKE 'ats.%'")
            .statement()
            .await?;
        assert_eq!(holds(&tenant, "hr_officer").await?.len(), officer.len() - 2);

        let mut tx = laravel::db::begin().await?;
        grant_ats_permissions::migrate(&mut tx).await?;
        grant_ats_permissions::migrate(&mut tx).await?;
        tx.commit().await?;

        assert_eq!(holds(&tenant, "hr_officer").await?, officer);
        assert_eq!(holds(&tenant, "hr_manager").await?, manager);
        for role in role::ALL {
            let held = holds(&tenant, role).await?;
            assert!(!held.contains(&"ats.evaluate".to_owned()) && !held.contains(&"onboarding.work".to_owned()));
        }

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn roles_made_earlier_are_given_performance_by_migration(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant(tenant_id("maju-jaya")).await?;
        access::ensure_tenant(&tenant).await?;
        let officer = holds(&tenant, "hr_officer").await?;
        let manager = holds(&tenant, "hr_manager").await?;
        laravel::db::query!("DELETE FROM permissions WHERE name = 'performance.manage'")
            .statement()
            .await?;
        assert_eq!(holds(&tenant, "hr_manager").await?.len(), manager.len() - 1);

        let mut tx = laravel::db::begin().await?;
        grant_performance_permission::migrate(&mut tx).await?;
        grant_performance_permission::migrate(&mut tx).await?;
        tx.commit().await?;

        assert_eq!(holds(&tenant, "hr_officer").await?, officer);
        assert_eq!(holds(&tenant, "hr_manager").await?, manager);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn roles_made_earlier_are_given_learning_by_migration(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant(tenant_id("maju-jaya")).await?;
        access::ensure_tenant(&tenant).await?;
        let officer = holds(&tenant, "hr_officer").await?;
        let manager = holds(&tenant, "hr_manager").await?;
        laravel::db::query!("DELETE FROM permissions WHERE name = 'lms.manage'")
            .statement()
            .await?;
        assert_eq!(holds(&tenant, "hr_manager").await?.len(), manager.len() - 1);

        let mut tx = laravel::db::begin().await?;
        grant_lms_permission::migrate(&mut tx).await?;
        grant_lms_permission::migrate(&mut tx).await?;
        tx.commit().await?;

        assert_eq!(holds(&tenant, "hr_officer").await?, officer);
        assert_eq!(holds(&tenant, "hr_manager").await?, manager);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn roles_made_earlier_are_given_analytics_by_migration(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant(tenant_id("maju-jaya")).await?;
        access::ensure_tenant(&tenant).await?;
        let officer = holds(&tenant, "hr_officer").await?;
        let manager = holds(&tenant, "hr_manager").await?;
        laravel::db::query!("DELETE FROM permissions WHERE name ~ '^(analytics|audit)[.]'")
            .statement()
            .await?;
        assert_eq!(holds(&tenant, "hr_officer").await?.len(), officer.len() - 1);
        assert_eq!(holds(&tenant, "hr_manager").await?.len(), manager.len() - 3);

        // Twice, for a migration must not mind what is already there.
        let mut tx = laravel::db::begin().await?;
        grant_analytics_and_audit_permissions::migrate(&mut tx).await?;
        grant_analytics_and_audit_permissions::migrate(&mut tx).await?;
        tx.commit().await?;

        assert_eq!(holds(&tenant, "hr_officer").await?, officer);
        assert_eq!(holds(&tenant, "hr_manager").await?, manager);
        // The five exist to be granted by hand; no role holds an `audit.*`.
        assert_eq!(spatie_permission::Permission::query().count().await?, 38);
        for role in role::ALL {
            assert!(
                holds(&tenant, role)
                    .await?
                    .iter()
                    .all(|name| !name.starts_with("audit."))
            );
        }

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn the_analytics_migration_adds_nothing_to_a_tenant_without_roles(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let mut tx = laravel::db::begin().await?;
        grant_analytics_and_audit_permissions::migrate(&mut tx).await?;
        tx.commit().await?;

        assert_eq!(spatie_permission::Permission::query().count().await?, 0);

        Ok(())
    })
    .await
}

#[test]
fn analytics_and_audit_permissions_are_counted_and_scoped() {
    assert_eq!(permission::ALL.len(), 38);
    for name in [
        permission::ANALYTICS_VIEW,
        permission::ANALYTICS_MANAGE,
        permission::ANALYTICS_EXPORT,
        permission::AUDIT_VIEW,
        permission::AUDIT_MANAGE,
    ] {
        assert!(permission::ALL.contains(&name), "{name} is not in ALL");
    }
    // What changes the catalog, exports or reads the whole trail reaches the whole company, so that
    // someone limited to branches never holds it; seeing figures stays within the branches.
    for name in [
        permission::ANALYTICS_MANAGE,
        permission::ANALYTICS_EXPORT,
        permission::AUDIT_VIEW,
        permission::AUDIT_MANAGE,
    ] {
        assert!(access::company_wide(name), "{name} should be company wide");
    }
    assert!(!access::company_wide(permission::ANALYTICS_VIEW));
}

#[test]
fn a_default_role_holds_what_the_table_says_and_another_name_holds_nothing() {
    assert!(access::role_permissions(role::HR_MANAGER).contains(&permission::ANALYTICS_EXPORT));
    assert!(access::role_permissions(role::HR_MANAGER).contains(&permission::PAYROLL_MANAGE));
    assert!(access::role_permissions(role::HR_OFFICER).contains(&permission::EMPLOYEES_EXPORT));
    assert!(!access::role_permissions(role::HR_OFFICER).contains(&permission::ANALYTICS_EXPORT));
    assert_eq!(
        access::role_permissions(role::EMPLOYEE),
        [permission::SELF_VIEW, permission::SELF_UPDATE]
    );
    for name in ["", "admin", "HR_MANAGER", "hr-manager"] {
        assert!(access::role_permissions(name).is_empty(), "{name:?}");
    }
    // No role gives the permissions of the trail.
    for name in role::ALL {
        let held = access::role_permissions(name);
        assert!(
            !held.contains(&permission::AUDIT_VIEW) && !held.contains(&permission::AUDIT_MANAGE),
            "{name}"
        );
    }
}
