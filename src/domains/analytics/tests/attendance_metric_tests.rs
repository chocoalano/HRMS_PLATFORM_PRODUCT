//! The attendance metrics: what the late and absence rates count, that they are the report's own
//! figures, that each site is read by its own clock, and that a small branch is not given a rate of
//! its own.

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

use super::audience_tests::{World, day, user, world};
use super::metric_tests::{december, figure};
use crate::domains::analytics::infrastructure::postgres_settings_repository::PostgresSettingsRepository;
use crate::domains::analytics::{
    ATTENDANCE_MONTHLY, AnalyticsRefusal, FeedQuery, MetricKey, Reading, Row, Settings, SettingsRepository as _, Shown,
    Value, compute_metrics, definition, ports, read_dataset,
};
use crate::domains::attendance::manage_roster::Viewer;
use crate::domains::attendance::records::{AttendanceSite, Punch, RosterEntry, SiteAssignment};
use crate::domains::attendance::{Direction, Review, Source, Zone, ports as attendance, report_attendance};
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::{in_tenant, platform};

/// A moment on the clock `hours` ahead of Greenwich.
pub(super) fn local(on: &str, time: &str, hours: u8) -> Timestamp {
    format!("{on}T{time}:00+{hours:02}:00").parse().unwrap()
}

async fn site(scope: TenantScope, name: &str, zone: Zone) -> u64 {
    create!(AttendanceSite {
        tenant_id: scope.id(),
        name: name.to_owned(),
        latitude: -6.2,
        longitude: 106.8,
        radius_m: 100,
        zone: zone,
    })
    .await
    .unwrap()
    .id
}

async fn punch(scope: TenantScope, employee: u64, place: u64, on: &str, direction: Direction, when: Timestamp) {
    let entry = RosterEntry::query()
        .filter(RosterEntry::employee_id.eq(employee))
        .filter(RosterEntry::work_date.eq(day(on)))
        .first()
        .await
        .unwrap()
        .map(|entry| entry.id);
    create!(Punch {
        tenant_id: scope.id(),
        employee_id: employee,
        direction: direction,
        source: Source::Web,
        received_at: when,
        work_date: day(on),
        roster_entry_id: entry,
        site_id: place,
        latitude: -6.2,
        longitude: 106.8,
        distance_m: 0,
        outside: false,
        unscheduled: false,
        low_accuracy: false,
        mocked: false,
        review: Review::None,
        client_key: format!("{employee}-{on}-{direction:?}"),
    })
    .await
    .unwrap();
}

/// Two working days, the 7th and the 8th of December, for all eight of the company. The west works
/// by the clock of Jakarta and the east by the clock of Makassar. Everyone came before eight, except
/// that on the 8th Dewi was twenty minutes late and Fani ten, and Eko did not come at all.
pub(super) async fn seed_attendance(world: &World) {
    let scope = TenantScope::of(&world.tenant);
    in_tenant("maju-jaya", async || {
        let west = site(scope, "Kantor Barat", Zone::Wib).await;
        let east = site(scope, "Kantor Timur", Zone::Wita).await;
        let everyone = [
            (world.dewi, west, 7),
            (world.eko, west, 7),
            (world.fani, east, 8),
            (world.gita, east, 8),
            (world.hana, east, 8),
            (world.iwan, east, 8),
            (world.joko, east, 8),
            (world.kiki, east, 8),
        ];
        for (who, place, hours) in everyone {
            create!(SiteAssignment {
                tenant_id: scope.id(),
                employee_id: who,
                site_id: place,
                flexible: false,
                starts_on: day("2026-01-01"),
            })
            .await
            .unwrap();
            for on in ["2026-12-07", "2026-12-08"] {
                create!(RosterEntry {
                    tenant_id: scope.id(),
                    employee_id: who,
                    work_date: day(on),
                    start_minute: Some(480),
                    end_minute: Some(1020),
                    break_minutes: 0,
                    tolerance_minutes: 0,
                })
                .await
                .unwrap();
                let came = match (on, who) {
                    ("2026-12-08", who) if who == world.eko => continue,
                    ("2026-12-08", who) if who == world.dewi => "08:20",
                    ("2026-12-08", who) if who == world.fani => "08:10",
                    _ => "07:55",
                };
                punch(scope, who, place, on, Direction::In, local(on, came, hours)).await;
                punch(scope, who, place, on, Direction::Out, local(on, "17:00", hours)).await;
            }
        }
    })
    .await;
}

/// One more working day, 08:00 to 17:00 by the clock of each one's site, for all eight of the company.
/// Those named were away: rostered, and with no punch.
pub(super) async fn seed_day(world: &World, on: &str, away: &[u64]) {
    let scope = TenantScope::of(&world.tenant);
    in_tenant("maju-jaya", async || {
        let everyone = [
            (world.dewi, 7),
            (world.eko, 7),
            (world.fani, 8),
            (world.gita, 8),
            (world.hana, 8),
            (world.iwan, 8),
            (world.joko, 8),
            (world.kiki, 8),
        ];
        for (who, hours) in everyone {
            let place = SiteAssignment::query()
                .filter(SiteAssignment::employee_id.eq(who))
                .first()
                .await
                .unwrap()
                .expect("assigned to a site")
                .site_id;
            create!(RosterEntry {
                tenant_id: scope.id(),
                employee_id: who,
                work_date: day(on),
                start_minute: Some(480),
                end_minute: Some(1020),
                break_minutes: 0,
                tolerance_minutes: 0,
            })
            .await
            .unwrap();
            if away.contains(&who) {
                continue;
            }
            punch(scope, who, place, on, Direction::In, local(on, "07:55", hours)).await;
            punch(scope, who, place, on, Direction::Out, local(on, "17:00", hours)).await;
        }
    })
    .await;
}

fn rate(figure: &crate::domains::analytics::Figure) -> f64 {
    match figure.reading {
        Reading::Rate(rate) => rate,
        ref other => panic!("a rate, not {other:?}"),
    }
}

fn percent(part: u32, whole: u32) -> f64 {
    (f64::from(part) * 1000.0 / f64::from(whole)).round() / 10.0
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn late_rate_matches_report_attendance(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_attendance(&world).await;
    let scope = TenantScope::of(&world.tenant);

    let late = figure(&world, "sub-sari", MetricKey::LateRate, december())
        .await
        .unwrap();
    let absent = figure(&world, "sub-sari", MetricKey::AbsenceRate, december())
        .await
        .unwrap();

    // Two who came late of fifteen who came, and one who did not come of sixteen shifts that were due.
    assert_eq!((rate(&late), rate(&absent)), (13.3, 6.3));
    assert_eq!(late.lineage.dataset, "attendance.monthly");
    assert_eq!(late.lineage.rows, 8);
    // The report of the branches adds up to the same.
    let everyone = Viewer {
        employee_id: None,
        all: true,
        team: Default::default(),
    };
    let branches = in_tenant("maju-jaya", async || {
        let book = report_attendance::book(&attendance(), scope, &everyone, day("2026-12-01"), day("2026-12-31"))
            .await
            .unwrap();
        report_attendance::branches(book.lines.iter())
    })
    .await;
    let sum = |part: fn(&report_attendance::BranchRecap) -> u32| branches.iter().map(part).sum::<u32>();
    assert_eq!(rate(&late), percent(sum(|one| one.late), sum(|one| one.present)));
    assert_eq!(rate(&absent), percent(sum(|one| one.absent), sum(|one| one.due)));
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn late_rate_respects_zone_of_each_site(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_attendance(&world).await;
    let user = user("sub-sari").await;

    let rows = in_tenant("maju-jaya", async || {
        read_dataset::run(
            &ports(),
            &world.tenant,
            &user,
            &ATTENDANCE_MONTHLY,
            &FeedQuery::new(december()),
        )
        .await
    })
    .await
    .unwrap()
    .unwrap()
    .rows;

    let late = |employee: u64| {
        let row = rows
            .iter()
            .find(|row| row.int("employee_id") == Some(employee as i64))
            .unwrap();
        (row.int("late_days"), row.int("late_minutes"))
    };
    // Fani works in Makassar: ten minutes after eight there is ten minutes late, though it is an hour
    // earlier in Jakarta. The others of Makassar, at five to eight, are on time on their own clock.
    assert_eq!(late(world.fani), (Some(1), Some(10)));
    assert_eq!(late(world.dewi), (Some(1), Some(20)));
    assert_eq!(late(world.gita), (Some(0), Some(0)));
    assert_eq!(late(world.hana), (Some(0), Some(0)));
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn suppression_applies_to_small_branch_breakdowns(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_attendance(&world).await;
    let user = user("sub-sari").await;
    let by_branch = |threshold: u8| {
        let (world, user) = (&world, &user);
        async move {
            in_tenant("maju-jaya", async || {
                let settings = Settings {
                    privacy_threshold: threshold,
                    ..Settings::default()
                };
                PostgresSettingsRepository
                    .save(TenantScope::of(&world.tenant), &settings)
                    .await
                    .unwrap();
                compute_metrics::run_by_branch(&ports(), &world.tenant, user, MetricKey::LateRate, december()).await
            })
            .await
            .unwrap()
            .unwrap()
        }
    };

    for threshold in [5, 3] {
        let figure = by_branch(threshold).await;

        let groups = figure.groups;
        let named: Vec<(Option<i64>, Shown)> = groups.iter().map(|group| (group.branch_id, group.people)).collect();
        // Two people on the west: too few for a rate of their own, and the reading is not there at all.
        // Six on the east: shown, and as the report has it, one late of twelve who came.
        assert_eq!(
            named,
            [
                (Some(world.barat as i64), Shown::Below(threshold)),
                (Some(world.timur as i64), Shown::Exact(6))
            ]
        );
        assert_eq!(groups[0].reading, None);
        assert_eq!(groups[1].reading, Some(Reading::Rate(8.3)));
    }
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn a_branch_viewer_is_given_only_their_own_branch_and_only_if_it_is_big_enough(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_attendance(&world).await;
    let user = user("sub-timur").await;

    let figure = in_tenant("maju-jaya", async || {
        compute_metrics::run_by_branch(&ports(), &world.tenant, &user, MetricKey::AbsenceRate, december()).await
    })
    .await
    .unwrap()
    .unwrap();

    let groups = figure.groups;
    assert_eq!(groups.len(), 1, "the other branch is not there at all");
    assert_eq!(groups[0].branch_id, Some(world.timur as i64));
    assert_eq!(groups[0].reading, Some(Reading::Rate(0.0)));
}

/// A row of `attendance.monthly` for the formulas that need no database.
fn month(id: i64, scheduled: i64, present: i64, late: i64, absent: i64) -> Row {
    Row::new([
        ("employee_id", Value::Int(id)),
        ("number", Value::Text(format!("E-{id}"))),
        ("name", Value::Text(format!("Nama {id}"))),
        ("department", Value::Null),
        ("branch_id", Value::Null),
        ("branch", Value::Null),
        ("month", Value::Date(day("2026-12-01"))),
        ("scheduled_days", Value::Int(scheduled)),
        ("present_days", Value::Int(present)),
        ("late_days", Value::Int(late)),
        ("late_minutes", Value::Int(late * 10)),
        ("absent_days", Value::Int(absent)),
        ("exceptions", Value::Int(absent)),
    ])
}

fn compute(key: MetricKey, rows: &[Row]) -> Result<Reading, AnalyticsRefusal> {
    compute_metrics::compute(definition(key), rows, december(), 5)
}

#[test]
fn the_rates_are_of_days_and_none_without_days_is_nought() {
    let rows = [month(1, 20, 18, 3, 2), month(2, 20, 20, 0, 0), month(3, 10, 0, 0, 0)];

    // Three late of thirty-eight who came; two absent of fifty shifts.
    assert_eq!(compute(MetricKey::LateRate, &rows), Ok(Reading::Rate(7.9)));
    assert_eq!(compute(MetricKey::AbsenceRate, &rows), Ok(Reading::Rate(4.0)));
    assert_eq!(compute(MetricKey::LateRate, &[]), Ok(Reading::Rate(0.0)));
    assert_eq!(compute(MetricKey::AbsenceRate, &[]), Ok(Reading::Rate(0.0)));
}
