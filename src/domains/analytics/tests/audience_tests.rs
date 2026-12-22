//! How far each person's view reaches. The server works it out from what they hold and from the
//! structure; nothing a request says takes part.

use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use sso_sas::testing::FakePlatform;

use crate::domains::analytics::{AnalyticsRefusal, Audience, Reach, Scoped, audience_of, derive_audience, ports};
use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::{Employee, EmploymentChange};
use crate::domains::employees::{EmploymentType, Movement};
use crate::domains::organization::records::Department;
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::{Tenant, branch_access};
use crate::testing::fixtures::workforce::{Person, employee, joins, leaves, reports_to, suspends, tenant, works_at};
use crate::testing::fixtures::{add_branch, in_tenant};

pub(super) const HR_VIEW: [&str; 2] = [permission::ANALYTICS_VIEW, permission::EMPLOYEES_VIEW];
pub(super) const VIEW: [&str; 1] = [permission::ANALYTICS_VIEW];

/// A company of eight on two branches, who report to whom, and who may look at the figures.
pub(super) struct World {
    pub tenant: Tenant,
    pub dewi: u64,
    pub eko: u64,
    pub fani: u64,
    pub gita: u64,
    pub hana: u64,
    pub iwan: u64,
    pub joko: u64,
    pub kiki: u64,
    pub barat: u64,
    pub timur: u64,
}

pub(super) fn day(text: &str) -> Date {
    text.parse().unwrap()
}

pub(super) async fn user(sub: &str) -> User {
    in_tenant("maju-jaya", async || {
        User::first_where(User::sub.eq(sub)).await.unwrap().unwrap()
    })
    .await
}

pub(super) async fn born(id: u64, gender: &str) {
    let gender = gender.to_owned();
    in_tenant("maju-jaya", async || {
        update!(Employee::query().filter(Employee::id.eq(id)) {
            gender: Some(gender),
            birth_date: Some("1990-06-15".parse::<Date>().unwrap()),
        })
        .await
        .unwrap();
    })
    .await;
}

async fn ended(employee: u64, movement: Movement, on: &str) {
    let tenant = tenant().await;
    in_tenant("maju-jaya", async || {
        create!(EmploymentChange {
            tenant_id: tenant.id,
            employee_id: employee,
            movement: movement,
            employment_type: EmploymentType::Permanent,
            effective_date: day(on),
            reason: "Selesai",
            recorded_by_sub: "sub-budi",
            applied_at: Some(laravel::now().timestamp()),
        })
        .await
        .unwrap();
    })
    .await;
}

pub(super) async fn world(app: &Application, platform: &FakePlatform) -> World {
    app.travel_to("2026-12-14T03:00:00Z".parse::<Timestamp>().unwrap());
    for (sub, name) in [
        ("sub-dewi", "Dewi"),
        ("sub-eko", "Eko"),
        ("sub-cabang", "Pengurus Barat"),
        ("sub-timur", "Pengurus Timur"),
        ("sub-tamu", "Tamu"),
    ] {
        joins(platform, sub, name);
    }
    Person::with(app, platform, "sub-sari", &HR_VIEW).await;
    Person::with(app, platform, "sub-dewi", &VIEW).await;
    Person::with(app, platform, "sub-eko", &VIEW).await;
    Person::with(app, platform, "sub-cabang", &HR_VIEW).await;
    Person::with(app, platform, "sub-timur", &HR_VIEW).await;
    Person::with(app, platform, "sub-tamu", &VIEW).await;
    Person::with(app, platform, "sub-budi", &[permission::EMPLOYEES_VIEW]).await;

    let dewi = employee("E-1", "Dewi Lestari", "2023-01-02", Some("sub-dewi")).await;
    let eko = employee("E-2", "Eko Prasetyo", "2023-06-01", Some("sub-eko")).await;
    let fani = employee("E-3", "Fani Rahma", "2024-02-01", None).await;
    let gita = employee("E-4", "Gita Savitri", "2022-05-02", None).await;
    let hana = employee("E-5", "Hana Putri", "2026-12-01", None).await;
    let iwan = employee("E-6", "Iwan Setiadi", "2024-01-02", None).await;
    let joko = employee("E-7", "Joko Widodo", "2024-01-02", None).await;
    let kiki = employee("E-8", "Kiki Amelia", "2024-01-02", None).await;
    let tenant_row = tenant().await;
    in_tenant("maju-jaya", async || {
        create!(Employee {
            tenant_id: tenant_row.id,
            employee_number: "E-9",
            full_name: "Lina Marlina",
            status: EmployeeStatus::Incoming,
            hire_date: Some(day("2027-01-04")),
        })
        .await
        .unwrap();
        let departments = [("OPS", "Operasional", Some(dewi)), ("KEU", "Keuangan", None)];
        for (code, name, head) in departments {
            create!(Department {
                tenant_id: tenant_row.id,
                code: code,
                name: name,
                head_employee_id: head,
            })
            .await
            .unwrap();
        }
        update!(Employee::query().filter(Employee::department.is_null()) {
            department: Some("Keuangan".to_owned()),
        })
        .await
        .unwrap();
        update!(Employee::query().filter(Employee::id.is_in([dewi, eko, fani])) {
            department: Some("Operasional".to_owned()),
        })
        .await
        .unwrap();
    })
    .await;

    let barat = add_branch("maju-jaya", "MAJU", "Cabang Barat", false);
    let timur = add_branch("maju-jaya", "MAJU", "Cabang Timur", false);
    for id in [dewi, eko] {
        works_at(id, barat).await;
    }
    for id in [fani, gita, hana, iwan, joko, kiki] {
        works_at(id, timur).await;
    }
    for (id, gender) in [
        (dewi, "female"),
        (eko, "male"),
        (fani, "male"),
        (gita, "female"),
        (hana, "female"),
    ] {
        born(id, gender).await;
    }
    reports_to(eko, dewi).await;
    reports_to(hana, eko).await;
    reports_to(iwan, eko).await;
    // Resigned with nothing on record of the day.
    leaves(iwan).await;
    leaves(joko).await;
    ended(joko, Movement::Resignation, "2026-12-05").await;
    in_tenant("maju-jaya", async || {
        update!(Employee::query().filter(Employee::id.eq(kiki)) {
            status: EmployeeStatus::Terminated,
        })
        .await
        .unwrap();
    })
    .await;
    ended(kiki, Movement::Termination, "2026-12-07").await;

    let limited = |sub: &'static str, branch: u64| async move {
        let scope = crate::shared::tenancy::TenantScope::of(&tenant().await);
        let user = user(sub).await;
        in_tenant("maju-jaya", async || {
            branch_access::save(scope, user.id, &[branch]).await.unwrap();
        })
        .await;
    };
    limited("sub-cabang", barat).await;
    limited("sub-timur", timur).await;

    World {
        tenant: tenant_row,
        dewi,
        eko,
        fani,
        gita,
        hana,
        iwan,
        joko,
        kiki,
        barat,
        timur,
    }
}

/// The audience and the people it reaches, as numbers.
pub(super) async fn reach_of(world: &World, sub: &str) -> Result<(Audience, Option<Vec<u64>>), AnalyticsRefusal> {
    let user = user(sub).await;
    let scoped: Scoped = in_tenant("maju-jaya", async || {
        derive_audience::run(&ports(), &world.tenant, &user).await
    })
    .await
    .unwrap()?;
    let people = scoped.people.map(|seen| {
        let mut ids: Vec<u64> = seen.iter().copied().collect();
        ids.sort_unstable();
        ids
    });

    Ok((scoped.audience, people))
}

#[test]
fn audience_is_the_widest_that_applies_and_none_without_the_permission() {
    let reach = |may_view, restricted, company_reach, heads_department, has_reports| Reach {
        may_view,
        restricted,
        company_reach,
        heads_department,
        has_reports,
    };

    assert_eq!(audience_of(&reach(false, false, true, true, true)), None);
    assert_eq!(
        audience_of(&reach(true, false, true, true, true)),
        Some(Audience::Company)
    );
    // A grant to branches is what limits someone, whatever else they hold.
    assert_eq!(
        audience_of(&reach(true, true, false, true, true)),
        Some(Audience::Branches)
    );
    assert_eq!(
        audience_of(&reach(true, false, false, true, true)),
        Some(Audience::Department)
    );
    assert_eq!(
        audience_of(&reach(true, false, false, false, true)),
        Some(Audience::Team)
    );
    assert_eq!(
        audience_of(&reach(true, false, false, false, false)),
        Some(Audience::Own)
    );
    // Company-wide is not a thing someone limited to branches has.
    assert_eq!(
        audience_of(&reach(true, true, true, false, false)),
        Some(Audience::Branches)
    );
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn audience_is_derived_from_the_server(app: Application) {
    let platform = crate::testing::fixtures::platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;

    // HR not limited to branches.
    assert_eq!(reach_of(&world, "sub-sari").await, Ok((Audience::Company, None)));
    // Limited to a branch: the people of it.
    assert_eq!(
        reach_of(&world, "sub-cabang").await,
        Ok((Audience::Branches, Some(vec![world.dewi, world.eko])))
    );
    assert_eq!(
        reach_of(&world, "sub-timur").await,
        Ok((
            Audience::Branches,
            Some(vec![
                world.fani, world.gita, world.hana, world.iwan, world.joko, world.kiki
            ])
        ))
    );
    // Head of a department.
    assert_eq!(
        reach_of(&world, "sub-dewi").await,
        Ok((Audience::Department, Some(vec![world.dewi, world.eko, world.fani])))
    );
    // A manager, who is not a head: those who report to them today; Iwan resigned.
    assert_eq!(
        reach_of(&world, "sub-eko").await,
        Ok((Audience::Team, Some(vec![world.hana])))
    );
    // Someone with a view and nothing else sees no record at all, and not even their own.
    assert_eq!(
        reach_of(&world, "sub-tamu").await,
        Ok((Audience::Own, Some(Vec::new())))
    );
    // Holding `employees.view` is not holding `analytics.view`.
    assert_eq!(reach_of(&world, "sub-budi").await, Err(AnalyticsRefusal::NotAllowed));
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn someone_who_may_no_longer_sign_in_is_not_allowed(app: Application) {
    let platform = crate::testing::fixtures::platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    assert!(reach_of(&world, "sub-sari").await.is_ok());

    suspends("sub-sari").await;

    assert_eq!(reach_of(&world, "sub-sari").await, Err(AnalyticsRefusal::NotAllowed));
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn a_person_with_a_record_sees_their_own_row_when_nothing_wider_applies(app: Application) {
    let platform = crate::testing::fixtures::platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    // Hana has an account and no reports.
    joins(&platform, "sub-hana", "Hana");
    Person::with(&app, &platform, "sub-hana", &VIEW).await;
    in_tenant("maju-jaya", async || {
        let hana = User::first_where(User::sub.eq("sub-hana")).await.unwrap().unwrap();
        update!(Employee::query().filter(Employee::id.eq(world.hana)) {
            user_id: Some(hana.id),
        })
        .await
        .unwrap();
    })
    .await;

    assert_eq!(
        reach_of(&world, "sub-hana").await,
        Ok((Audience::Own, Some(vec![world.hana])))
    );
}
