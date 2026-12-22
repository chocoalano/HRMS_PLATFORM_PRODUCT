//! The use cases against a tenant database, with the real organization: whom rules take in, as
//! people join, move, are still to start or have left, and what the daily job does about it.

use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use sso_sas::testing::FakePlatform;

use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::domains::lms::{
    AssignRefusal, Assigning, CourseSettings, Creating, Enrollee, LessonDraft, LessonKind, RuleTarget, Source,
    assign_courses, manage_content, manage_courses, ports,
};
use crate::domains::organization::records::{Department, Position};
use crate::domains::organization::{self, DepartmentDetails, PositionDetails, manage_structure};
use crate::shared::auth::User;
use crate::shared::events::OutboxEvent;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::{
    Person, SELF, employee, leaves, set_position, tenant, told_to, works_at, works_in,
};
use crate::testing::fixtures::{add_branch, create, in_tenant, platform};

struct Office {
    tenant: Tenant,
    sari: User,
    budi_id: u64,
}

async fn office(app: &Application, platform: &FakePlatform) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    Person::with(app, platform, "sub-sari", &SELF).await;
    Person::with(app, platform, "sub-budi", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    works_in(budi_id, "Operasional").await;

    Office {
        tenant: tenant().await,
        sari: User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap(),
        budi_id,
    }
}

async fn standing(employee: u64, status: EmployeeStatus) {
    in_tenant("maju-jaya", async || {
        update!(Employee::query().filter(Employee::id.eq(employee)) { status: status })
            .await
            .unwrap();
    })
    .await;
}

/// A course of one text lesson, published or still a draft.
async fn course(office: &Office, title: &str, publish: bool) -> u64 {
    let (tenant, user) = (&office.tenant, &office.sari);
    in_tenant("maju-jaya", async || {
        let ports = ports();
        let asked = Creating {
            title: title.to_owned(),
            description: String::new(),
            settings: CourseSettings {
                mandatory: true,
                due_days: Some(14),
                certificate: true,
                validity_months: None,
                renew_days: 30,
            },
            client_key: None,
        };
        let course = manage_courses::create(&ports, tenant, user, asked)
            .await
            .unwrap()
            .unwrap();
        let chapter = manage_content::add_chapter(&ports, tenant, user, course, "Bab")
            .await
            .unwrap()
            .unwrap();
        let draft = LessonDraft {
            kind: LessonKind::Text,
            title: "Materi".to_owned(),
            body: Some("Isi".to_owned()),
            url: None,
            file: None,
        };
        manage_content::add_lesson(&ports, tenant, user, chapter, draft)
            .await
            .unwrap()
            .unwrap();
        if publish {
            manage_courses::publish(&ports, tenant, user, course)
                .await
                .unwrap()
                .unwrap();
        }

        course
    })
    .await
}

async fn rule(office: &Office, course: u64, target: RuleTarget) -> Result<u32, AssignRefusal> {
    in_tenant("maju-jaya", async || {
        assign_courses::add_rule(&ports(), &office.tenant, &office.sari, course, target)
            .await
            .unwrap()
    })
    .await
}

async fn assign(office: &Office, course: u64, people: &[u64], due_on: Option<&str>) -> Result<u32, AssignRefusal> {
    let asked = Assigning {
        employee_ids: people.to_vec(),
        due_on: due_on.map(|day| day.parse().unwrap()),
    };
    in_tenant("maju-jaya", async || {
        assign_courses::assign(&ports(), &office.tenant, &office.sari, course, asked)
            .await
            .unwrap()
    })
    .await
}

async fn enrolled(office: &Office, course: u64) -> Vec<Enrollee> {
    in_tenant("maju-jaya", async || {
        assign_courses::enrollees(&ports(), TenantScope::of(&office.tenant), course)
            .await
            .unwrap()
    })
    .await
}

async fn who(office: &Office, course: u64) -> Vec<(u64, Source)> {
    enrolled(office, course)
        .await
        .into_iter()
        .map(|one| (one.enrollment.employee_id, one.enrollment.source))
        .collect()
}

async fn daily(app: &Application) {
    app.command("lms:assign").await.assert_successful();
}

async fn assigned_events() -> usize {
    in_tenant("maju-jaya", async || {
        OutboxEvent::query()
            .filter(OutboxEvent::name.eq("hrms.lms.course_assigned.v1"))
            .get()
            .await
            .unwrap()
            .len()
    })
    .await
}

#[laravel::test(app = create)]
async fn rules_assign_once_and_never_to_the_gone_or_the_not_yet_started(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    Box::pin(rules(&app, &platform)).await;
}

async fn rules(app: &Application, platform: &FakePlatform) {
    let office = office(app, platform).await;
    let incoming = employee("E-2", "Dodi", "2026-12-15", None).await;
    works_in(incoming, "Operasional").await;
    standing(incoming, EmployeeStatus::Incoming).await;
    let gone = employee("E-3", "Eka", "2020-01-06", None).await;
    works_in(gone, "Operasional").await;
    leaves(gone).await;
    let course = course(&office, "K3", true).await;

    let taken = rule(&office, course, RuleTarget::Department(" operasional ".to_owned())).await;
    assert_eq!(taken, Ok(1));
    let first = enrolled(&office, course).await;
    assert_eq!(who(&office, course).await, [(office.budi_id, Source::Department)]);
    assert_eq!(first[0].enrollment.due_on, Some("2026-12-28".parse().unwrap()));
    let told = told_to("sub-budi").await;
    assert_eq!(told.len(), 1);
    assert!(told[0].0.contains("K3"), "{told:?}");

    daily(app).await;
    daily(app).await;
    assert_eq!(who(&office, course).await.len(), 1);
    assert_eq!(told_to("sub-budi").await.len(), 1);
    assert_eq!(assigned_events().await, 1);

    let newcomer = employee("E-4", "Fajar", "2026-12-01", None).await;
    works_in(newcomer, "Operasional").await;
    daily(app).await;
    daily(app).await;
    assert_eq!(who(&office, course).await.len(), 2);
    assert_eq!(assigned_events().await, 2);

    // Taken back by hand, a rule does not put it back; L&D can.
    let fajar = enrolled(&office, course)
        .await
        .into_iter()
        .find(|one| one.enrollment.employee_id == newcomer)
        .unwrap()
        .enrollment
        .id;
    in_tenant("maju-jaya", async || {
        assign_courses::cancel(&ports(), &office.tenant, &office.sari, fajar)
            .await
            .unwrap()
            .unwrap();
    })
    .await;
    daily(app).await;
    assert_eq!(who(&office, course).await.len(), 1);
    assert_eq!(assign(&office, course, &[newcomer], Some("2027-01-31")).await, Ok(1));
    let again = enrolled(&office, course).await;
    let again = again.iter().find(|one| one.enrollment.id == fajar).unwrap();
    assert_eq!(again.enrollment.due_on, Some("2027-01-31".parse().unwrap()));

    assert_eq!(
        rule(&office, course, RuleTarget::Department("Operasional".to_owned())).await,
        Err(AssignRefusal::DuplicateRule)
    );
    assert_eq!(
        rule(&office, course, RuleTarget::Branch("  ".to_owned())).await,
        Err(AssignRefusal::BadRule)
    );
    assert_eq!(
        assign(&office, course, &[newcomer], None).await,
        Err(AssignRefusal::AlreadyEnrolled)
    );
    assert_eq!(
        assign(&office, course, &[incoming], None).await,
        Err(AssignRefusal::NotEligible)
    );
    assert_eq!(
        assign(&office, course, &[gone], None).await,
        Err(AssignRefusal::NotEligible)
    );
    assert_eq!(
        assign(&office, course, &[office.budi_id], Some("2026-12-13")).await,
        Err(AssignRefusal::BadDueDate)
    );
}

#[laravel::test(app = create)]
async fn orientation_waits_for_the_first_day_and_every_kind_of_rule_works(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    Box::pin(orientation(&app, &platform)).await;
}

async fn orientation(app: &Application, platform: &FakePlatform) {
    let office = office(app, platform).await;
    let orientation = course(&office, "Orientasi", true).await;
    let newcomer = employee("E-2", "Gita", "2026-12-15", None).await;
    standing(newcomer, EmployeeStatus::Incoming).await;

    let since = "2026-12-14".parse().unwrap();
    assert_eq!(rule(&office, orientation, RuleTarget::NewHire { since }).await, Ok(0));
    daily(app).await;
    assert!(who(&office, orientation).await.is_empty());

    app.travel_to("2026-12-15T02:00:00Z".parse::<Timestamp>().unwrap());
    standing(newcomer, EmployeeStatus::Active).await;
    daily(app).await;
    assert_eq!(who(&office, orientation).await, [(newcomer, Source::NewHire)]);
    assert_eq!(
        enrolled(&office, orientation).await[0].enrollment.due_on,
        Some("2026-12-29".parse().unwrap())
    );

    // A record names its branch both in words and by the structure, as an employment change writes it.
    let branch = add_branch("maju-jaya", "PT", "Bandung", false);
    works_at(office.budi_id, branch).await;
    in_tenant("maju-jaya", async || {
        update!(Employee::query().filter(Employee::id.eq(office.budi_id)) {
            branch: Some("Bandung".to_owned()),
        })
        .await
        .unwrap();
    })
    .await;
    let by_branch = course(&office, "Cabang", true).await;
    assert_eq!(
        rule(&office, by_branch, RuleTarget::Branch("Bandung".to_owned())).await,
        Ok(1)
    );
    assert_eq!(who(&office, by_branch).await, [(office.budi_id, Source::Branch)]);

    set_position(newcomer, "Teknisi").await;
    let by_position = course(&office, "Jabatan", true).await;
    assert_eq!(
        rule(&office, by_position, RuleTarget::Position("teknisi".to_owned())).await,
        Ok(1)
    );
    assert_eq!(who(&office, by_position).await, [(newcomer, Source::Position)]);

    // A draft takes rules, and enrols when it is published.
    let draft = course(&office, "Belum terbit", false).await;
    assert_eq!(
        rule(&office, draft, RuleTarget::Department("Operasional".to_owned())).await,
        Ok(0)
    );
    assert_eq!(
        assign(&office, draft, &[office.budi_id], None).await,
        Err(AssignRefusal::NotPublished)
    );
    daily(app).await;
    assert!(who(&office, draft).await.is_empty());
    in_tenant("maju-jaya", async || {
        let published = manage_courses::publish(&ports(), &office.tenant, &office.sari, draft)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(published, 1);
    })
    .await;

    // An archived course takes in nobody.
    let retired = course(&office, "Lama", true).await;
    rule(&office, retired, RuleTarget::Department("Keuangan".to_owned()))
        .await
        .unwrap();
    in_tenant("maju-jaya", async || {
        manage_courses::set_archived(&ports(), &office.tenant, &office.sari, retired, true)
            .await
            .unwrap()
            .unwrap();
    })
    .await;
    works_in(office.budi_id, "Keuangan").await;
    daily(app).await;
    assert!(who(&office, retired).await.is_empty());
    assert_eq!(
        assign(&office, retired, &[office.budi_id], None).await,
        Err(AssignRefusal::Archived)
    );
}

/// A rule is for a department or a position, whatever it is called today.
#[laravel::test(app = create)]
async fn rules_follow_a_renamed_department_and_position(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    set_position(office.budi_id, "Teknisi").await;
    let by_department = course(&office, "Keselamatan", true).await;
    let by_position = course(&office, "Listrik", true).await;
    rule(&office, by_department, RuleTarget::Department("Operasional".to_owned()))
        .await
        .unwrap();
    rule(&office, by_position, RuleTarget::Position("Teknisi".to_owned()))
        .await
        .unwrap();

    in_tenant("maju-jaya", async || {
        let organization = organization::ports();
        let (tenant, user) = (&office.tenant, &office.sari);
        let department = DepartmentDetails {
            code: "OPS".to_owned(),
            name: "Operasi".to_owned(),
            parent_id: None,
            head_employee_id: None,
        };
        let id = create!(Department {
            tenant_id: tenant.id,
            code: "OPS",
            name: "Operasional"
        })
        .await
        .unwrap()
        .id;
        manage_structure::save_department(&organization, tenant, user, Some(id), department)
            .await
            .unwrap()
            .unwrap();
        let position = PositionDetails {
            code: "TK".to_owned(),
            title: "Teknisi Lapangan".to_owned(),
            level: 1,
            department_id: None,
            quota: None,
        };
        let id = create!(Position {
            tenant_id: tenant.id,
            code: "TK",
            title: "Teknisi",
            level: 1
        })
        .await
        .unwrap()
        .id;
        manage_structure::save_position(&organization, tenant, user, Some(id), position)
            .await
            .unwrap()
            .unwrap();
    })
    .await;

    let newcomer = employee("E-9", "Rina", "2026-12-01", None).await;
    works_in(newcomer, "Operasi").await;
    set_position(newcomer, "Teknisi Lapangan").await;
    daily(&app).await;

    assert!(
        who(&office, by_department)
            .await
            .contains(&(newcomer, Source::Department))
    );
    assert!(who(&office, by_position).await.contains(&(newcomer, Source::Position)));
}

/// The bell says a thing once for each key, so each new assignment needs a key of its own.
#[laravel::test(app = create)]
async fn someone_assigned_again_is_told_again(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    Box::pin(told_again(&app, &platform)).await;
}

async fn about(word: &str) -> usize {
    told_to("sub-budi")
        .await
        .into_iter()
        .filter(|(title, _)| title.contains(word))
        .count()
}

async fn take_back(office: &Office, enrollment: u64) {
    in_tenant("maju-jaya", async || {
        assign_courses::cancel(&ports(), &office.tenant, &office.sari, enrollment)
            .await
            .unwrap()
            .unwrap();
    })
    .await;
}

async fn told_again(app: &Application, platform: &FakePlatform) {
    let office = office(app, platform).await;
    let course = course(&office, "Ulang", true).await;
    let day = |text: &str| {
        app.travel_to(format!("{text}T02:00:00Z").parse::<Timestamp>().unwrap());
    };
    let daily = async || {
        app.command("lms:daily").await.assert_successful();
    };

    assert_eq!(
        assign(&office, course, &[office.budi_id], Some("2026-12-19")).await,
        Ok(1)
    );
    let own = enrolled(&office, course).await[0].enrollment.id;
    day("2026-12-16");
    daily().await;
    assert_eq!((about("ditugaskan").await, about("harus selesai").await), (1, 1));

    take_back(&office, own).await;
    day("2026-12-17");
    assert_eq!(
        assign(&office, course, &[office.budi_id], Some("2026-12-19")).await,
        Ok(1)
    );
    assert_eq!(about("ditugaskan").await, 2);
    // The same due date as before is reminded of again.
    day("2026-12-18");
    daily().await;
    daily().await;
    assert_eq!(about("harus selesai").await, 2);

    // Another due date on the same day is news too.
    take_back(&office, own).await;
    assert_eq!(
        assign(&office, course, &[office.budi_id], Some("2026-12-30")).await,
        Ok(1)
    );
    take_back(&office, own).await;
    assert_eq!(
        assign(&office, course, &[office.budi_id], Some("2026-12-31")).await,
        Ok(1)
    );
    assert_eq!(about("ditugaskan").await, 4);
}
