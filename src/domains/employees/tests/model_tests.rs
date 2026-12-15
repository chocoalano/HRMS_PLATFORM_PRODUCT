use crate::testing::fixtures as common;

use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;
use crate::shared::tenancy::TenantUser;
use common::create;
use laravel::db;
use laravel::model::{Model, create, update};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, civil::date};
use serde_json::json;
use spatie_permission::{Registrar, Subject, TeamRole};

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

async fn employee(tenant: &Tenant, number: &str) -> laravel::Result<Employee> {
    create!(Employee {
        tenant_id: tenant.id,
        employee_number: number,
        full_name: "Budi Santoso",
    })
    .await
}

#[laravel::test(app = create)]
async fn employee_number_is_unique_per_tenant(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let first = tenant("0c1d6f0e-0000-4000-8000-000000000001").await?;
        let second = tenant("0c1d6f0e-0000-4000-8000-000000000002").await?;

        employee(&first, "EMP-001").await?;
        employee(&second, "EMP-001").await?;

        let error = employee(&first, "EMP-001").await.expect_err("same tenant, same number");
        assert!(db::is_unique_violation(&error));

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn sso_tenant_id_is_unique(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        tenant("0c1d6f0e-0000-4000-8000-000000000001").await?;

        let error = tenant("0c1d6f0e-0000-4000-8000-000000000001")
            .await
            .expect_err("one local tenant per platform tenant");
        assert!(db::is_unique_violation(&error));

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn user_sub_is_unique(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        user("sub-1").await?;

        let error = user("sub-1").await.expect_err("one local user per platform account");
        assert!(db::is_unique_violation(&error));

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn soft_deleted_employee_keeps_its_number(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant("0c1d6f0e-0000-4000-8000-000000000001").await?;
        let mut leaver = employee(&tenant, "EMP-001").await?;

        update!(leaver {
            deleted_at: Some(Timestamp::now())
        })
        .await?;

        let error = employee(&tenant, "EMP-001").await.expect_err("the number stays taken");
        assert!(db::is_unique_violation(&error));

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn a_user_joins_a_tenant_once(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant("0c1d6f0e-0000-4000-8000-000000000001").await?;
        let user = user("sub-1").await?;

        create!(TenantUser {
            tenant_id: tenant.id,
            user_id: user.id
        })
        .await?;

        let error = create!(TenantUser {
            tenant_id: tenant.id,
            user_id: user.id
        })
        .await
        .expect_err("already listed");
        assert!(db::is_unique_violation(&error));

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn employee_defaults_and_columns_round_trip(app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant("0c1d6f0e-0000-4000-8000-000000000001").await?;
        let linked = user("sub-1").await?;

        let created = create!(Employee {
            tenant_id: tenant.id,
            employee_number: "EMP-001",
            full_name: "Budi Santoso",
            birth_date: Some(date(1990, 5, 17)),
            hire_date: Some(date(2024, 1, 2)),
            user_id: Some(linked.id),
        })
        .await?;

        let mut found = Employee::query().with(Employee::user).find_or_fail(created.id).await?;
        assert_eq!(found.status, EmployeeStatus::Active);
        assert_eq!(found.birth_date, Some(date(1990, 5, 17)));
        assert_eq!(found.hire_date, Some(date(2024, 1, 2)));
        assert_eq!(found.user_id, Some(linked.id));
        assert!(found.deleted_at.is_none());

        assert_eq!(found.user.as_ref().map(|user| user.id), Some(linked.id));

        update!(found {
            status: EmployeeStatus::Terminated
        })
        .await?;
        app.assert_database_has("employees", json!({ "id": created.id, "status": "terminated" }))
            .await;

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn user_has_no_password_and_defaults(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let created = user("sub-1").await?;

        assert!(created.password.is_none());
        assert!(!created.suspended);
        assert!(!created.email_verified);
        assert!(created.deleted_at.is_none());

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn audit_event_stores_json_meta(app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let tenant = tenant("0c1d6f0e-0000-4000-8000-000000000001").await?;
        let actor = user("sub-1").await?;

        let event = create!(AuditEvent {
            tenant_id: tenant.id,
            actor_user_id: Some(actor.id),
            action: "employees.imported",
            subject: Some("import-1".to_owned()),
            meta: db::Json(json!({ "rows": 12 })),
        })
        .await?;

        let found = AuditEvent::find_or_fail(event.id).await?;
        assert_eq!(found.meta.0["rows"], 12);
        app.assert_database_count("audit_events", 1).await;

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn roles_are_held_per_tenant(_app: Application) -> laravel::Result<()> {
    common::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let first = tenant("0c1d6f0e-0000-4000-8000-000000000001").await?;
        let second = tenant("0c1d6f0e-0000-4000-8000-000000000002").await?;
        let person = user("sub-1").await?;

        let registrar = laravel::resolve::<Registrar<TeamRole>>().await?;
        let permission = registrar.create_permission("employees.view", "web").await?;
        let role = registrar
            .create_role("hr_officer", "web", Some(&first.id.to_string()))
            .await?;
        registrar.role(&role).await?.give_permission_to(&permission).await?;

        let subject = || Subject::new(<User as Model>::META.morph, person.id, "web");
        registrar.user(subject().for_team(first.id))?.assign_role(&role).await?;

        assert!(
            registrar
                .user(subject().for_team(first.id))?
                .has_permission_to("employees.view")
                .await?
        );
        assert!(
            !registrar
                .user(subject().for_team(second.id))?
                .has_permission_to("employees.view")
                .await?
        );

        Ok(())
    })
    .await
}
