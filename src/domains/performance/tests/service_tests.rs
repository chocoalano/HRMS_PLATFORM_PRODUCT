//! The use cases against a tenant database, with the real organization: a manager who changes, people
//! who have left or not started, and who is reminded of what.

use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use sso_sas::testing::FakePlatform;

use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::domains::organization::{LineKind, NewLine, manage_reporting};
use crate::domains::performance::{
    Cadence, Creating, CycleDetails, CycleRefusal, CycleSettings, CycleStatus, Decimal, Direction, Drafting,
    GoalDetails, GoalKind, GoalLevel, GoalRefusal, MeasureDetails, ParticipantScope, PlanStatus, Recording, Relation,
    RelationWeights, Viewer, manage_checkins, manage_cycles, manage_goals, manage_participants, ports, run_reviews,
    send_reminders,
};
use crate::shared::auth::User;
use crate::shared::notifications::InAppNotification;
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, leaves, reports_to, tenant};
use crate::testing::fixtures::{create, in_tenant, platform};

struct Office {
    tenant: Tenant,
    sari: User,
    budi: User,
    andi: User,
    citra: User,
    budi_id: u64,
    andi_id: u64,
    citra_id: u64,
}

fn hr() -> Viewer {
    Viewer {
        employee_id: None,
        manages: true,
    }
}

fn person(employee_id: u64) -> Viewer {
    Viewer {
        employee_id: Some(employee_id),
        manages: false,
    }
}

/// Monday 14 December 2026. Budi reports to Andi; Citra to nobody.
async fn office(app: &Application, platform: &FakePlatform) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-andi", "Andi Pratama");
    joins(platform, "sub-citra", "Citra Ayu");
    // Drawing the reporting line takes someone in HR who has signed in.
    for sub in ["sub-sari", "sub-budi", "sub-andi", "sub-citra"] {
        Person::with(app, platform, sub, &SELF).await;
    }
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    let citra_id = employee("E-3", "Citra Ayu", "2023-07-03", Some("sub-citra")).await;
    reports_to(budi_id, andi_id).await;
    let tenant = tenant().await;
    let [sari, budi, andi, citra] = in_tenant("maju-jaya", async || {
        let user = async |sub: &str| User::first_where(User::sub.eq(sub.to_owned())).await.unwrap().unwrap();
        [
            user("sub-sari").await,
            user("sub-budi").await,
            user("sub-andi").await,
            user("sub-citra").await,
        ]
    })
    .await;

    Office {
        tenant,
        sari,
        budi,
        andi,
        citra,
        budi_id,
        andi_id,
        citra_id,
    }
}

fn details(name: &str) -> CycleDetails {
    CycleDetails {
        name: name.to_owned(),
        starts_on: "2027-01-01".parse().unwrap(),
        ends_on: "2027-03-31".parse().unwrap(),
        join_until: "2026-12-31".parse().unwrap(),
        scope: ParticipantScope::All,
        cadence: Cadence::Weekly,
        settings: CycleSettings::default(),
    }
}

fn goal(weight: u32) -> GoalDetails {
    GoalDetails {
        parent_id: None,
        kind: GoalKind::Kpi,
        title: "Tiket selesai".to_owned(),
        description: String::new(),
        weight,
        measures: vec![MeasureDetails {
            id: None,
            title: String::new(),
            direction: Direction::Maximize,
            target: Decimal::whole(100),
            unit: "tiket".to_owned(),
        }],
    }
}

async fn made(office: &Office, name: &str) -> u64 {
    manage_cycles::create(
        &ports(),
        &office.tenant,
        &office.sari,
        Creating {
            details: details(name),
            client_key: None,
        },
    )
    .await
    .unwrap()
    .unwrap()
    .id
}

async fn advance(office: &Office, cycle: u64, to: CycleStatus) -> Result<(), CycleRefusal> {
    manage_cycles::advance(&ports(), &office.tenant, &office.sari, cycle, to)
        .await
        .unwrap()
}

/// An open cycle where Budi has one goal of the whole weight.
async fn written(office: &Office) -> (u64, u64) {
    let cycle = made(office, "Semester 1").await;
    advance(office, cycle, CycleStatus::GoalSetting).await.unwrap();

    (cycle, budi_writes(office, cycle).await)
}

/// Budi's one goal in a cycle that takes goals.
async fn budi_writes(office: &Office, cycle: u64) -> u64 {
    manage_goals::create(
        &ports(),
        &office.tenant,
        &office.budi,
        &person(office.budi_id),
        cycle,
        Drafting {
            level: GoalLevel::Individual,
            department: None,
            employee_id: Some(office.budi_id),
            details: goal(100),
            client_key: None,
        },
    )
    .await
    .unwrap()
    .unwrap()
}

async fn submit(office: &Office, cycle: u64) {
    manage_goals::submit(
        &ports(),
        &office.tenant,
        &office.budi,
        &person(office.budi_id),
        cycle,
        office.budi_id,
    )
    .await
    .unwrap()
    .unwrap();
}

async fn decide(office: &Office, who: &User, viewer: Viewer, cycle: u64) -> Result<(), GoalRefusal> {
    manage_goals::decide(
        &ports(),
        &office.tenant,
        who,
        &viewer,
        cycle,
        office.budi_id,
        true,
        None,
    )
    .await
    .unwrap()
}

/// What waits in someone's bell about performance.
async fn waiting(sub: &str) -> Vec<String> {
    InAppNotification::query()
        .filter(InAppNotification::user_sub.eq(sub.to_owned()) & InAppNotification::read_at.is_null())
        .order_by(InAppNotification::id.asc())
        .get()
        .await
        .unwrap()
        .into_iter()
        .filter(|one| one.key.starts_with("performance:"))
        .map(|one| one.title)
        .collect()
}

/// How many reminders have been left in any bell.
async fn reminders() -> usize {
    InAppNotification::query()
        .get()
        .await
        .unwrap()
        .into_iter()
        .filter(|one| {
            ["performance:plan:", "performance:decide:", "performance:checkin:"]
                .iter()
                .any(|prefix| one.key.starts_with(prefix))
        })
        .count()
}

/// Draws a new primary line from a later day.
async fn moves_under(office: &Office, employee: u64, manager: u64) {
    draws_line(office, employee, Some(manager)).await;
}

async fn draws_line(office: &Office, employee: u64, manager: Option<u64>) {
    let organization = crate::domains::organization::ports();
    let line = NewLine {
        employee_id: employee,
        manager_id: manager,
        kind: LineKind::Primary,
        effective_from: "2026-12-01".parse().unwrap(),
        reason: "Pindah tim".to_owned(),
    };
    manage_reporting::propose(&organization, &office.tenant, &office.sari, line)
        .await
        .unwrap()
        .unwrap();
    let scope = crate::shared::tenancy::TenantScope::of(&office.tenant);
    let waiting = manage_reporting::pending(&organization, scope).await.unwrap();
    let decider = User {
        sub: "sub-penyetuju".to_owned(),
        ..office.sari.clone()
    };
    manage_reporting::decide(&organization, &office.tenant, &decider, waiting[0].id, true, None)
        .await
        .unwrap()
        .unwrap();
}

#[laravel::test(app = create)]
async fn a_new_manager_takes_over_what_waits_while_what_was_answered_stays(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;

    in_tenant("maju-jaya", async || {
        let (cycle, _) = Box::pin(written(&office)).await;
        submit(&office, cycle).await;
        assert!(
            waiting("sub-andi")
                .await
                .iter()
                .any(|title| title.contains("Budi Santoso"))
        );

        moves_under(&office, office.budi_id, office.citra_id).await;

        // Andi is no longer asked; Citra is, as soon as anyone looks.
        assert_eq!(
            decide(&office, &office.andi, person(office.andi_id), cycle).await,
            Err(GoalRefusal::Unknown)
        );
        assert!(
            waiting("sub-citra")
                .await
                .iter()
                .any(|title| title.contains("Budi Santoso"))
        );
        decide(&office, &office.citra, person(office.citra_id), cycle)
            .await
            .unwrap();
        assert!(
            !waiting("sub-citra")
                .await
                .iter()
                .any(|title| title.contains("Budi Santoso"))
        );

        moves_under(&office, office.budi_id, office.andi_id).await;
        let plan = manage_goals::plan(&ports(), &office.tenant, &hr(), cycle, office.budi_id)
            .await
            .unwrap()
            .ok()
            .unwrap();
        assert_eq!(
            plan.reviews[0].actor_employee_id,
            Some(office.citra_id),
            "who answered stays"
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn who_left_or_has_not_started_is_neither_taken_in_nor_chased(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;
    let gone = employee("E-4", "Dodi Lama", "2019-01-07", None).await;
    leaves(gone).await;
    let coming = employee("E-5", "Eka Baru", "2027-02-01", None).await;

    in_tenant("maju-jaya", async || {
        let (cycle, _) = Box::pin(written(&office)).await;
        let taking_part: Vec<u64> = manage_participants::current(
            &ports(),
            &office.tenant,
            &manage_cycles::find(&ports(), crate::shared::tenancy::TenantScope::of(&office.tenant), cycle)
                .await
                .unwrap()
                .unwrap(),
        )
        .await
        .unwrap()
        .iter()
        .map(|one| one.employee_id)
        .collect();
        assert!(!taking_part.contains(&gone) && !taking_part.contains(&coming));
        assert_eq!(taking_part.len(), 3);
        assert_eq!(
            manage_participants::add(&ports(), &office.tenant, &office.sari, cycle, vec![coming])
                .await
                .unwrap(),
            Err(CycleRefusal::NotEligible)
        );
        // Budi has goals; Citra has none and can be taken out.
        assert_eq!(
            manage_participants::remove(&ports(), &office.tenant, &office.sari, cycle, office.budi_id)
                .await
                .unwrap(),
            Err(CycleRefusal::HasGoals)
        );
        manage_participants::remove(&ports(), &office.tenant, &office.sari, cycle, office.citra_id)
            .await
            .unwrap()
            .unwrap();
    })
    .await;

    leaves(office.budi_id).await;
    app.travel_to("2026-12-28T02:00:00Z".parse::<Timestamp>().unwrap());
    in_tenant("maju-jaya", async || {
        // Only Andi, who has written nothing, is left to remind.
        assert_eq!(send_reminders::remind(&ports(), &office.tenant).await.unwrap(), 1);
        assert!(
            !waiting("sub-budi")
                .await
                .iter()
                .any(|title| title.contains("belum diajukan"))
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn whoever_owes_something_is_reminded_once_each_period(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;
    let cycle = in_tenant("maju-jaya", async || Box::pin(written(&office)).await.0).await;

    let remind = async || send_reminders::remind(&ports(), &office.tenant).await.unwrap();
    // The day it opened, nobody is late yet.
    assert_eq!(in_tenant("maju-jaya", remind).await, 0);
    assert_eq!(in_tenant("maju-jaya", reminders).await, 0);

    // A week later: Budi's set is still a draft, Andi and Citra have written nothing.
    app.travel_to("2026-12-21T02:00:00Z".parse::<Timestamp>().unwrap());
    assert_eq!(in_tenant("maju-jaya", remind).await, 3);
    assert_eq!(in_tenant("maju-jaya", remind).await, 3);
    assert_eq!(in_tenant("maju-jaya", reminders).await, 3, "once in a period");

    in_tenant("maju-jaya", async || submit(&office, cycle).await).await;
    app.travel_to("2026-12-28T02:00:00Z".parse::<Timestamp>().unwrap());
    in_tenant("maju-jaya", async || {
        remind().await;
        // Andi now owes an answer besides his own goals.
        assert_eq!(reminders().await, 6);
        assert!(
            waiting("sub-andi")
                .await
                .iter()
                .any(|title| title.contains("Budi Santoso masih menunggu"))
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_checkin_waits_for_approval_and_the_running_cycle_and_its_note_is_sealed(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;

    in_tenant("maju-jaya", async || {
        let (cycle, goal) = Box::pin(written(&office)).await;
        let record = async |note: &str| {
            manage_checkins::record(
                &ports(),
                &office.tenant,
                &office.budi,
                &person(office.budi_id),
                goal,
                Recording {
                    note: note.to_owned(),
                    values: Vec::new(),
                    evidence: None,
                    client_key: None,
                },
            )
            .await
            .unwrap()
        };
        advance(&office, cycle, CycleStatus::InProgress).await.unwrap();
        assert!(record("Belum disetujui").await.is_err());
        submit(&office, cycle).await;
        decide(&office, &office.andi, person(office.andi_id), cycle)
            .await
            .unwrap();
        record("Rahasia kantor").await.unwrap();

        let stored = db::query!("SELECT note FROM performance_checkins")
            .select()
            .await
            .unwrap()
            .into_iter()
            .next()
            .and_then(|row| row.try_get::<Option<String>>("note").unwrap())
            .expect("a note");
        assert!(!stored.contains("Rahasia"), "{stored}");
        let plan = manage_goals::plan(&ports(), &office.tenant, &hr(), cycle, office.budi_id)
            .await
            .unwrap()
            .ok()
            .unwrap();
        assert_eq!(plan.checkins[0].note, "Rahasia kantor");
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_number_recorded_for_one_direction_is_not_scored_under_another(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;

    in_tenant("maju-jaya", async || {
        let (cycle, id) = Box::pin(written(&office)).await;
        submit(&office, cycle).await;
        decide(&office, &office.andi, person(office.andi_id), cycle)
            .await
            .unwrap();
        advance(&office, cycle, CycleStatus::InProgress).await.unwrap();
        let read = async || {
            manage_goals::plan(&ports(), &office.tenant, &hr(), cycle, office.budi_id)
                .await
                .unwrap()
                .ok()
                .unwrap()
        };
        let record = async |value: Decimal| {
            let measure = read().await.goals[0].measures[0].id;
            manage_checkins::record(
                &ports(),
                &office.tenant,
                &office.budi,
                &person(office.budi_id),
                id,
                Recording {
                    note: String::new(),
                    values: vec![(measure, value)],
                    evidence: None,
                    client_key: None,
                },
            )
            .await
            .unwrap()
            .unwrap();
        };
        let turn = async |direction: Direction| {
            let mut details = goal(100);
            details.measures[0].id = Some(read().await.goals[0].measures[0].id);
            details.measures[0].direction = direction;
            manage_goals::update(
                &ports(),
                &office.tenant,
                &office.budi,
                &person(office.budi_id),
                id,
                details,
            )
            .await
            .unwrap()
            .unwrap();
        };

        record(Decimal::whole(40)).await;
        assert_eq!(read().await.progress(), Decimal::whole(40));
        // Another edit keeps what was recorded.
        let mut renamed = goal(100);
        renamed.measures[0].id = Some(read().await.goals[0].measures[0].id);
        renamed.title = "Tiket selesai tepat waktu".to_owned();
        manage_goals::update(
            &ports(),
            &office.tenant,
            &office.budi,
            &person(office.budi_id),
            id,
            renamed,
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(read().await.goals[0].measures[0].actual, Some(Decimal::whole(40)));

        turn(Direction::Binary).await;
        let plan = read().await;
        assert_eq!(
            (plan.goals[0].measures[0].actual, plan.goals[0].measures[0].actual_on),
            (None, None)
        );
        assert_eq!(plan.progress(), Decimal::ZERO);

        record(Decimal::whole(1)).await;
        turn(Direction::Maximize).await;
        assert_eq!(read().await.goals[0].measures[0].actual, None);
        assert_eq!(read().await.progress(), Decimal::ZERO);
    })
    .await;
}

/// A cycle scored on goals alone, in which only the manager is asked.
async fn of_goals_alone(office: &Office) -> u64 {
    let mut asked = details("Semester 1");
    asked.settings.kpi_weight = 100;
    asked.settings.competency_weight = 0;
    asked.settings.relation_weights = RelationWeights {
        manager: 100,
        self_assessment: 0,
        peer: 0,
        subordinate: 0,
    };
    let creating = Creating {
        details: asked,
        client_key: None,
    };
    manage_cycles::create(&ports(), &office.tenant, &office.sari, creating)
        .await
        .unwrap()
        .unwrap()
        .id
}

/// Such a cycle with its reviews open.
async fn reviewed_by_the_manager_alone(office: &Office) -> u64 {
    let cycle = of_goals_alone(office).await;
    for to in [CycleStatus::GoalSetting, CycleStatus::InProgress, CycleStatus::Review] {
        advance(office, cycle, to).await.unwrap();
    }

    cycle
}

/// Whether this person is asked to review Budi as his manager, once anyone has looked.
async fn asked_of_budi(office: &Office, cycle: u64, reviewer: u64) -> bool {
    run_reviews::cycles_for(&ports(), &office.tenant, reviewer)
        .await
        .unwrap();
    let scope = crate::shared::tenancy::TenantScope::of(&office.tenant);

    run_reviews::mine(&ports(), scope, cycle, reviewer)
        .await
        .unwrap()
        .iter()
        .any(|one| one.subject_employee_id == office.budi_id && one.relation == Relation::Manager)
}

async fn stands(employee: u64, status: EmployeeStatus) {
    laravel::model::update!(Employee::query().filter(Employee::id.eq(employee)) {
        status: status,
    })
    .await
    .unwrap();
}

#[laravel::test(app = create)]
async fn a_manager_named_after_a_time_without_one_is_asked_to_review(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;

    in_tenant("maju-jaya", async || {
        let cycle = Box::pin(reviewed_by_the_manager_alone(&office)).await;
        assert!(asked_of_budi(&office, cycle, office.andi_id).await);
        draws_line(&office, office.budi_id, None).await;
        assert!(!asked_of_budi(&office, cycle, office.andi_id).await);

        moves_under(&office, office.budi_id, office.citra_id).await;

        assert!(asked_of_budi(&office, cycle, office.citra_id).await);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_manager_who_had_not_started_when_the_line_changed_is_asked_once_they_do(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;

    in_tenant("maju-jaya", async || {
        let cycle = Box::pin(reviewed_by_the_manager_alone(&office)).await;
        moves_under(&office, office.budi_id, office.citra_id).await;
        stands(office.citra_id, EmployeeStatus::Incoming).await;
        assert!(!asked_of_budi(&office, cycle, office.andi_id).await);
        assert!(!asked_of_budi(&office, cycle, office.citra_id).await);

        stands(office.citra_id, EmployeeStatus::Active).await;

        assert!(asked_of_budi(&office, cycle, office.citra_id).await);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_former_manager_is_left_with_no_notice_and_is_told_again_on_return(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;

    in_tenant("maju-jaya", async || {
        let (cycle, _) = Box::pin(written(&office)).await;
        submit(&office, cycle).await;
        // What waits in Andi's bell about Budi, his own notices apart.
        let about_budi = async || {
            waiting("sub-andi")
                .await
                .into_iter()
                .filter(|title| title.contains("Budi Santoso"))
                .collect::<Vec<_>>()
        };
        // A week on, Andi has been asked and reminded.
        app.travel_to("2026-12-22T02:00:00Z".parse::<Timestamp>().unwrap());
        send_reminders::remind(&ports(), &office.tenant).await.unwrap();
        assert_eq!(about_budi().await.len(), 2);
        let looks = async || {
            manage_goals::plan(&ports(), &office.tenant, &hr(), cycle, office.budi_id)
                .await
                .unwrap()
                .ok()
                .unwrap()
        };

        moves_under(&office, office.budi_id, office.citra_id).await;
        looks().await;
        assert_eq!(about_budi().await, Vec::<String>::new());

        moves_under(&office, office.budi_id, office.andi_id).await;
        assert_eq!(looks().await.participant.plan.status, PlanStatus::Submitted);
        assert_eq!(about_budi().await, ["Target Budi Santoso menunggu persetujuan Anda"]);
        assert!(
            !waiting("sub-citra")
                .await
                .iter()
                .any(|title| title.contains("Budi Santoso"))
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_former_manager_with_nothing_else_to_review_is_not_left_asked(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;

    in_tenant("maju-jaya", async || {
        let cycle = Box::pin(reviewed_by_the_manager_alone(&office)).await;
        let owed = async || {
            waiting("sub-andi")
                .await
                .into_iter()
                .filter(|title| title.contains("Isi penilaian"))
                .count()
        };
        assert_eq!(owed().await, 1);

        moves_under(&office, office.budi_id, office.citra_id).await;
        assert!(asked_of_budi(&office, cycle, office.citra_id).await);

        assert_eq!(owed().await, 0);
    })
    .await;
}

/// Commits what the connection in use has written, and leaves it as the test expects it: in a
/// transaction, at the savepoint each checkout of it starts from.
async fn commit() {
    db::query!("COMMIT; BEGIN; SAVEPOINT laravel_checkout")
        .unprepared()
        .await
        .unwrap();
}

#[laravel::test(app = create)]
async fn a_goal_is_neither_changed_nor_recorded_past_reviews_being_opened(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Box::pin(office(&app, &platform)).await;
    // A test keeps each connection in a transaction it never commits. The setup is committed here, so
    // that further connections see it and the writers are really apart. The databases are the test's
    // own and are dropped after it.
    let (cycle, goal_id, signed_in) = in_tenant("maju-jaya", async || {
        let cycle = Box::pin(of_goals_alone(&office)).await;
        advance(&office, cycle, CycleStatus::GoalSetting).await.unwrap();
        let goal_id = budi_writes(&office, cycle).await;
        submit(&office, cycle).await;
        decide(&office, &office.andi, person(office.andi_id), cycle)
            .await
            .unwrap();
        advance(&office, cycle, CycleStatus::InProgress).await.unwrap();
        commit().await;
        let signed_in: Option<String> = db::query!("SELECT concat_ws(' ', current_database(), current_user)")
            .scalar()
            .await
            .unwrap();

        (cycle, goal_id, signed_in.unwrap())
    })
    .await;
    let (database, role) = signed_in.split_once(' ').unwrap();
    let mut url = crate::testing::server();
    url.set_path(database);
    url.set_username(role).unwrap();
    url.set_password(Some(crate::testing::SHARED_PASSWORD)).unwrap();
    for connection in ["opener", "recorder"] {
        db::manager().add_connection(
            connection.to_owned(),
            ConnectionConfig::new(url.as_str())
                .max_connections(1)
                .initialize("SET search_path TO hrms"),
        );
    }

    // Reviews are opened and not yet committed while the two are sent.
    let opening = tokio::sync::Semaphore::new(0);
    let opener = db::using_connection(
        "opener".to_owned(),
        Box::pin(async {
            let opened = advance(&office, cycle, CycleStatus::Review).await;
            opening.add_permits(2);
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            commit().await;

            opened
        }),
    );
    let recording = db::using_connection(
        "recorder".to_owned(),
        Box::pin(async {
            opening.acquire().await.unwrap().forget();
            let recorded = manage_checkins::record(
                &ports(),
                &office.tenant,
                &office.budi,
                &person(office.budi_id),
                goal_id,
                Recording {
                    note: "Terlambat".to_owned(),
                    values: Vec::new(),
                    evidence: None,
                    client_key: None,
                },
            )
            .await
            .unwrap();
            // Its locks are let go, or the other writer waits for them for ever.
            commit().await;

            recorded
        }),
    );
    let editing = async {
        opening.acquire().await.unwrap().forget();
        in_tenant("maju-jaya", async || {
            let mut details = goal(100);
            details.title = "Diubah belakangan".to_owned();

            let edited = manage_goals::update(
                &ports(),
                &office.tenant,
                &office.budi,
                &person(office.budi_id),
                goal_id,
                details,
            )
            .await
            .unwrap();
            commit().await;

            edited
        })
        .await
    };
    let (opened, recorded, edited) = tokio::join!(opener, recording, editing);

    assert_eq!(opened, Ok(()));
    assert!(recorded.is_err(), "{recorded:?}");
    assert_eq!(edited, Err(GoalRefusal::Closed));
    let status = in_tenant("maju-jaya", async || {
        manage_goals::plan(&ports(), &office.tenant, &hr(), cycle, office.budi_id)
            .await
            .unwrap()
            .ok()
            .unwrap()
            .participant
            .plan
            .status
    })
    .await;
    assert_eq!(status, PlanStatus::Approved);
}
