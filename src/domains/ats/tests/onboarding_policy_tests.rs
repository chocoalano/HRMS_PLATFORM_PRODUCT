//! The rules of turning a hired candidate into an employee and of their first days, without a
//! database.

use laravel::time::civil::{Date, date};

use crate::domains::ats::{
    ConversionMode, EmployeeContact, OnboardingRefusal, Readiness, RequisitionStatus, SameAs, Task, TaskGroup,
    TaskKind, TaskNotice, TaskStatus, TemplateItem, default_template, due_date, due_notice, may_complete, may_work,
    readiness, same_person, seat_free, starts_later, takes_hires, validate_template, waiting_on,
};

fn item(title: &str, depends_on: &[u32]) -> TemplateItem {
    TemplateItem {
        title: title.to_owned(),
        group: TaskGroup::It,
        kind: TaskKind::Other,
        due_days: 0,
        owner_employee_id: None,
        requires_evidence: false,
        depends_on: depends_on.to_vec(),
    }
}

fn task(id: u64, depends_on: &[u64], status: TaskStatus) -> Task {
    Task {
        id,
        conversion_id: 1,
        employee_id: 7,
        position: id as u32,
        title: format!("Tugas {id}"),
        group: TaskGroup::It,
        kind: TaskKind::Other,
        due_on: date(2027, 1, 4),
        owner_employee_id: Some(3),
        requires_evidence: false,
        depends_on: depends_on.to_vec(),
        status,
        note: None,
        amount: None,
        evidence: None,
        done_by_sub: None,
        done_at: None,
        reminded_on: None,
        escalated_on: None,
    }
}

#[test]
fn a_template_needs_a_name_and_between_one_and_fifty_tasks() {
    let one = [item("Email", &[])];

    assert_eq!(validate_template("Bawaan", &one), Ok(()));
    assert_eq!(validate_template("  ", &one), Err(OnboardingRefusal::BadName));
    assert_eq!(
        validate_template(&"n".repeat(121), &one),
        Err(OnboardingRefusal::BadName)
    );
    assert_eq!(validate_template("Bawaan", &[]), Err(OnboardingRefusal::BadItems));
    let many = vec![item("Email", &[]); 51];
    assert_eq!(validate_template("Bawaan", &many), Err(OnboardingRefusal::BadItems));
}

#[test]
fn a_task_of_a_template_needs_a_title_and_a_sane_due_day() {
    assert_eq!(
        validate_template("Bawaan", &[item(" ", &[])]),
        Err(OnboardingRefusal::BadTitle)
    );
    for (days, fine) in [(-90, true), (365, true), (-91, false), (366, false)] {
        let mut one = item("Email", &[]);
        one.due_days = days;
        let judged = validate_template("Bawaan", &[one]);
        assert_eq!(judged.is_ok(), fine, "{days}: {judged:?}");
    }
}

#[test]
fn dependencies_name_other_tasks_of_the_template_and_never_go_round() {
    // What each task waits for, by position from 1, and what is said of the whole.
    type Case<'a> = (&'a [&'a [u32]], Result<(), OnboardingRefusal>);
    let cases: [Case; 6] = [
        (&[&[], &[1]], Ok(())),
        // A task may wait for one listed after it.
        (&[&[2], &[]], Ok(())),
        (&[&[1]], Err(OnboardingRefusal::Circular)),
        (&[&[2], &[1]], Err(OnboardingRefusal::Circular)),
        (&[&[2], &[3], &[1]], Err(OnboardingRefusal::Circular)),
        (&[&[], &[3]], Err(OnboardingRefusal::BadDependency)),
    ];
    for (tasks, expected) in cases {
        let items: Vec<TemplateItem> = tasks.iter().map(|depends| item("Tugas", depends)).collect();
        assert_eq!(validate_template("Bawaan", &items), expected, "{tasks:?}");
    }
}

#[test]
fn the_usual_template_covers_the_first_day_and_holds_together() {
    let usual = default_template();

    assert_eq!(validate_template(&usual.name, &usual.items), Ok(()));
    for kind in [
        TaskKind::Email,
        TaskKind::Laptop,
        TaskKind::AccessCard,
        TaskKind::Documents,
        TaskKind::Orientation,
        TaskKind::Profile,
    ] {
        assert!(usual.items.iter().any(|one| one.kind == kind), "{kind:?}");
    }
    assert!(usual.items.iter().any(|one| one.title == "Lengkapi data karyawan"));
    assert!(usual.items.iter().any(|one| !one.depends_on.is_empty()));
    assert!(usual.items.iter().any(|one| one.requires_evidence));
}

#[test]
fn a_task_waits_for_what_it_depends_on() {
    let waiting = task(2, &[1], TaskStatus::Open);
    let open = [task(1, &[], TaskStatus::Open), waiting.clone()];
    let done = [task(1, &[], TaskStatus::Done), waiting.clone()];

    assert_eq!(waiting_on(&waiting, &open), vec![1]);
    assert_eq!(may_complete(&waiting, &open, false), Err(OnboardingRefusal::Waiting));
    assert_eq!(waiting_on(&waiting, &done), Vec::<u64>::new());
    assert_eq!(may_complete(&waiting, &done, false), Ok(()));
}

#[test]
fn a_task_that_wants_proof_is_not_done_without_it() {
    let mut wanting = task(1, &[], TaskStatus::Open);
    wanting.requires_evidence = true;

    assert_eq!(
        may_complete(&wanting, &[wanting.clone()], false),
        Err(OnboardingRefusal::NeedsEvidence)
    );
    assert_eq!(may_complete(&wanting, &[wanting.clone()], true), Ok(()));
}

#[test]
fn a_due_day_counts_from_the_first_day_of_work() {
    assert_eq!(due_date(date(2027, 1, 4), -3), date(2027, 1, 1));
    assert_eq!(due_date(date(2027, 1, 4), 0), date(2027, 1, 4));
    assert_eq!(due_date(date(2026, 12, 29), 7), date(2027, 1, 5));
}

#[test]
fn readiness_reads_every_task_of_a_kind() {
    let today = date(2027, 1, 5);
    let laptop = |status: TaskStatus, due: Date| {
        let mut one = task(1, &[], status);
        one.kind = TaskKind::Laptop;
        one.due_on = due;
        one
    };

    assert_eq!(readiness(&[], TaskKind::Laptop, today), Readiness::Missing);
    let cases = [
        (vec![laptop(TaskStatus::Done, date(2027, 1, 1))], Readiness::Done),
        // Due today is not late yet.
        (vec![laptop(TaskStatus::Open, date(2027, 1, 5))], Readiness::Open),
        (vec![laptop(TaskStatus::Open, date(2027, 1, 4))], Readiness::Late),
        (
            vec![
                laptop(TaskStatus::Done, date(2027, 1, 1)),
                laptop(TaskStatus::Open, date(2027, 1, 9)),
            ],
            Readiness::Open,
        ),
    ];
    for (tasks, expected) in cases {
        assert_eq!(readiness(&tasks, TaskKind::Laptop, today), expected);
    }
}

#[test]
fn owners_are_reminded_the_day_before_and_hr_told_once_it_is_late() {
    let mut one = task(1, &[], TaskStatus::Open);
    one.due_on = date(2027, 1, 5);

    assert_eq!(due_notice(&one, date(2027, 1, 3)), None);
    assert_eq!(due_notice(&one, date(2027, 1, 4)), Some(TaskNotice::Remind));
    assert_eq!(due_notice(&one, date(2027, 1, 5)), Some(TaskNotice::Remind));
    assert_eq!(due_notice(&one, date(2027, 1, 6)), Some(TaskNotice::Escalate));
    one.reminded_on = Some(date(2027, 1, 4));
    assert_eq!(due_notice(&one, date(2027, 1, 5)), None);
    assert_eq!(due_notice(&one, date(2027, 1, 6)), Some(TaskNotice::Escalate));
    one.escalated_on = Some(date(2027, 1, 6));
    assert_eq!(due_notice(&one, date(2027, 1, 7)), None);
    one.status = TaskStatus::Done;
    one.escalated_on = None;
    assert_eq!(due_notice(&one, date(2027, 1, 7)), None);
}

#[test]
fn only_a_requisition_that_still_stands_takes_a_hire() {
    use RequisitionStatus as Status;
    let cases = [
        (Status::Draft, false),
        (Status::Pending, false),
        (Status::Approved, false),
        (Status::Open, true),
        (Status::OnHold, true),
        (Status::Filled, true),
        (Status::Closed, true),
        (Status::Cancelled, false),
        (Status::Rejected, false),
    ];
    for (status, takes) in cases {
        assert_eq!(takes_hires(status), takes, "{status:?}");
    }
}

#[test]
fn a_seat_someone_else_accepted_is_not_free() {
    assert!(seat_free(2, 0, 0));
    assert!(seat_free(2, 1, 0));
    assert!(!seat_free(2, 2, 0));
    assert!(!seat_free(2, 1, 1));
    assert!(!seat_free(1, 0, 1));
}

#[test]
fn someone_whose_first_day_is_ahead_has_not_started() {
    let today = date(2026, 12, 17);

    assert!(starts_later(date(2026, 12, 18), today));
    assert!(!starts_later(today, today));
    assert!(!starts_later(date(2026, 12, 1), today));
}

#[test]
fn the_same_person_is_found_by_nik_email_or_phone_however_they_were_typed() {
    let others = [
        EmployeeContact {
            id: 1,
            email: Some("Siti@Example.com ".to_owned()),
            phone: None,
        },
        EmployeeContact {
            id: 2,
            email: None,
            phone: Some("0812-3456-7890".to_owned()),
        },
        EmployeeContact {
            id: 3,
            email: Some("lain@example.com".to_owned()),
            phone: Some("0813 0000 0000".to_owned()),
        },
    ];

    let found = same_person(Some("siti@example.com"), Some("+62 812 3456 7890"), &[3], &others);
    assert_eq!(found, vec![(1, SameAs::Email), (2, SameAs::Phone), (3, SameAs::Nik)]);
    assert_eq!(same_person(None, None, &[], &others), Vec::new());
    assert_eq!(
        same_person(Some("baru@example.com"), Some("123"), &[], &others),
        Vec::new()
    );
}

#[test]
fn a_conversion_is_of_a_new_record_or_of_one_there_is() {
    assert_eq!(ConversionMode::Created.as_str(), "created");
    assert_eq!(ConversionMode::parse("linked"), Some(ConversionMode::Linked));
    assert_eq!(ConversionMode::parse("other"), None);
}

#[test]
fn a_task_is_worked_by_whoever_it_was_given_to_and_what_they_hold() {
    let owned = |group, owner| {
        let mut one = task(1, &[], TaskStatus::Open);
        one.group = group;
        one.owner_employee_id = owner;
        one.employee_id = 9;
        one
    };

    // The technical and facility work needs the permission as well as the assignment.
    assert!(may_work(&owned(TaskGroup::It, Some(4)), 4, true));
    assert!(!may_work(&owned(TaskGroup::It, Some(4)), 4, false));
    assert!(!may_work(&owned(TaskGroup::Ga, Some(4)), 5, true));
    // A manager's and the new person's own come with who they are.
    assert!(may_work(&owned(TaskGroup::Manager, Some(4)), 4, false));
    assert!(may_work(&owned(TaskGroup::Employee, None), 9, false));
    assert!(!may_work(&owned(TaskGroup::Employee, Some(9)), 4, true));
}
