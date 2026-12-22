//! Reading a dataset: whose rows, how many, narrowed by what. The rows a person gets are those of
//! their audience and of the request, whatever they ask for.

use std::collections::HashSet;
use std::sync::Arc;

use laravel::model::create;
use laravel::testing::prelude::*;

use super::audience_tests::{World, day, user, world};
use crate::domains::analytics::{
    ATS_PIPELINE, ATS_REQUISITIONS, ATTENDANCE_MONTHLY, AnalyticsRefusal, Audience, Condition, DatasetSpec,
    EMPLOYEES_MOVEMENTS, EMPLOYEES_ROSTER, FeedQuery, Filter, LEAVE_BALANCES, LEAVE_REQUESTS, LMS_ENROLLMENTS,
    OVERTIME_MONTHLY, PAYROLL_PEOPLE, PAYROLL_PERIODS, PERFORMANCE_GOALS, PERFORMANCE_REVIEWS, Period, Row, Value,
    dataset, datasets, ports, read_dataset,
};
use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::shared::tenancy::{Tenant, branch_access};
use crate::testing::fixtures::{create, in_tenant, platform, tenant_id};

fn december() -> FeedQuery {
    FeedQuery::new(Period {
        from: day("2026-12-01"),
        to: day("2026-12-31"),
    })
}

async fn read(world: &World, sub: &str, spec: &DatasetSpec, query: &FeedQuery) -> Result<Vec<Row>, AnalyticsRefusal> {
    let user = user(sub).await;
    in_tenant("maju-jaya", async || {
        read_dataset::run(&ports(), &world.tenant, &user, spec, query).await
    })
    .await
    .unwrap()
    .map(|dataset| dataset.rows)
}

fn numbers(rows: &[Row]) -> Vec<String> {
    let mut numbers: Vec<String> = rows
        .iter()
        .map(|row| row.text("number").expect("a number").to_owned())
        .collect();
    numbers.sort();

    numbers
}

#[laravel::test(app = create)]
async fn branch_limited_viewer_never_sees_other_branches(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;

    let barat = read(&world, "sub-cabang", &EMPLOYEES_ROSTER, &december())
        .await
        .unwrap();
    let timur = read(&world, "sub-timur", &EMPLOYEES_ROSTER, &december()).await.unwrap();

    assert_eq!(numbers(&barat), ["E-1", "E-2"]);
    assert_eq!(numbers(&timur), ["E-3", "E-4", "E-5", "E-6", "E-7", "E-8"]);
    assert!(barat.iter().all(|row| row.int("branch_id") == Some(world.barat as i64)));
    assert!(timur.iter().all(|row| row.int("branch_id") == Some(world.timur as i64)));
}

#[laravel::test(app = create)]
async fn the_branches_together_give_what_the_company_gives(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;

    let company = read(&world, "sub-sari", &EMPLOYEES_ROSTER, &december()).await.unwrap();
    let mut together = read(&world, "sub-cabang", &EMPLOYEES_ROSTER, &december())
        .await
        .unwrap();
    together.extend(read(&world, "sub-timur", &EMPLOYEES_ROSTER, &december()).await.unwrap());
    let key = |row: &Row| row.int("employee_id").unwrap();
    let mut company = company;
    company.sort_by_key(key);
    together.sort_by_key(key);

    assert_eq!(company.len(), 8, "the one still to start is not counted");
    assert_eq!(together, company);
}

#[laravel::test(app = create)]
async fn team_viewer_sees_only_reports_today(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;

    // Hana reports to Eko; Iwan did, and has resigned.
    let rows = read(&world, "sub-eko", &EMPLOYEES_ROSTER, &december()).await.unwrap();

    assert_eq!(numbers(&rows), ["E-5"]);
}

#[laravel::test(app = create)]
async fn department_head_sees_department(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;

    let rows = read(&world, "sub-dewi", &EMPLOYEES_ROSTER, &december()).await.unwrap();

    assert_eq!(numbers(&rows), ["E-1", "E-2", "E-3"]);
}

#[laravel::test(app = create)]
async fn without_analytics_view_nothing_is_read(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;

    assert_eq!(
        read(&world, "sub-budi", &EMPLOYEES_ROSTER, &december()).await,
        Err(AnalyticsRefusal::NotAllowed)
    );
}

#[laravel::test(app = create)]
async fn company_floor_dataset_refused_for_branch_viewer(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let company_only = DatasetSpec {
        floor: Audience::Company,
        ..EMPLOYEES_ROSTER
    };

    assert_eq!(
        read(&world, "sub-cabang", &company_only, &december()).await,
        Err(AnalyticsRefusal::BeyondScope)
    );
    assert_eq!(
        read(&world, "sub-dewi", &company_only, &december()).await,
        Err(AnalyticsRefusal::BeyondScope)
    );
    assert_eq!(
        read(&world, "sub-sari", &company_only, &december())
            .await
            .unwrap()
            .len(),
        8
    );
}

#[laravel::test(app = create)]
async fn over_max_rows_fails_loudly(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let small = DatasetSpec {
        max_rows: 3,
        ..EMPLOYEES_ROSTER
    };

    assert_eq!(
        read(&world, "sub-sari", &small, &december()).await,
        Err(AnalyticsRefusal::TooManyRows)
    );
    assert!(!AnalyticsRefusal::TooManyRows.message().is_empty());
    // Narrowing is the way out, and the check is of what is left.
    let narrowed = december().with(Filter::new(
        "department",
        Condition::Equals(Value::Text("Operasional".into())),
    ));
    assert_eq!(read(&world, "sub-sari", &small, &narrowed).await.unwrap().len(), 3);
}

#[laravel::test(app = create)]
async fn a_filter_only_narrows_and_cannot_name_scope(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let filtered = |field: &str, condition: Condition| december().with(Filter::new(field, condition));
    let timur = Value::Int(world.timur as i64);

    // The other branch's people are not reached by asking for that branch.
    let rows = read(
        &world,
        "sub-cabang",
        &EMPLOYEES_ROSTER,
        &filtered("branch_id", Condition::Equals(timur.clone())),
    )
    .await
    .unwrap();
    assert!(rows.is_empty(), "{rows:?}");
    // Nor by listing both.
    let rows = read(
        &world,
        "sub-cabang",
        &EMPLOYEES_ROSTER,
        &filtered(
            "branch_id",
            Condition::OneOf(vec![timur, Value::Int(world.barat as i64)]),
        ),
    )
    .await
    .unwrap();
    assert_eq!(numbers(&rows), ["E-1", "E-2"]);

    // There is nowhere to name a tenant or a set of branches.
    for field in ["tenant_id", "branch_ids", "user_id"] {
        assert_eq!(
            read(
                &world,
                "sub-sari",
                &EMPLOYEES_ROSTER,
                &filtered(field, Condition::Equals(Value::Int(1)))
            )
            .await,
            Err(AnalyticsRefusal::UnknownField),
            "{field}"
        );
    }
    // A value of the wrong kind for the field.
    assert_eq!(
        read(
            &world,
            "sub-sari",
            &EMPLOYEES_ROSTER,
            &filtered("department", Condition::Equals(Value::Int(3)))
        )
        .await,
        Err(AnalyticsRefusal::BadFilter)
    );
}

#[laravel::test(app = create)]
async fn a_request_that_is_limited_stays_limited_whatever_the_reader_is(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let seen: HashSet<u64> = [world.dewi].into();
    let user = user("sub-sari").await;

    // HR reaches the company; the request they came on reaches one person.
    let rows = branch_access::within(Some(Arc::new(seen)), async {
        in_tenant("maju-jaya", async || {
            read_dataset::run(&ports(), &world.tenant, &user, &EMPLOYEES_ROSTER, &december()).await
        })
        .await
        .unwrap()
        .unwrap()
        .rows
    })
    .await;

    assert_eq!(numbers(&rows), ["E-1"]);
}

#[laravel::test(app = create)]
async fn another_tenant_isolation(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let other = create!(Tenant {
        sso_tenant_id: tenant_id("sentosa"),
        name: "sentosa",
    })
    .await
    .unwrap();
    // Their first employee has the id the first of Maju Jaya has.
    in_tenant("sentosa", async || {
        create!(Employee {
            tenant_id: other.id,
            employee_number: "S-1",
            full_name: "Orang Sentosa",
            status: EmployeeStatus::Active,
            hire_date: Some(day("2024-01-02")),
        })
        .await
        .unwrap();
    })
    .await;

    let rows = read(&world, "sub-sari", &EMPLOYEES_ROSTER, &december()).await.unwrap();

    assert_eq!(rows.len(), 8);
    assert!(!numbers(&rows).contains(&"S-1".to_owned()));
}

#[laravel::test(app = create)]
async fn rows_have_the_fields_their_dataset_names(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    super::dataset_isolation_tests::seed_everything(&world).await;

    for spec in datasets() {
        let rows = read(&world, "sub-sari", spec, &december()).await.unwrap();
        assert!(!rows.is_empty(), "{} has no row to check", spec.key);
        for row in &rows {
            assert_eq!(spec.mismatch(row), None, "{}", spec.key);
        }
    }
    assert_eq!(dataset("employees.roster"), Some(&EMPLOYEES_ROSTER));
    assert_eq!(dataset("employees.movements"), Some(&EMPLOYEES_MOVEMENTS));
    assert_eq!(dataset("attendance.monthly"), Some(&ATTENDANCE_MONTHLY));
    assert_eq!(dataset("leave.balances"), Some(&LEAVE_BALANCES));
    assert_eq!(dataset("leave.requests"), Some(&LEAVE_REQUESTS));
    assert_eq!(dataset("overtime.monthly"), Some(&OVERTIME_MONTHLY));
    for (key, spec) in [
        ("payroll.period_figures", &PAYROLL_PERIODS),
        ("payroll.person_figures", &PAYROLL_PEOPLE),
        ("ats.requisitions", &ATS_REQUISITIONS),
        ("ats.pipeline", &ATS_PIPELINE),
        ("performance.goal_progress", &PERFORMANCE_GOALS),
        ("performance.review_progress", &PERFORMANCE_REVIEWS),
        ("lms.enrollments", &LMS_ENROLLMENTS),
    ] {
        assert_eq!(dataset(key), Some(spec));
    }
    // What would show a simulation is not offered.
    assert_eq!(dataset("payroll.runs"), None);
}
