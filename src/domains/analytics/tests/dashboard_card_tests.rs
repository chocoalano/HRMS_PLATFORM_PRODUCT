//! The cards of the executive dashboard: who is shown which, that their numbers are the numbers of a
//! report, what is labelled and what is hidden, what is kept for five minutes and for whom, how a
//! breakdown hides the small, and that one metric breaking does not break the rest.

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

use super::attendance_metric_tests::{seed_attendance, seed_day};
use super::audience_tests::{HR_VIEW, World, day, user, world};
use super::dataset_isolation_tests::seed_everything;
use super::metric_tests::certified;
use super::run_tests::{Feeding, saved, spec, wired};
use crate::domains::analytics::application::services::build_dashboard::{
    Board, Card, Detail, Earlier, Measure, State, Unit, board, cache_key, cards, detail,
};
use crate::domains::analytics::domain::dashboard::{
    Comparison, chosen, comparison_of, current_and_previous, earlier_period, earlier_than, metrics_of, month_so_far,
    months, offered, period_read,
};
use crate::domains::analytics::infrastructure::postgres_certification_repository::PostgresCertificationRepository;
use crate::domains::analytics::infrastructure::postgres_settings_repository::PostgresSettingsRepository;
use crate::domains::analytics::{
    AggregateFn, Aggregation, AnalyticsRefusal, Audience, CertificationRepository as _, MetricKey, Period, Persona,
    Reading, RunParams, RunPeriod, RunReport, Settings, SettingsRepository as _, Shown, Standing, Table, Value,
    compute_metrics, definition, ports, run_reports,
};
use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::{Person, employee, joins};
use crate::testing::fixtures::{in_tenant, platform, tenant_id};

const DIRECTOR: &str = "sub-direktur";

/// The company of the other tests, and a director who sees all of it without the records of people.
async fn company(app: &Application, platform: &sso_sas::testing::FakePlatform) -> World {
    let world = world(app, platform).await;
    joins(platform, DIRECTOR, "Direktur");
    Person::with(
        app,
        platform,
        DIRECTOR,
        &[permission::ANALYTICS_VIEW, permission::ANALYTICS_EXPORT],
    )
    .await;

    world
}

async fn board_of(
    world: &World,
    sub: &str,
    works_with_people: bool,
    asked: Option<Persona>,
) -> Result<Board, AnalyticsRefusal> {
    let reader = user(sub).await;
    in_tenant("maju-jaya", async || {
        board(&ports(), &world.tenant, &reader, works_with_people, asked).await
    })
    .await
    .unwrap()
}

async fn cards_of(world: &World, sub: &str, persona: Persona) -> Result<Vec<Card>, AnalyticsRefusal> {
    let reader = user(sub).await;
    in_tenant("maju-jaya", async || {
        cards(&ports(), &world.tenant, &reader, persona).await
    })
    .await
    .unwrap()
}

async fn detail_of(world: &World, sub: &str, key: MetricKey) -> Result<Detail, AnalyticsRefusal> {
    let reader = user(sub).await;
    in_tenant("maju-jaya", async || {
        detail(&ports(), &world.tenant, &reader, key).await
    })
    .await
    .unwrap()
}

fn names(cards: &[Card]) -> Vec<&str> {
    cards.iter().map(|card| card.metric.as_str()).collect()
}

fn card(cards: &[Card], key: MetricKey) -> &Card {
    cards
        .iter()
        .find(|card| card.metric == key.as_str())
        .unwrap_or_else(|| panic!("no card for {}", key.as_str()))
}

fn number(card: &Card) -> f64 {
    match &card.figure.as_ref().expect("a figure").value {
        Measure::Number { value, .. } => *value,
        other => panic!("a number, not {other:?}"),
    }
}

async fn threshold(world: &World, people: u8) {
    let scope = TenantScope::of(&world.tenant);
    in_tenant("maju-jaya", async || {
        let settings = Settings {
            privacy_threshold: people,
            ..Settings::default()
        };
        PostgresSettingsRepository.save(scope, &settings).await.unwrap();
    })
    .await;
}

async fn certify(world: &World, key: MetricKey) {
    let scope = TenantScope::of(&world.tenant);
    in_tenant("maju-jaya", async || {
        PostgresCertificationRepository
            .save(scope, &certified(key))
            .await
            .unwrap();
    })
    .await;
}

/// What a report of sums by month, made by Sari over the days, comes to.
async fn report_sums(world: &World, period: Period, dataset: &str, fields: &[&str]) -> Table {
    let mut sums = spec(dataset, &[]);
    sums.group_by = vec!["month".to_owned()];
    sums.aggregates = fields
        .iter()
        .map(|field| Aggregation {
            function: AggregateFn::Sum,
            field: Some((*field).to_owned()),
        })
        .collect();
    let report = saved(world, "sub-sari", sums).await;
    let actor = user("sub-sari").await;

    in_tenant("maju-jaya", async || {
        run_reports::preview(
            &ports(),
            &world.tenant,
            &actor,
            RunReport {
                report_id: report.definition.public_id.clone(),
                version: None,
                params: RunParams {
                    period: Some(RunPeriod {
                        from: period.from,
                        to: period.to,
                    }),
                    filters: Vec::new(),
                },
                purpose: None,
            },
        )
        .await
        .unwrap()
        .unwrap()
        .table
    })
    .await
}

// What needs no database.

#[test]
fn a_view_is_offered_the_personas_it_reaches_and_never_more() {
    assert_eq!(offered(Audience::Company, true), [Persona::Hr, Persona::Executive]);
    assert_eq!(offered(Audience::Company, false), [Persona::Executive]);
    assert_eq!(offered(Audience::Branches, true), [Persona::Hr, Persona::Executive]);
    assert_eq!(offered(Audience::Department, true), [Persona::Manager]);
    assert_eq!(offered(Audience::Team, false), [Persona::Manager]);
    assert!(offered(Audience::Own, true).is_empty());

    let own = offered(Audience::Team, false);
    assert_eq!(
        chosen(&own, Some(Persona::Executive)),
        Some(Persona::Manager),
        "asking for a persona the view is not offered changes nothing"
    );
    assert_eq!(
        chosen(&offered(Audience::Company, true), Some(Persona::Executive)),
        Some(Persona::Executive)
    );
    assert_eq!(chosen(&[], Some(Persona::Hr)), None);
}

#[test]
fn every_persona_names_only_metrics_of_the_catalog_once() {
    for persona in [Persona::Executive, Persona::Hr, Persona::Manager] {
        let keys = metrics_of(persona);
        let mut seen = std::collections::HashSet::new();

        assert!(!keys.is_empty());
        assert!(keys.iter().all(|key| seen.insert(*key)), "{persona:?} repeats a metric");
    }
    // The executive reads what the HR officer reads, and no more.
    let hr = metrics_of(Persona::Hr);
    assert!(metrics_of(Persona::Executive).iter().all(|key| hr.contains(key)));
}

#[test]
fn a_proportion_of_attendance_is_set_against_the_whole_of_last_month_and_nothing_that_grows_with_the_days_is() {
    use crate::domains::analytics::Aggregate;

    let whole: Vec<MetricKey> = MetricKey::ALL
        .into_iter()
        .filter(|key| comparison_of(*key) == Comparison::LastFullMonth)
        .collect();
    assert_eq!(whole, [MetricKey::LateRate, MetricKey::AbsenceRate]);

    for key in MetricKey::ALL {
        let one = definition(key);
        // A count or a sum of a month so far set against a whole month reads as a fall that is not one.
        if matches!(one.aggregate, Aggregate::Count | Aggregate::Sum) {
            assert_eq!(comparison_of(key), Comparison::SameDays, "{}", key.as_str());
        }
        // And what is set against the whole month is a ratio, from the dataset of attendance.
        if comparison_of(key) == Comparison::LastFullMonth {
            assert_eq!(one.aggregate, Aggregate::Ratio, "{}", key.as_str());
            assert_eq!(one.dataset, "attendance.monthly", "{}", key.as_str());
        }
    }
    // The turnover is a rate per period: half a month of it is not set against a whole one.
    assert_eq!(comparison_of(MetricKey::TurnoverRate), Comparison::SameDays);
}

#[test]
fn the_whole_of_last_month_is_a_calendar_month_whatever_the_day_it_is_read() {
    let whole = |today: &str| {
        let period = earlier_period(day(today), Comparison::LastFullMonth);

        (period.from, period.to)
    };
    // The day of the month does not matter, only the month.
    for today in ["2026-12-01", "2026-12-14", "2026-12-31"] {
        assert_eq!(whole(today), (day("2026-11-01"), day("2026-11-30")), "{today}");
    }
    assert_eq!(whole("2027-01-05"), (day("2026-12-01"), day("2026-12-31")));
    assert_eq!(whole("2026-03-31"), (day("2026-02-01"), day("2026-02-28")));
    assert_eq!(whole("2028-03-31"), (day("2028-02-01"), day("2028-02-29")));
    // And the same days are what they always were.
    let same = earlier_period(day("2026-12-14"), Comparison::SameDays);
    assert_eq!((same.from, same.to), (day("2026-11-01"), day("2026-11-14")));
}

#[test]
fn a_proportion_of_days_reads_only_the_days_that_are_over_and_the_rest_read_to_today() {
    let read = |key: MetricKey, today: &str| {
        let period = period_read(key, day(today));

        (period.from, period.to)
    };
    // The attendance rates are of days that are over: yesterday is the last of them, at any hour.
    for key in [MetricKey::AbsenceRate, MetricKey::LateRate] {
        assert_eq!(
            read(key, "2026-12-14"),
            (day("2026-12-01"), day("2026-12-13")),
            "{}",
            key.as_str()
        );
        assert_eq!(
            read(key, "2026-12-02"),
            (day("2026-12-01"), day("2026-12-01")),
            "{}",
            key.as_str()
        );
        assert_eq!(
            month_so_far(key, day("2026-12-01")),
            None,
            "{}: no day of the month is over on its first",
            key.as_str()
        );
        // So the month before is read in full, and set against the one before that.
        assert_eq!(
            read(key, "2026-12-01"),
            (day("2026-11-01"), day("2026-11-30")),
            "{}",
            key.as_str()
        );
        assert_eq!(
            read(key, "2027-01-01"),
            (day("2026-12-01"), day("2026-12-31")),
            "{}",
            key.as_str()
        );
        assert_eq!(
            read(key, "2026-03-01"),
            (day("2026-02-01"), day("2026-02-28")),
            "{}",
            key.as_str()
        );
    }
    // What grows with the days is read to today, the first day included.
    for key in [MetricKey::Headcount, MetricKey::OvertimeHours, MetricKey::TurnoverRate] {
        assert_eq!(
            read(key, "2026-12-14"),
            (day("2026-12-01"), day("2026-12-14")),
            "{}",
            key.as_str()
        );
        assert_eq!(
            read(key, "2026-12-01"),
            (day("2026-12-01"), day("2026-12-01")),
            "{}",
            key.as_str()
        );
    }
}

#[test]
fn what_a_card_is_set_against_follows_the_days_it_reads() {
    let against = |key: MetricKey, today: &str| {
        let period = earlier_than(period_read(key, day(today)), comparison_of(key));

        (period.from, period.to)
    };
    // Read in the month, the whole month before; read on the first, the month before that.
    assert_eq!(
        against(MetricKey::AbsenceRate, "2026-12-14"),
        (day("2026-11-01"), day("2026-11-30"))
    );
    assert_eq!(
        against(MetricKey::AbsenceRate, "2026-12-01"),
        (day("2026-10-01"), day("2026-10-31"))
    );
    assert_eq!(
        against(MetricKey::LateRate, "2027-01-01"),
        (day("2026-11-01"), day("2026-11-30"))
    );
    // The same days are the same days, on the first as on any day.
    assert_eq!(
        against(MetricKey::Headcount, "2026-12-14"),
        (day("2026-11-01"), day("2026-11-14"))
    );
    assert_eq!(
        against(MetricKey::Headcount, "2026-12-01"),
        (day("2026-11-01"), day("2026-11-01"))
    );
}

#[test]
fn the_days_are_this_month_so_far_the_same_days_before_and_twelve_months() {
    let (now, before) = current_and_previous(day("2026-12-14"));
    assert_eq!((now.from, now.to), (day("2026-12-01"), day("2026-12-14")));
    assert_eq!((before.from, before.to), (day("2026-11-01"), day("2026-11-14")));

    // The day the month before does not have is its last.
    let (_, short) = current_and_previous(day("2026-03-31"));
    assert_eq!((short.from, short.to), (day("2026-02-01"), day("2026-02-28")));
    let (new_year, last_year) = current_and_previous(day("2027-01-05"));
    assert_eq!(new_year.from, day("2027-01-01"));
    assert_eq!((last_year.from, last_year.to), (day("2026-12-01"), day("2026-12-05")));

    let twelve = months(day("2026-12-14"));
    assert_eq!(twelve.len(), 12);
    assert_eq!(twelve[0].label(), "2026-01");
    assert_eq!(twelve[0].period.to, day("2026-01-31"));
    assert_eq!(twelve[10].period.to, day("2026-11-30"));
    assert_eq!(twelve[11].label(), "2026-12");
    assert_eq!(twelve[11].period, now, "the month in progress is read as far as today");
    assert_eq!(months(day("2026-02-10"))[0].label(), "2025-03");
}

#[test]
fn what_a_reading_says_is_a_number_a_bar_or_nothing() {
    assert_eq!(
        Measure::of(&Reading::Rate(36.4)),
        Measure::Number {
            value: 36.4,
            unit: Unit::Percent
        }
    );
    assert_eq!(Measure::of(&Reading::Elapsed(None)), Measure::Empty);
    assert_eq!(Measure::of(&Reading::Variance(None)), Measure::Empty);
    assert_eq!(Measure::of(&Reading::Hidden { below: 5 }), Measure::Hidden { below: 5 });
    assert_eq!(Measure::of(&Reading::Hidden { below: 5 }).headline(), None);
    assert_eq!(Measure::of(&Reading::Money(1_500_000)).headline(), Some(1_500_000.0));
}

#[test]
fn what_is_kept_is_kept_under_the_tenant_the_metric_the_view_and_the_day() {
    let one = definition(MetricKey::Headcount);
    let key = |tenant: &str, standing, threshold, view: &str, today: &str| {
        cache_key(tenant, one, standing, threshold, view, day(today))
    };
    let base = key("a", Standing::Official, 5, "company:all", "2026-12-14");

    assert_ne!(base, key("b", Standing::Official, 5, "company:all", "2026-12-14"));
    assert_ne!(base, key("a", Standing::Unofficial, 5, "company:all", "2026-12-14"));
    assert_ne!(base, key("a", Standing::Official, 3, "company:all", "2026-12-14"));
    assert_ne!(base, key("a", Standing::Official, 5, "branches:2:ab", "2026-12-14"));
    assert_ne!(base, key("a", Standing::Official, 5, "company:all", "2026-12-15"));
    assert_ne!(
        base,
        cache_key(
            "a",
            definition(MetricKey::Leavers),
            Standing::Official,
            5,
            "company:all",
            day("2026-12-14")
        )
    );
}

// What the database needs.

#[laravel::test(app = crate::testing::fixtures::create)]
async fn dashboard_cards_depend_on_permission_and_audience(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = company(&app, &platform).await;

    // HR sees the company, and works with the records of people.
    let hr = board_of(&world, "sub-sari", true, None).await.unwrap();
    assert_eq!(hr.persona, Some(Persona::Hr));
    assert_eq!(hr.audience, Audience::Company);
    assert_eq!(hr.offered, [Persona::Hr, Persona::Executive]);
    let hr_cards = cards_of(&world, "sub-sari", Persona::Hr).await.unwrap();
    // Money and the law are not there until the tenant certifies them.
    assert_eq!(
        names(&hr_cards),
        [
            "headcount",
            "joiners",
            "leavers",
            "turnover_rate",
            "late_rate",
            "absence_rate",
            "overtime_hours",
            "leave_days_taken",
            "leave_balance_days",
            "goal_completion",
            "review_completion",
            "course_completion_rate",
            "learning_hours",
            "time_to_hire",
            "offer_acceptance_rate",
            "funnel_conversion",
        ]
    );

    // The executive sees the company without the records of people, and is not offered HR's cards.
    let executive = board_of(&world, DIRECTOR, false, Some(Persona::Hr)).await.unwrap();
    assert_eq!(executive.persona, Some(Persona::Executive));
    assert_eq!(executive.offered, [Persona::Executive]);
    assert_eq!(
        names(&cards_of(&world, DIRECTOR, Persona::Executive).await.unwrap()),
        [
            "headcount",
            "turnover_rate",
            "late_rate",
            "absence_rate",
            "overtime_hours",
            "time_to_hire",
            "offer_acceptance_rate",
        ]
    );

    // A department head sees the department; a manager the team, whose figures need no wider view.
    let head = board_of(&world, "sub-dewi", false, None).await.unwrap();
    assert_eq!(
        (head.persona, head.audience),
        (Some(Persona::Manager), Audience::Department)
    );
    assert_eq!(
        names(&cards_of(&world, "sub-dewi", Persona::Manager).await.unwrap()),
        [
            "headcount",
            "turnover_rate",
            "late_rate",
            "absence_rate",
            "overtime_hours",
            "leave_days_taken",
            "goal_completion",
            "review_completion",
            "course_completion_rate",
            "learning_hours",
        ]
    );
    let manager = board_of(&world, "sub-eko", false, None).await.unwrap();
    assert_eq!(
        (manager.persona, manager.audience),
        (Some(Persona::Manager), Audience::Team)
    );
    let team = cards_of(&world, "sub-eko", Persona::Manager).await.unwrap();
    assert!(
        !names(&team).contains(&"turnover_rate"),
        "turnover is for a department or wider"
    );
    assert_eq!(team.len(), 9);

    // Someone limited to a branch is never shown what only the company can say.
    let branch = cards_of(&world, "sub-cabang", Persona::Hr).await.unwrap();
    for company_wide in ["time_to_hire", "offer_acceptance_rate", "funnel_conversion"] {
        assert!(!names(&branch).contains(&company_wide), "{company_wide}");
    }
    assert!(names(&branch).contains(&"headcount"));

    // An ordinary employee, who may look and has no one to look at, has no card at all, whatever persona
    // they ask for; and someone who may not look is told so.
    let plain = board_of(&world, "sub-tamu", false, Some(Persona::Hr)).await.unwrap();
    assert_eq!((plain.persona, plain.audience), (None, Audience::Own));
    assert!(plain.offered.is_empty());
    for persona in [Persona::Executive, Persona::Hr, Persona::Manager] {
        assert!(cards_of(&world, "sub-tamu", persona).await.unwrap().is_empty());
    }
    assert!(matches!(
        board_of(&world, "sub-budi", true, None).await,
        Err(AnalyticsRefusal::NotAllowed)
    ));
    assert!(matches!(
        cards_of(&world, "sub-budi", Persona::Hr).await,
        Err(AnalyticsRefusal::NotAllowed)
    ));
    // Asking for the cards of a persona that is not theirs does not widen what a manager sees: each card
    // still has to be within their view.
    let widened = cards_of(&world, "sub-eko", Persona::Hr).await.unwrap();
    for company_only in [
        "turnover_rate",
        "time_to_hire",
        "offer_acceptance_rate",
        "funnel_conversion",
    ] {
        assert!(!names(&widened).contains(&company_only), "{company_only}");
    }
    assert_eq!(number(card(&widened, MetricKey::Headcount)), 1.0);
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn dashboard_numbers_equal_report_numbers(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = company(&app, &platform).await;
    seed_everything(&world).await;
    threshold(&world, 3).await;
    let shown = cards_of(&world, "sub-sari", Persona::Hr).await.unwrap();
    let (period, _) = current_and_previous(day("2026-12-14"));

    // Every card is the figure the metrics give for the same days, as the reports read it.
    let reader = user("sub-sari").await;
    for card in shown.iter().filter(|card| card.state == State::Ready) {
        let key = MetricKey::parse(&card.metric).unwrap();
        let figure = in_tenant("maju-jaya", async || {
            compute_metrics::run(&ports(), &world.tenant, &reader, key, period)
                .await
                .unwrap()
                .unwrap()
        })
        .await;
        let readout = card.figure.as_ref().unwrap();

        assert_eq!(readout.value, Measure::of(&figure.reading), "{}", card.metric);
        assert_eq!(readout.source.dataset, figure.lineage.dataset, "{}", card.metric);
        assert_eq!(readout.source.rows, figure.lineage.rows, "{}", card.metric);
        assert_eq!(readout.as_of, figure.lineage.as_of.to_string(), "{}", card.metric);
    }
    assert!(shown.iter().all(|card| card.state == State::Ready));

    // And it is the figure that a report of the same dataset gives, made by the person.
    let sum = |table: &Table, column: &str| -> i64 {
        let at = table.columns.iter().position(|name| name == column).expect("a column");
        match &table.rows[0][at] {
            Value::Int(sum) => *sum,
            other => panic!("a sum, not {other:?}"),
        }
    };

    let overtime = report_sums(&world, period, "overtime.monthly", &["minutes"]).await;
    let minutes = sum(&overtime, "sum_minutes");
    assert!(minutes > 0, "there is overtime to compare");
    assert_eq!(
        number(card(&shown, MetricKey::OvertimeHours)),
        (minutes as f64 / 60.0 * 100.0).round() / 100.0
    );

    let attendance = report_sums(
        &world,
        period,
        "attendance.monthly",
        &["late_days", "present_days", "absent_days", "scheduled_days"],
    )
    .await;
    let percent = |part: i64, whole: i64| (part as f64 * 1000.0 / whole as f64).round() / 10.0;
    assert_eq!(
        number(card(&shown, MetricKey::LateRate)),
        percent(sum(&attendance, "sum_late_days"), sum(&attendance, "sum_present_days"))
    );
    assert_eq!(
        number(card(&shown, MetricKey::AbsenceRate)),
        percent(
            sum(&attendance, "sum_absent_days"),
            sum(&attendance, "sum_scheduled_days")
        )
    );
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn uncertified_operational_metric_is_labelled_and_payroll_is_hidden(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = company(&app, &platform).await;

    let before = cards_of(&world, "sub-sari", Persona::Hr).await.unwrap();
    // An operational figure is shown, and says it is not certified.
    let headcount = card(&before, MetricKey::Headcount);
    assert!(!headcount.certified);
    assert_eq!(headcount.state, State::Ready);
    assert_eq!(number(headcount), 5.0);
    // Money and the law have no card, for anyone, however they ask.
    for hidden in [
        "payroll_variance",
        "payroll_gross_total",
        "overtime_cost",
        "workforce_demographics",
    ] {
        assert!(
            !names(&before).contains(&hidden),
            "{hidden} is shown before it is certified"
        );
    }
    assert!(!names(&cards_of(&world, DIRECTOR, Persona::Executive).await.unwrap()).contains(&"payroll_variance"));
    assert!(matches!(
        detail_of(&world, "sub-sari", MetricKey::PayrollVariance).await,
        Err(AnalyticsRefusal::NotCertified)
    ));

    // Certified, they are there at once, with the version they were certified at.
    certify(&world, MetricKey::PayrollVariance).await;
    certify(&world, MetricKey::WorkforceDemographics).await;
    certify(&world, MetricKey::Headcount).await;
    let after = cards_of(&world, "sub-sari", Persona::Hr).await.unwrap();

    let headcount = card(&after, MetricKey::Headcount);
    assert!(headcount.certified);
    assert_eq!((headcount.version, headcount.class.as_str()), (1, "operational"));
    let variance = card(&after, MetricKey::PayrollVariance);
    assert!(variance.certified);
    assert_eq!(variance.class, "payroll");
    // No payroll period was locked, so there is nothing to say yet, and it says so.
    assert_eq!(variance.figure.as_ref().unwrap().value, Measure::Empty);
    assert!(names(&after).contains(&"workforce_demographics"));
    assert!(
        !names(&after).contains(&"overtime_cost"),
        "the one still uncertified stays away"
    );

    // A metric the tenant put away is not shown, whatever its class.
    in_tenant("maju-jaya", async || {
        let mut row = certified(MetricKey::Headcount);
        row.state = crate::domains::analytics::CertState::Retired;
        PostgresCertificationRepository
            .save(TenantScope::of(&world.tenant), &row)
            .await
            .unwrap();
    })
    .await;
    assert!(!names(&cards_of(&world, "sub-sari", Persona::Hr).await.unwrap()).contains(&"headcount"));
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn a_card_carries_trend_comparison_version_when_it_was_read_and_where_from(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = company(&app, &platform).await;

    let shown = cards_of(&world, "sub-sari", Persona::Hr).await.unwrap();
    let headcount = card(&shown, MetricKey::Headcount);
    let readout = headcount.figure.as_ref().unwrap();

    assert_eq!(
        (readout.period.from.as_str(), readout.period.to.as_str()),
        ("2026-12-01", "2026-12-14")
    );
    assert_eq!(headcount.version, 1);
    assert_eq!(readout.source.dataset, "employees.roster");
    assert_eq!(readout.source.rows, 8);
    assert_eq!(readout.source.snapshot, None);
    assert!(readout.as_of.starts_with("2026-12-14T03:00"), "{}", readout.as_of);
    // Twelve months, oldest first, the last of them the number in the card.
    assert_eq!(readout.trend.len(), 12);
    assert_eq!(readout.trend[0].month, "2026-01");
    assert_eq!(readout.trend[11].month, "2026-12");
    assert_eq!(readout.trend[11].value, Some(5.0));
    // Joined in December, left in December: the month before had one more or one less, as the roster says.
    let earlier = readout.earlier.as_ref().expect("the same days of the month before");
    assert_eq!(
        (earlier.period.from.as_str(), earlier.period.to.as_str()),
        ("2026-11-01", "2026-11-14")
    );
    let before = match earlier.value {
        Measure::Number { value, .. } => value,
        ref other => panic!("{other:?}"),
    };
    let change = readout.change.as_ref().expect("a change");
    assert_eq!(change.amount, 5.0 - before);
    assert_eq!(readout.trend[10].value, readout.trend[10].value);
}

/// The company of the other tests with attendance: December the 7th and 8th, and three days of November,
/// in which two are away on the 10th and four on the 24th.
async fn with_attendance(app: &Application, platform: &sso_sas::testing::FakePlatform) -> World {
    let world = company(app, platform).await;
    seed_attendance(&world).await;
    seed_day(&world, "2026-11-09", &[]).await;
    seed_day(&world, "2026-11-10", &[world.eko, world.gita]).await;
    seed_day(&world, "2026-11-24", &[world.eko, world.gita, world.hana, world.iwan]).await;

    world
}

fn earlier_of(card: &Card) -> &Earlier {
    card.figure.as_ref().unwrap().earlier.as_ref().expect("an earlier")
}

fn percent(measure: &Measure) -> f64 {
    match measure {
        Measure::Number {
            value,
            unit: Unit::Percent,
        } => *value,
        other => panic!("a percent, not {other:?}"),
    }
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn the_attendance_cards_are_set_against_the_whole_of_last_month_and_the_others_against_the_same_days(
    app: Application,
) {
    let platform = platform();
    let _fake = platform.serve();
    let world = with_attendance(&app, &platform).await;

    let shown = cards_of(&world, "sub-sari", Persona::Hr).await.unwrap();

    // November has 24 shifts, 6 of them missed: a quarter. The same days, the 1st to the 14th, held 16 and 2.
    let absence = card(&shown, MetricKey::AbsenceRate);
    let earlier = earlier_of(absence);
    assert_eq!(earlier.basis, Comparison::LastFullMonth);
    assert_eq!(
        (earlier.period.from.as_str(), earlier.period.to.as_str()),
        ("2026-11-01", "2026-11-30")
    );
    assert_eq!(percent(&earlier.value), 25.0);
    assert_eq!(percent(&absence.figure.as_ref().unwrap().value), 6.3);
    assert_eq!(absence.figure.as_ref().unwrap().change.as_ref().unwrap().amount, -18.7);

    let late = card(&shown, MetricKey::LateRate);
    assert_eq!(earlier_of(late).basis, Comparison::LastFullMonth);
    assert_eq!(earlier_of(late).period.to, "2026-11-30");
    assert_eq!(percent(&earlier_of(late).value), 0.0);

    // What grows with the days stays set against the same days.
    for key in [
        MetricKey::Headcount,
        MetricKey::TurnoverRate,
        MetricKey::OvertimeHours,
        MetricKey::LeaveDaysTaken,
    ] {
        let kept = earlier_of(card(&shown, key));
        assert_eq!(kept.basis, Comparison::SameDays, "{}", key.as_str());
        assert_eq!(
            (kept.period.from.as_str(), kept.period.to.as_str()),
            ("2026-11-01", "2026-11-14")
        );
    }
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn what_the_attendance_is_set_against_does_not_depend_on_the_hour_it_is_read(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = with_attendance(&app, &platform).await;
    // Everyone is rostered today, 08:00 to 17:00 by the clock of their site, and nobody has come.
    let all = [
        world.dewi, world.eko, world.fani, world.gita, world.hana, world.iwan, world.joko, world.kiki,
    ];
    seed_day(&world, "2026-12-14", &all).await;

    // Half past seven in the morning, and ten at night, of the same day in Jakarta.
    app.travel_to("2026-12-14T00:30:00Z".parse::<Timestamp>().unwrap());
    let morning = cards_of(&world, "sub-sari", Persona::Hr).await.unwrap();
    app.travel_to("2026-12-14T15:00:00Z".parse::<Timestamp>().unwrap());
    let night = cards_of(&world, "sub-sari", Persona::Hr).await.unwrap();

    for key in [MetricKey::AbsenceRate, MetricKey::LateRate] {
        let (before, after) = (earlier_of(card(&morning, key)), earlier_of(card(&night, key)));
        assert_eq!(before, after, "{}", key.as_str());
        assert_eq!(before.period.to, "2026-11-30");
    }
    assert_eq!(percent(&earlier_of(card(&morning, MetricKey::AbsenceRate)).value), 25.0);

    // The month so far is of the days that are over, to yesterday, so what today holds is in it at no hour.
    for key in [MetricKey::AbsenceRate, MetricKey::LateRate] {
        let (before, after) = (
            card(&morning, key).figure.as_ref().unwrap(),
            card(&night, key).figure.as_ref().unwrap(),
        );
        assert_eq!(before.value, after.value, "{}", key.as_str());
        assert_eq!(before.trend, after.trend, "{}", key.as_str());
        assert_eq!(
            (before.period.from.as_str(), before.period.to.as_str()),
            ("2026-12-01", "2026-12-13"),
            "{}",
            key.as_str()
        );
    }
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn on_the_first_of_the_month_the_attendance_cards_read_the_month_before_in_full(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = with_attendance(&app, &platform).await;

    // Ten in the morning of the 1st in Jakarta: no day of December is over.
    app.travel_to("2026-12-01T03:00:00Z".parse::<Timestamp>().unwrap());
    let shown = cards_of(&world, "sub-sari", Persona::Hr).await.unwrap();

    let absence = card(&shown, MetricKey::AbsenceRate);
    let figure = absence.figure.as_ref().unwrap();
    assert_eq!(
        (figure.period.from.as_str(), figure.period.to.as_str()),
        ("2026-11-01", "2026-11-30"),
        "it says which days it is of"
    );
    assert_eq!(percent(&figure.value), 25.0);
    let earlier = earlier_of(absence);
    assert_eq!(earlier.basis, Comparison::LastFullMonth);
    assert_eq!(
        (earlier.period.from.as_str(), earlier.period.to.as_str()),
        ("2026-10-01", "2026-10-31"),
        "set against the month before the one it reads"
    );
    // December has no figure yet, and November is the one before it, not a second copy of the same.
    assert_eq!(figure.trend.len(), 12);
    assert_eq!(figure.trend[11].month, "2026-12");
    assert_eq!(figure.trend[11].value, None);
    assert_eq!(figure.trend[10].month, "2026-11");
    assert_eq!(figure.trend[10].value, Some(25.0));

    // What grows with the days still reads to today.
    let headcount = card(&shown, MetricKey::Headcount).figure.as_ref().unwrap();
    assert_eq!(
        (headcount.period.from.as_str(), headcount.period.to.as_str()),
        ("2026-12-01", "2026-12-01")
    );
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn a_certification_of_the_old_version_leaves_the_card_labelled_until_it_is_made_again(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = with_attendance(&app, &platform).await;
    let scope = TenantScope::of(&world.tenant);
    let key = MetricKey::AbsenceRate;

    // Certified when it was version 1.
    in_tenant("maju-jaya", async || {
        let mut old = certified(key);
        old.version = 1;
        PostgresCertificationRepository.save(scope, &old).await.unwrap();
    })
    .await;
    let shown = cards_of(&world, "sub-sari", Persona::Hr).await.unwrap();
    let one = card(&shown, key);
    assert_eq!(one.version, 2);
    assert!(!one.certified, "a certification of version 1 holds for version 2");
    // An operational metric is still there, with its figure, and says it is not certified.
    assert!(one.figure.is_some());

    // Certified at the version in force, it is official.
    certify(&world, key).await;
    let after = cards_of(&world, "sub-sari", Persona::Hr).await.unwrap();
    assert!(card(&after, key).certified);
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn cache_never_crosses_tenants_or_audiences(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = company(&app, &platform).await;
    let headcount = async |sub: &str, persona: Persona| {
        let found = cards_of(&world, sub, persona).await.unwrap();

        number(card(&found, MetricKey::Headcount))
    };

    // Each view is given what its own people come to, however the cache was warmed before it.
    assert_eq!(headcount("sub-sari", Persona::Hr).await, 5.0);
    assert_eq!(headcount("sub-cabang", Persona::Hr).await, 2.0);
    assert_eq!(headcount("sub-timur", Persona::Hr).await, 3.0);
    assert_eq!(headcount("sub-eko", Persona::Manager).await, 1.0);
    assert_eq!(headcount("sub-dewi", Persona::Manager).await, 3.0);
    assert_eq!(headcount(DIRECTOR, Persona::Executive).await, 5.0);
    assert_eq!(headcount("sub-cabang", Persona::Hr).await, 2.0);
    assert_eq!(headcount("sub-sari", Persona::Hr).await, 5.0);

    // Another tenant has its own employee, and the same person is a member of it.
    let other = create!(Tenant {
        sso_tenant_id: tenant_id("sentosa"),
        name: "sentosa",
    })
    .await
    .unwrap();
    let sari = user("sub-sari").await;
    let there = in_tenant("sentosa", async || {
        access::sync_access(&sari, &other, &[], &HR_VIEW.map(str::to_owned))
            .await
            .unwrap();
        create!(Employee {
            tenant_id: other.id,
            employee_number: "S-1",
            full_name: "Orang Sentosa",
            status: EmployeeStatus::Active,
            hire_date: Some(day("2024-01-02")),
        })
        .await
        .unwrap();
        cards(&ports(), &other, &sari, Persona::Hr).await.unwrap().unwrap()
    })
    .await;
    assert_eq!(number(card(&there, MetricKey::Headcount)), 1.0);
    assert_eq!(
        headcount("sub-sari", Persona::Hr).await,
        5.0,
        "the other tenant's card is not served here"
    );
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn a_card_is_kept_for_five_minutes_and_a_change_of_certification_does_not_wait(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = company(&app, &platform).await;
    let headcount = async || {
        let found = cards_of(&world, "sub-sari", Persona::Hr).await.unwrap();

        (
            number(card(&found, MetricKey::Headcount)),
            card(&found, MetricKey::Headcount).certified,
        )
    };

    assert_eq!(headcount().await, (5.0, false));
    employee("E-10", "Orang Baru", "2024-01-02", None).await;
    assert_eq!(
        headcount().await.0,
        5.0,
        "what was kept is what is given, for five minutes"
    );

    app.travel_to("2026-12-14T03:06:00Z".parse::<Timestamp>().unwrap());
    assert_eq!(headcount().await, (6.0, false));

    // How it is certified is part of what a card is kept under, so a certification does not wait.
    certify(&world, MetricKey::Headcount).await;
    assert_eq!(headcount().await, (6.0, true));
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn drilldown_applies_privacy_threshold(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = company(&app, &platform).await;
    let groups = |found: &Option<Vec<crate::domains::analytics::application::services::build_dashboard::Group>>| {
        found
            .as_ref()
            .expect("a breakdown")
            .iter()
            .map(|group| (group.label.clone(), group.people, group.value.clone()))
            .collect::<Vec<_>>()
    };

    // Five by default: the west branch (numbered 1, as the east is 2) has two people, Operasional three, Timur six and Keuangan five.
    let found = detail_of(&world, "sub-sari", MetricKey::Headcount).await.unwrap();
    assert_eq!(found.definition.key, MetricKey::Headcount);
    let branches = groups(&found.branches);
    let barat = branches.iter().find(|group| group.0 == "Cabang 1").unwrap();
    assert_eq!(barat.1, Shown::Below(5));
    assert_eq!(barat.2, None, "a group of two is told no figure");
    let timur = branches.iter().find(|group| group.0 == "Cabang 2").unwrap();
    assert_eq!(timur.1, Shown::Exact(6));
    assert_eq!(
        timur.2,
        Some(Measure::Number {
            value: 3.0,
            unit: Unit::People
        })
    );
    let departments = groups(&found.departments);
    assert_eq!(
        departments.iter().find(|group| group.0 == "Operasional").unwrap().1,
        Shown::Below(5)
    );
    assert!(
        departments
            .iter()
            .find(|group| group.0 == "Operasional")
            .unwrap()
            .2
            .is_none()
    );
    assert_eq!(
        departments.iter().find(|group| group.0 == "Keuangan").unwrap().1,
        Shown::Exact(5)
    );
    // The groups are of the same people as the card.
    assert!(
        departments
            .iter()
            .all(|group| group.2.is_some() || matches!(group.1, Shown::Below(_)))
    );

    // The tenant lowers it to three: a department of three is shown, a branch of two still is not.
    threshold(&world, 3).await;
    let lowered = detail_of(&world, "sub-sari", MetricKey::Headcount).await.unwrap();
    let departments = groups(&lowered.departments);
    assert_eq!(
        departments.iter().find(|group| group.0 == "Operasional").unwrap().1,
        Shown::Exact(3)
    );
    assert!(
        departments
            .iter()
            .find(|group| group.0 == "Operasional")
            .unwrap()
            .2
            .is_some()
    );
    assert_eq!(
        groups(&lowered.branches)
            .iter()
            .find(|group| group.0 == "Cabang 1")
            .unwrap()
            .1,
        Shown::Below(3)
    );

    // Someone limited to a branch is given that branch, and no other.
    let own = detail_of(&world, "sub-timur", MetricKey::Headcount).await.unwrap();
    let branches = groups(&own.branches);
    assert_eq!(branches.len(), 1);
    assert_eq!(branches[0].1, Shown::Exact(6));

    // A metric whose dataset has no branch or department to cut by has no breakdown, rather than a made-up one.
    let hiring = detail_of(&world, "sub-sari", MetricKey::TimeToHire).await.unwrap();
    assert!(hiring.branches.is_none() && hiring.departments.is_none());
    // Narrower than the view: refused, not emptied.
    assert!(matches!(
        detail_of(&world, "sub-eko", MetricKey::TurnoverRate).await,
        Err(AnalyticsRefusal::BeyondScope)
    ));
    assert!(matches!(
        detail_of(&world, "sub-budi", MetricKey::Headcount).await,
        Err(AnalyticsRefusal::NotAllowed)
    ));
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn dashboard_failure_of_one_metric_does_not_break_the_page(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = company(&app, &platform).await;
    let reader = user("sub-sari").await;
    let broken = wired(Feeding {
        fails_on: vec!["attendance.monthly"],
        ..Feeding::default()
    });

    let shown = in_tenant("maju-jaya", async || {
        cards(&broken, &world.tenant, &reader, Persona::Hr)
            .await
            .unwrap()
            .unwrap()
    })
    .await;

    // The two metrics of the dataset that is down are cards that say so; the others are as they were.
    assert_eq!(shown.len(), 16);
    for key in [MetricKey::LateRate, MetricKey::AbsenceRate] {
        let failed = card(&shown, key);
        assert_eq!(failed.state, State::Failed, "{}", key.as_str());
        assert!(failed.figure.is_none());
        assert!(!failed.name.is_empty());
    }
    assert_eq!(
        shown.iter().filter(|card| card.state == State::Ready).count(),
        14,
        "everything else is drawn"
    );
    assert_eq!(number(card(&shown, MetricKey::Headcount)), 5.0);

    // A card that broke is not kept: when the source is back, the next look is whole.
    let again = cards_of(&world, "sub-sari", Persona::Hr).await.unwrap();
    assert!(again.iter().all(|card| card.state == State::Ready));
}
