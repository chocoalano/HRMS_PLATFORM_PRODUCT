//! The audit of privileges: who holds the permissions that matter, by role or by grant by name, and since
//! when the trail says so. Only those who watch the trail may ask, and only this tenant's people are in it.

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::json;

use super::audience_tests::user;
use super::trail_tests::{AUDITOR, KEEPER, NAMELESS, OUTSIDER, at, other_tenant, staff};
use crate::domains::analytics::audit_privileges::SENSITIVE_PERMISSIONS;
use crate::domains::analytics::domain::anomaly::{
    AnomalyRefusal, Held, PermissionLine, Privilege, PrivilegeReport, RawGrant, Route, privilege_report, since,
};
use crate::domains::analytics::{audit_privileges, ports};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission, role};
use crate::shared::tenancy::TenantUser;
use crate::testing::fixtures::workforce::{Person, joins, suspends, tenant};
use crate::testing::fixtures::{create, in_tenant, platform};

const NOW: &str = "2026-12-14T03:00:00Z";
const MANAGER: &str = "sub-manajer-hr";
const PAYROLL: &str = "sub-payroll";
const BOTH: &str = "sub-ganda";
const ADMIN: &str = "sub-admin";
const GONE: &str = "sub-dihentikan";

fn grant(user_id: u64, when: &str, roles: (&[&str], &[&str]), permissions: (&[&str], &[&str])) -> RawGrant {
    let list = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();

    RawGrant {
        user_id,
        at: at(when),
        roles_before: list(roles.0),
        roles_after: list(roles.1),
        permissions_before: list(permissions.0),
        permissions_after: list(permissions.1),
    }
}

#[test]
fn sensitive_permissions_follow_the_registry() {
    // Every one is a permission that exists, once.
    for name in SENSITIVE_PERMISSIONS {
        assert!(permission::ALL.contains(&name), "{name}");
    }
    let mut sorted = SENSITIVE_PERMISSIONS.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), SENSITIVE_PERMISSIONS.len());
    // Every payroll.*, audit.* and money-or-people export of the registry is among them, so that a
    // permission added tomorrow cannot be missed by the audit.
    for name in permission::ALL {
        if name.starts_with("payroll.") || name.starts_with("audit.") || name.ends_with(".export") {
            assert!(SENSITIVE_PERMISSIONS.contains(&name), "{name} is not audited");
        }
    }
    for name in ["permissions.manage", "employees.sensitive", "integrations.manage"] {
        assert!(SENSITIVE_PERMISSIONS.contains(&name), "{name}");
    }
}

#[test]
fn since_is_the_latest_time_the_trail_says_the_route_was_given() {
    let grants = [
        grant(7, "2026-01-05T03:00:00Z", (&[], &["hr_manager"]), (&[], &[])),
        grant(7, "2026-02-01T03:00:00Z", (&["hr_manager"], &[]), (&[], &[])),
        grant(7, "2026-03-01T03:00:00Z", (&[], &["hr_manager"]), (&[], &[])),
        grant(
            7,
            "2026-03-10T03:00:00Z",
            (&["hr_manager"], &["hr_manager"]),
            (&[], &[permission::AUDIT_VIEW]),
        ),
        grant(
            8,
            "2026-04-01T03:00:00Z",
            (&[], &["hr_manager"]),
            (&[], &[permission::AUDIT_VIEW]),
        ),
    ];
    let role_route = Route::Role("hr_manager".to_owned());

    // Given, taken away, given again: since the second time.
    assert_eq!(
        since(&role_route, "analytics.export", 7, &grants),
        Some(at("2026-03-01T03:00:00Z"))
    );
    // Held on the way before and after is not given by that change.
    assert_eq!(
        since(&Route::Direct, permission::AUDIT_VIEW, 7, &grants),
        Some(at("2026-03-10T03:00:00Z"))
    );
    // Another person's changes, another route, and what the trail never saw, say nothing.
    assert_eq!(since(&Route::Direct, permission::AUDIT_VIEW, 9, &grants), None);
    assert_eq!(since(&Route::Direct, permission::AUDIT_MANAGE, 7, &grants), None);
    assert_eq!(
        since(&Route::Role("hr_officer".to_owned()), "employees.export", 7, &grants),
        None
    );
    assert_eq!(
        since(&Route::Platform, permission::PERMISSIONS_MANAGE, 7, &grants),
        None
    );
}

#[test]
fn the_report_lists_each_permission_in_order_with_its_holders_by_name_and_routes() {
    let held = |user_id: u64, name: &str, permission: &str, route: Route| Privilege {
        user_id,
        sub: format!("sub-{user_id}"),
        name: name.to_owned(),
        permission: permission.to_owned(),
        route,
    };
    let report = privilege_report(
        vec![
            held(2, "Budi", permission::AUDIT_VIEW, Route::Direct),
            held(1, "Ani", permission::AUDIT_VIEW, Route::Direct),
            held(1, "Ani", permission::AUDIT_VIEW, Route::Role("hr_manager".to_owned())),
            held(3, "Citra", permission::PERMISSIONS_MANAGE, Route::Platform),
        ],
        &[grant(
            1,
            "2026-03-01T03:00:00Z",
            (&[], &[]),
            (&[], &[permission::AUDIT_VIEW]),
        )],
        at(NOW),
        &SENSITIVE_PERMISSIONS,
    );

    assert_eq!(report.as_of, at(NOW));
    // Every sensitive permission has a line, in the order the audit names them, even with no holder.
    let names: Vec<&str> = report.lines.iter().map(|line| line.permission.as_str()).collect();
    assert_eq!(names, SENSITIVE_PERMISSIONS);
    let line = |name: &str| -> &PermissionLine { report.lines.iter().find(|line| line.permission == name).unwrap() };
    assert!(line(permission::EMPLOYEES_SENSITIVE).holders.is_empty());
    let watchers = &line(permission::AUDIT_VIEW).holders;
    assert_eq!(
        watchers.iter().map(|holder| holder.name.as_str()).collect::<Vec<_>>(),
        ["Ani", "Budi"]
    );
    assert_eq!(
        watchers[0].routes,
        [
            Held {
                route: Route::Direct,
                since: Some(at("2026-03-01T03:00:00Z"))
            },
            Held {
                route: Route::Role("hr_manager".to_owned()),
                since: None
            },
        ]
    );
    assert_eq!(
        watchers[1].routes,
        [Held {
            route: Route::Direct,
            since: None
        }]
    );
    assert_eq!(
        line(permission::PERMISSIONS_MANAGE).holders[0].routes,
        [Held {
            route: Route::Platform,
            since: None
        }]
    );
}

// Over a real tenant.

async fn world(app: &Application) {
    app.travel_to(at(NOW));
    let platform = platform();
    let _fake = platform.serve();
    staff(app, &platform).await;
    for (sub, name) in [
        (MANAGER, "Manajer HR"),
        (PAYROLL, "Petugas Payroll"),
        (BOTH, "Pemegang Ganda"),
        (ADMIN, "Administrator"),
        (GONE, "Sudah Dihentikan"),
    ] {
        joins(&platform, sub, name);
    }
    Person::with(app, &platform, MANAGER, &[]).await;
    Person::with(app, &platform, PAYROLL, &[permission::PAYROLL_LOCK]).await;
    Person::with(
        app,
        &platform,
        BOTH,
        &[permission::ANALYTICS_EXPORT, permission::INTEGRATIONS_MANAGE],
    )
    .await;
    Person::with(app, &platform, ADMIN, &[]).await;
    Person::with(app, &platform, GONE, &[permission::AUDIT_MANAGE]).await;

    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        // The manager has the role, and so does the one who also has the grant by name.
        for sub in [MANAGER, BOTH] {
            let account = user(sub).await;
            let direct = access::direct_permissions(&account, &tenant).await.unwrap();
            access::sync_access(&account, &tenant, &[role::HR_MANAGER.to_owned()], &direct)
                .await
                .unwrap();
        }
        let admin = user(ADMIN).await;
        update!(TenantUser::query().filter(TenantUser::tenant_id.eq(tenant.id) & TenantUser::user_id.eq(admin.id)) {
            is_admin: true,
        })
        .await
        .unwrap();
    })
    .await;
    suspends(GONE).await;
}

async fn report_for(sub: &str) -> Result<PrivilegeReport, AnomalyRefusal> {
    let (actor, tenant) = (user(sub).await, tenant().await);
    in_tenant("maju-jaya", async || {
        audit_privileges::report(&ports(), &tenant, &actor).await.unwrap()
    })
    .await
}

fn holders_of<'a>(report: &'a PrivilegeReport, name: &str) -> Vec<(&'a str, Vec<&'a Route>)> {
    report
        .lines
        .iter()
        .find(|line| line.permission == name)
        .unwrap_or_else(|| panic!("no line for {name}"))
        .holders
        .iter()
        .map(|holder| {
            (
                holder.sub.as_str(),
                holder.routes.iter().map(|held| &held.route).collect(),
            )
        })
        .collect()
}

async fn changed(sub: &str, when: &str, meta: serde_json::Value) {
    let account = user(sub).await.id;
    let (tenant, when) = (tenant().await, at(when));
    in_tenant("maju-jaya", async || {
        create!(AuditEvent {
            tenant_id: tenant.id,
            actor_sub: Some(KEEPER.to_owned()),
            action: "access.updated".to_owned(),
            subject: Some(account.to_string()),
            meta: Json(meta),
            created_at: when,
        })
        .await
        .unwrap();
    })
    .await;
}

#[laravel::test(app = create)]
async fn privilege_audit_lists_holders_by_role_and_direct_grant(app: Application) {
    world(&app).await;
    let trail_before = in_tenant("maju-jaya", async || AuditEvent::query().count().await.unwrap()).await;
    let report = report_for(AUDITOR).await.unwrap();
    // Reading writes nothing.
    assert_eq!(
        in_tenant("maju-jaya", async || AuditEvent::query().count().await.unwrap()).await,
        trail_before
    );

    let hr = Route::Role(role::HR_MANAGER.to_owned());
    // Through the role: the manager, and the one who also has it by name.
    let exporters = holders_of(&report, permission::ANALYTICS_EXPORT);
    assert_eq!(exporters.len(), 2, "{exporters:?}");
    assert!(exporters.contains(&(MANAGER, vec![&hr])), "{exporters:?}");
    assert!(exporters.contains(&(BOTH, vec![&Route::Direct, &hr])), "{exporters:?}");
    // By name only.
    assert_eq!(
        holders_of(&report, permission::INTEGRATIONS_MANAGE),
        [(BOTH, vec![&Route::Direct])]
    );
    assert_eq!(
        holders_of(&report, permission::PAYROLL_LOCK),
        [(PAYROLL, vec![&Route::Direct])]
    );
    // The role holds payroll.manage too.
    let payroll: Vec<&str> = holders_of(&report, permission::PAYROLL_MANAGE)
        .iter()
        .map(|(sub, _)| *sub)
        .collect();
    assert!(payroll.contains(&MANAGER) && payroll.contains(&BOTH), "{payroll:?}");
    // The one who administers the workspace holds permissions.manage with no record here.
    assert_eq!(
        holders_of(&report, permission::PERMISSIONS_MANAGE),
        [(ADMIN, vec![&Route::Platform])]
    );
    // audit.view is held by those who were given it, and no role has it; audit.manage by the keeper only,
    // because the other one's account is stopped.
    let watchers: Vec<&str> = holders_of(&report, permission::AUDIT_VIEW)
        .iter()
        .map(|(sub, _)| *sub)
        .collect();
    assert_eq!(watchers, [AUDITOR, NAMELESS, KEEPER]);
    assert_eq!(
        holders_of(&report, permission::AUDIT_MANAGE),
        [(KEEPER, vec![&Route::Direct])]
    );
    assert!(holders_of(&report, permission::EMPLOYEES_SENSITIVE).is_empty());
    assert!(
        holders_of(&report, permission::EMPLOYEES_EXPORT)
            .iter()
            .any(|(sub, _)| *sub == MANAGER)
    );
}

#[laravel::test(app = create)]
async fn the_report_says_since_when_where_the_trail_remembers(app: Application) {
    world(&app).await;
    changed(
        BOTH,
        "2026-05-04T03:00:00Z",
        json!({
            "roles_before": [], "roles_after": [],
            "permissions_before": [], "permissions_after": [permission::ANALYTICS_EXPORT],
        }),
    )
    .await;
    changed(
        BOTH,
        "2026-06-04T03:00:00Z",
        json!({
            "roles_before": [], "roles_after": ["hr_manager"],
            "permissions_before": [permission::ANALYTICS_EXPORT], "permissions_after": [permission::ANALYTICS_EXPORT],
        }),
    )
    .await;

    let report = report_for(KEEPER).await.unwrap();

    let line = report
        .lines
        .iter()
        .find(|line| line.permission == permission::ANALYTICS_EXPORT)
        .unwrap();
    let both = line.holders.iter().find(|holder| holder.sub == BOTH).unwrap();
    let since_of = |route: &Route| both.routes.iter().find(|held| &held.route == route).unwrap().since;
    assert_eq!(since_of(&Route::Direct), Some(at("2026-05-04T03:00:00Z")));
    assert_eq!(
        since_of(&Route::Role("hr_manager".to_owned())),
        Some(at("2026-06-04T03:00:00Z"))
    );
    // The manager's role was given before anything was written down.
    let manager = line.holders.iter().find(|holder| holder.sub == MANAGER).unwrap();
    assert_eq!(manager.routes[0].since, None);
}

#[laravel::test(app = create)]
async fn the_report_is_for_those_who_watch_the_trail_only(app: Application) {
    world(&app).await;

    for sub in [AUDITOR, KEEPER] {
        assert!(report_for(sub).await.is_ok(), "{sub}");
    }
    for sub in [OUTSIDER, MANAGER, PAYROLL, ADMIN] {
        assert_eq!(report_for(sub).await, Err(AnomalyRefusal::NotAllowed), "{sub}");
    }
}

#[laravel::test(app = create)]
async fn privilege_report_leaves_out_other_tenants(app: Application) {
    world(&app).await;
    // Somebody in another tenant holds audit.manage and a role that holds payroll, and a person here has
    // permissions that were given in that other tenant: none of it is held here.
    let other = other_tenant().await;
    in_tenant("maju-jaya", async || {
        let outsider = user(OUTSIDER).await;
        access::sync_access(
            &outsider,
            &other,
            &[role::HR_MANAGER.to_owned()],
            &[permission::AUDIT_MANAGE.to_owned()],
        )
        .await
        .unwrap();
        let stranger = create!(User {
            sub: "sub-orang-lain".to_owned(),
            name: "Orang Tenant Lain".to_owned(),
            email: "lain@example.test".to_owned(),
        })
        .await
        .unwrap();
        create!(TenantUser {
            tenant_id: other.id,
            user_id: stranger.id,
        })
        .await
        .unwrap();
        access::sync_access(
            &stranger,
            &other,
            &[role::HR_MANAGER.to_owned()],
            &[permission::AUDIT_VIEW.to_owned()],
        )
        .await
        .unwrap();
    })
    .await;

    let report = report_for(AUDITOR).await.unwrap();

    let everyone: Vec<&str> = report
        .lines
        .iter()
        .flat_map(|line| line.holders.iter().map(|holder| holder.sub.as_str()))
        .collect();
    assert!(!everyone.contains(&"sub-orang-lain"));
    // The person of this tenant does not hold here what was given them there.
    assert!(
        !holders_of(&report, permission::AUDIT_MANAGE)
            .iter()
            .any(|(sub, _)| *sub == OUTSIDER)
    );
    assert!(!everyone.contains(&OUTSIDER));
}

#[laravel::test(app = create)]
async fn what_the_trail_of_another_tenant_says_of_an_account_number_is_not_said_here(app: Application) {
    world(&app).await;
    changed(
        BOTH,
        "2026-05-04T03:00:00Z",
        json!({
            "roles_before": [], "roles_after": [],
            "permissions_before": [], "permissions_after": [permission::ANALYTICS_EXPORT],
        }),
    )
    .await;
    // The same account number is a different person in another tenant's trail, later.
    let account = user(BOTH).await.id;
    let other = other_tenant().await;
    in_tenant("maju-jaya", async || {
        create!(AuditEvent {
            tenant_id: other.id,
            actor_sub: Some(KEEPER.to_owned()),
            action: "access.updated".to_owned(),
            subject: Some(account.to_string()),
            meta: Json(json!({
                "roles_before": [], "roles_after": [],
                "permissions_before": [], "permissions_after": [permission::ANALYTICS_EXPORT],
            })),
            created_at: at("2026-09-01T03:00:00Z"),
        })
        .await
        .unwrap();
    })
    .await;

    let report = report_for(KEEPER).await.unwrap();

    let line = report
        .lines
        .iter()
        .find(|line| line.permission == permission::ANALYTICS_EXPORT)
        .unwrap();
    let both = line.holders.iter().find(|holder| holder.sub == BOTH).unwrap();
    let direct = both.routes.iter().find(|held| held.route == Route::Direct).unwrap();
    assert_eq!(direct.since, Some(at("2026-05-04T03:00:00Z")));
}

#[test]
fn a_holder_lists_the_grant_by_name_first_then_the_roles_by_name_then_the_platform() {
    let one = |route: Route| Privilege {
        user_id: 1,
        sub: "sub-a".to_owned(),
        name: "A".to_owned(),
        permission: permission::AUDIT_VIEW.to_owned(),
        route,
    };
    let held = vec![
        one(Route::Platform),
        one(Route::Role("hr_manager".to_owned())),
        one(Route::Direct),
        one(Route::Role("auditor".to_owned())),
    ];

    let report = privilege_report(held, &[], at("2026-12-14T03:00:00Z"), &SENSITIVE_PERMISSIONS);

    let line = report
        .lines
        .iter()
        .find(|line| line.permission == permission::AUDIT_VIEW)
        .unwrap();
    let routes: Vec<&Route> = line.holders[0].routes.iter().map(|held| &held.route).collect();
    assert_eq!(
        routes,
        [
            &Route::Direct,
            &Route::Role("auditor".to_owned()),
            &Route::Role("hr_manager".to_owned()),
            &Route::Platform
        ]
    );
}
