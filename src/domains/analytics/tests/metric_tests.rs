//! The figures: what each formula counts, what is hidden when it would single someone out, and what
//! a person is refused.

use laravel::testing::prelude::*;

use super::audience_tests::{day, user, world};
use crate::domains::analytics::infrastructure::postgres_certification_repository::PostgresCertificationRepository;
use crate::domains::analytics::infrastructure::postgres_settings_repository::PostgresSettingsRepository;
use crate::domains::analytics::{
    AnalyticsRefusal, Audience, CertState, Certification, CertificationRepository as _, Figure, MetricDefinition,
    MetricKey, Period, Reading, Row, Settings, SettingsRepository as _, Shown, Standing, Value, compute_metrics,
    definition, ports, suppress,
};
use crate::domains::employees::{browse_employees, ports as employees, report_turnover};
use crate::domains::organization::ports as organization;
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::{create, in_tenant, platform};

pub(super) fn december() -> Period {
    Period {
        from: day("2026-12-01"),
        to: day("2026-12-31"),
    }
}

/// A row of the roster, as the feed would give it, for the formulas that need no database.
fn person(id: i64, status: &str, joined: Option<&str>, left: Option<&str>) -> Row {
    let date = |text: Option<&str>| text.map_or(Value::Null, |text| Value::Date(day(text)));
    Row::new([
        ("employee_id", Value::Int(id)),
        ("number", Value::Text(format!("E-{id}"))),
        ("name", Value::Text(format!("Nama {id}"))),
        ("department", Value::Null),
        ("position", Value::Null),
        ("branch_id", Value::Null),
        ("branch", Value::Null),
        ("status", Value::Text(status.to_owned())),
        ("employment_type", Value::Null),
        ("joined_on", date(joined)),
        ("left_on", date(left)),
        ("gender", Value::Null),
        ("age", Value::Null),
        ("tenure_months", Value::Null),
    ])
}

fn describe(row: Row, gender: Option<&str>, age: Option<i64>, tenure: Option<i64>) -> Row {
    row.with(
        "gender",
        gender.map_or(Value::Null, |gender| Value::Text(gender.to_owned())),
    )
    .with("age", age.map_or(Value::Null, Value::Int))
    .with("tenure_months", tenure.map_or(Value::Null, Value::Int))
}

fn compute(key: MetricKey, rows: &[Row], threshold: u8) -> Reading {
    compute_metrics::compute(definition(key), rows, december(), threshold).unwrap()
}

#[test]
fn privacy_hides_cells_below_threshold() {
    let cells = [("a", 4), ("b", 9), ("c", 0), ("d", 5)];

    let shown: Vec<Shown> = suppress(cells, 5).into_iter().map(|cell| cell.people).collect();
    assert_eq!(
        shown,
        [Shown::Below(5), Shown::Exact(9), Shown::Exact(0), Shown::Exact(5)]
    );
    // The tenant lowered it to three: four is shown.
    let shown: Vec<Shown> = suppress(cells, 3).into_iter().map(|cell| cell.people).collect();
    assert_eq!(
        shown,
        [Shown::Exact(4), Shown::Exact(9), Shown::Exact(0), Shown::Exact(5)]
    );

    assert_eq!(Shown::Below(5).label(), "<5");
    assert_eq!(Shown::Exact(4).label(), "4");
}

#[test]
fn the_smallest_threshold_a_tenant_may_save_is_three() {
    for threshold in [0, 1, 2] {
        let settings = Settings {
            privacy_threshold: threshold,
            ..Settings::default()
        };
        assert_eq!(settings.check(), Err(AnalyticsRefusal::BadPrivacyThreshold));
    }
    let settings = Settings {
        privacy_threshold: 3,
        ..Settings::default()
    };
    assert_eq!(settings.check(), Ok(()));
}

#[test]
fn headcount_counts_who_works_on_the_last_day_and_no_one_else() {
    let rows = [
        person(1, "active", Some("2024-01-02"), None),
        person(2, "inactive", Some("2024-01-02"), None),
        // Left before the day, on the day itself (the first day they are no longer employed), and after it.
        person(3, "resigned", Some("2023-01-02"), Some("2026-11-15")),
        person(4, "terminated", Some("2023-01-02"), Some("2026-12-31")),
        person(5, "resigned", Some("2023-01-02"), Some("2027-01-15")),
        // Starts after the day; and gone with no day on record.
        person(6, "active", Some("2027-01-04"), None),
        person(7, "resigned", Some("2023-01-02"), None),
        person(8, "removed", Some("2023-01-02"), Some("2026-12-22")),
    ];

    assert_eq!(compute(MetricKey::Headcount, &rows, 1), Reading::Count(3));
}

#[test]
fn joiners_and_leavers_are_counted_by_the_day_in_the_period() {
    let rows = [
        person(1, "active", Some("2026-12-01"), None),
        person(2, "active", Some("2026-12-31"), None),
        person(3, "active", Some("2026-11-30"), None),
        person(4, "resigned", Some("2023-01-02"), Some("2026-12-05")),
        person(5, "terminated", Some("2023-01-02"), Some("2026-12-31")),
        person(6, "resigned", Some("2023-01-02"), Some("2026-11-30")),
    ];

    assert_eq!(compute(MetricKey::Joiners, &rows, 1), Reading::Count(2));
    assert_eq!(compute(MetricKey::Leavers, &rows, 1), Reading::Count(2));
}

#[test]
fn turnover_splits_resigned_and_terminated() {
    // Three worked on the 30th of November, two on the 31st of December, and two left.
    let rows = [
        person(1, "active", Some("2024-01-02"), None),
        person(2, "active", Some("2026-12-10"), None),
        person(3, "resigned", Some("2023-01-02"), Some("2026-12-05")),
        person(4, "terminated", Some("2023-01-02"), Some("2026-12-20")),
    ];

    // Two leavers on an average of two and a half.
    assert_eq!(compute(MetricKey::TurnoverRate, &rows, 1), Reading::Rate(80.0));
    assert_eq!(compute(MetricKey::TurnoverVoluntaryRate, &rows, 1), Reading::Rate(40.0));
    assert_eq!(
        compute(MetricKey::TurnoverInvoluntaryRate, &rows, 1),
        Reading::Rate(40.0)
    );
}

#[test]
fn a_deleted_record_counts_as_leaving_but_as_neither_kind() {
    let rows = [
        person(1, "active", Some("2024-01-02"), None),
        person(2, "removed", Some("2023-01-02"), Some("2026-12-22")),
    ];

    // As the turnover report has it: one of an average of one and a half.
    assert_eq!(compute(MetricKey::TurnoverRate, &rows, 1), Reading::Rate(66.7));
    assert_eq!(compute(MetricKey::TurnoverVoluntaryRate, &rows, 1), Reading::Rate(0.0));
    assert_eq!(
        compute(MetricKey::TurnoverInvoluntaryRate, &rows, 1),
        Reading::Rate(0.0)
    );
}

#[test]
fn the_split_of_a_handful_who_left_is_not_shown_but_the_total_is() {
    let rows = [
        person(1, "active", Some("2024-01-02"), None),
        person(2, "resigned", Some("2023-01-02"), Some("2026-12-05")),
        person(3, "terminated", Some("2023-01-02"), Some("2026-12-20")),
    ];

    assert!(matches!(compute(MetricKey::TurnoverRate, &rows, 5), Reading::Rate(_)));
    assert_eq!(
        compute(MetricKey::TurnoverVoluntaryRate, &rows, 5),
        Reading::Hidden { below: 5 }
    );
    assert_eq!(
        compute(MetricKey::TurnoverInvoluntaryRate, &rows, 5),
        Reading::Hidden { below: 5 }
    );
    // Nobody left: there is nobody to single out.
    let none = [person(1, "active", Some("2024-01-02"), None)];
    assert_eq!(compute(MetricKey::TurnoverVoluntaryRate, &none, 5), Reading::Rate(0.0));
}

#[test]
fn demographics_are_cells_and_the_small_ones_are_hidden() {
    let rows = [
        describe(
            person(1, "active", Some("2020-01-02"), None),
            Some("female"),
            Some(31),
            Some(83),
        ),
        describe(
            person(2, "active", Some("2020-01-02"), None),
            Some("female"),
            Some(38),
            Some(83),
        ),
        describe(
            person(3, "active", Some("2025-06-02"), None),
            Some("male"),
            Some(52),
            Some(18),
        ),
        describe(person(4, "active", Some("2025-06-02"), None), None, None, None),
        // Left: not part of the composition of the last day.
        describe(
            person(5, "resigned", Some("2020-01-02"), Some("2026-06-01")),
            Some("male"),
            Some(40),
            Some(65),
        ),
    ];

    let Reading::Breakdown(cells) = compute(MetricKey::WorkforceDemographics, &rows, 2) else {
        panic!("a breakdown");
    };
    let people = |dimension: &str, key: &str| {
        cells
            .iter()
            .find(|cell| cell.dimension == dimension && cell.key == key)
            .map(|cell| cell.people)
    };
    assert_eq!(people("gender", "female"), Some(Shown::Exact(2)));
    assert_eq!(people("gender", "male"), Some(Shown::Below(2)));
    assert_eq!(people("gender", "unknown"), Some(Shown::Below(2)));
    assert_eq!(people("age_group", "25_34"), Some(Shown::Below(2)));
    assert_eq!(people("age_group", "35_44"), Some(Shown::Below(2)));
    assert_eq!(people("tenure", "5_10"), Some(Shown::Exact(2)));
    assert_eq!(people("tenure", "1_3"), Some(Shown::Below(2)));
    // Nobody is in the group, so nobody is singled out.
    assert_eq!(people("age_group", "55_plus"), Some(Shown::Exact(0)));
}

#[test]
fn a_metric_whose_dataset_nobody_publishes_is_not_computed_from_whatever_rows_there_are() {
    let rows = [person(1, "active", Some("2024-01-02"), None)];
    let unknown = MetricDefinition {
        dataset: "nowhere.at_all",
        ..*definition(MetricKey::Headcount)
    };

    assert_eq!(
        compute_metrics::compute(&unknown, &rows, december(), 5),
        Err(AnalyticsRefusal::NotComputable)
    );
}

pub(super) async fn figure(
    world: &super::audience_tests::World,
    sub: &str,
    key: MetricKey,
    period: Period,
) -> Result<Figure, AnalyticsRefusal> {
    let user = user(sub).await;
    in_tenant("maju-jaya", async || {
        compute_metrics::run(&ports(), &world.tenant, &user, key, period).await
    })
    .await
    .unwrap()
}

pub(super) fn certified(key: MetricKey) -> Certification {
    Certification {
        key,
        version: definition(key).version,
        state: CertState::Certified,
        owner_sub: Some("sub-sari".to_owned()),
        certified_by_sub: Some("sub-budi".to_owned()),
        certified_at: None,
        validation_note: "Cocok dengan angka pembukuan".to_owned(),
    }
}

#[laravel::test(app = create)]
async fn headcount_is_the_count_the_employee_list_gives(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let scope = TenantScope::of(&world.tenant);
    let today = Period {
        from: day("2026-12-01"),
        to: day("2026-12-14"),
    };

    let figure = figure(&world, "sub-sari", MetricKey::Headcount, today).await.unwrap();

    let counts = in_tenant("maju-jaya", async || {
        browse_employees::status_counts(&employees(), scope).await.unwrap()
    })
    .await;
    // Taken on and not started, left and resigned are all in the table, and none of them is a head.
    assert_eq!((counts.incoming, counts.terminated, counts.resigned), (1, 1, 2));
    assert_eq!(figure.reading, Reading::Count(counts.active + counts.inactive));
    assert_eq!(figure.reading, Reading::Count(5));
}

#[laravel::test(app = create)]
async fn turnover_matches_the_turnover_report(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let scope = TenantScope::of(&world.tenant);

    let figure = figure(&world, "sub-sari", MetricKey::TurnoverRate, december())
        .await
        .unwrap();

    let months = in_tenant("maju-jaya", async || {
        report_turnover::run(&organization(), scope, day("2026-12-14"))
            .await
            .unwrap()
    })
    .await;
    let reported = months.last().unwrap();
    assert_eq!(reported.month, "2026-12");
    assert_eq!(figure.reading, Reading::Rate(reported.rate));
    // Two left; six worked at the end of November and five at the end of December.
    assert_eq!(figure.reading, Reading::Rate(36.4));
}

#[laravel::test(app = create)]
async fn the_split_of_two_leavers_is_hidden_in_a_tenant_that_asks_for_five_or_three(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;

    for threshold in [5, 3] {
        in_tenant("maju-jaya", async || {
            let settings = Settings {
                privacy_threshold: threshold,
                ..Settings::default()
            };
            PostgresSettingsRepository
                .save(TenantScope::of(&world.tenant), &settings)
                .await
                .unwrap();
        })
        .await;

        let figure = figure(&world, "sub-sari", MetricKey::TurnoverVoluntaryRate, december())
            .await
            .unwrap();
        assert_eq!(figure.reading, Reading::Hidden { below: threshold });
    }
}

#[laravel::test(app = create)]
async fn a_metric_narrower_than_the_viewer_is_refused_and_the_others_are_counted_in_their_view(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;

    // Eko leads a team: turnover is for a department or wider.
    assert_eq!(
        figure(&world, "sub-eko", MetricKey::TurnoverRate, december())
            .await
            .map(|figure| figure.reading),
        Err(AnalyticsRefusal::BeyondScope)
    );
    let team = figure(&world, "sub-eko", MetricKey::Headcount, december())
        .await
        .unwrap();
    assert_eq!(team.audience, Audience::Team);
    assert_eq!(team.reading, Reading::Count(1));
    // Dewi heads a department of three, and none of them has left.
    let department = figure(&world, "sub-dewi", MetricKey::TurnoverRate, december())
        .await
        .unwrap();
    assert_eq!(department.audience, Audience::Department);
    assert_eq!(department.reading, Reading::Rate(0.0));
    // A person without analytics.view reads nothing.
    assert_eq!(
        figure(&world, "sub-budi", MetricKey::Headcount, december())
            .await
            .map(|figure| figure.reading),
        Err(AnalyticsRefusal::NotAllowed)
    );
}

#[laravel::test(app = create)]
async fn a_legal_metric_is_not_a_figure_until_it_is_certified(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let scope = TenantScope::of(&world.tenant);

    assert_eq!(
        figure(&world, "sub-sari", MetricKey::WorkforceDemographics, december())
            .await
            .map(|figure| figure.reading),
        Err(AnalyticsRefusal::NotCertified)
    );

    in_tenant("maju-jaya", async || {
        PostgresCertificationRepository
            .save(scope, &certified(MetricKey::WorkforceDemographics))
            .await
            .unwrap();
        let settings = Settings {
            privacy_threshold: 3,
            ..Settings::default()
        };
        PostgresSettingsRepository.save(scope, &settings).await.unwrap();
    })
    .await;
    let shown = figure(&world, "sub-sari", MetricKey::WorkforceDemographics, december())
        .await
        .unwrap();

    assert_eq!(shown.standing, Standing::Official);
    let Reading::Breakdown(cells) = shown.reading else {
        panic!("a breakdown");
    };
    let gender = |key: &str| {
        cells
            .iter()
            .find(|cell| cell.dimension == "gender" && cell.key == key)
            .map(|cell| cell.people)
    };
    // Three women and two men worked at the end of December: three is shown at the tenant's three.
    assert_eq!(gender("female"), Some(Shown::Exact(3)));
    assert_eq!(gender("male"), Some(Shown::Below(3)));
}

#[laravel::test(app = create)]
async fn a_figure_says_where_it_was_read_and_how_far_it_stands_certified(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let scope = TenantScope::of(&world.tenant);

    let before = figure(&world, "sub-sari", MetricKey::Headcount, december())
        .await
        .unwrap();
    assert_eq!(before.standing, Standing::Unofficial);
    assert_eq!(before.version, 1);
    assert_eq!(before.lineage.dataset, "employees.roster");
    assert_eq!(before.lineage.rows, 8);
    assert_eq!(before.lineage.metric_versions, [(MetricKey::Headcount, 1)]);
    assert_eq!(before.lineage.snapshot, None);
    assert_eq!(before.period, december());

    in_tenant("maju-jaya", async || {
        PostgresCertificationRepository
            .save(scope, &certified(MetricKey::Headcount))
            .await
            .unwrap();
    })
    .await;
    let after = figure(&world, "sub-sari", MetricKey::Headcount, december())
        .await
        .unwrap();
    assert_eq!(after.standing, Standing::Official);
    assert_eq!(after.reading, before.reading);
}
