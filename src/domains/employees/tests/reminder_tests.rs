//! Email about contracts that are about to end: who gets it, when, and only once.

use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::civil::Date;
use serde_json::{Value, json};

use crate::domains::employees::records::{Employee, EmploymentChange};
use crate::domains::employees::{EmployeeStatus, EmploymentType, ReminderDigest, ports, report_attention};
use crate::domains::organization::{LineKind, NewLine, manage_reporting, ports as organization};
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::notifications::{InAppNotification, settings as notification_settings};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::{suspends, told_to, works_at};
use crate::testing::fixtures::{self as common, add_branch, create, platform, sign_in, tenant_id};

async fn local_tenant() -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")),
        create!(Tenant { name: "maju-jaya", .. }),
    )
    .await
    .unwrap()
}

/// Days from today.
fn in_days(days: i64) -> Date {
    let today: Date = crate::shared::tenancy::today();

    today.checked_add(days.days()).unwrap()
}

/// The person has visited Maju Jaya and holds exactly these permissions there.
async fn holds(app: &Application, sub: &str, permissions: &[&str]) -> TestResponse {
    let platform = platform();
    let _fake = platform.serve();
    let cookies = sign_in(app, &platform, sub).await;
    if sub == "sub-sari" {
        app.post("/workspace")
            .with_cookies_from(&cookies)
            .form([("tenant", tenant_id("maju-jaya"))])
            .await
            .assert_redirect();
    }
    app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();

    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
        let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
        access::sync_access(&user, &local_tenant().await, &[], &permissions)
            .await
            .unwrap();
    })
    .await;

    cookies
}

async fn budi_holds(app: &Application, permissions: &[&str]) -> TestResponse {
    holds(app, "sub-budi", permissions).await
}

async fn born(employee: &Employee, birth_date: Date) {
    common::in_tenant("maju-jaya", async || {
        update!(Employee::query().filter(Employee::id.eq(employee.id)) { birth_date: Some(birth_date) })
            .await
            .unwrap();
    })
    .await;
}

async fn employee(number: &str, name: &str, status: EmployeeStatus) -> Employee {
    common::in_tenant("maju-jaya", async || {
        create!(Employee {
            tenant_id: local_tenant().await.id,
            employee_number: number,
            full_name: name,
            status: status,
        })
        .await
        .unwrap()
    })
    .await
}

/// A change already in force, ending on `end` when it has one.
async fn agreement(employee: &Employee, kind: EmploymentType, effective: Date, end: Option<Date>) {
    common::in_tenant("maju-jaya", async || {
        create!(EmploymentChange {
            tenant_id: employee.tenant_id,
            employee_id: employee.id,
            employment_type: kind,
            contract_end: end,
            effective_date: effective,
            reason: "Perjanjian",
            recorded_by_sub: "sub-budi",
            applied_at: Some(laravel::now().timestamp()),
        })
        .await
        .unwrap();
    })
    .await;
}

async fn contract_ending(employee: &Employee, days: i64) {
    agreement(employee, EmploymentType::Contract, in_days(-300), Some(in_days(days))).await;
}

#[laravel::test(app = create)]
async fn a_contract_ending_soon_is_sent_once_to_those_who_may_act(app: Application) {
    app.freeze_time();
    let mail = mail::fake();
    budi_holds(&app, &[permission::EMPLOYEES_UPDATE]).await;
    let sari = employee("E-001", "Sari Dewi", EmployeeStatus::Active).await;
    contract_ending(&sari, 30).await;

    app.command("hr:remind").await.assert_successful();
    app.command("hr:remind").await.assert_successful();

    mail.assert_queued_times::<ReminderDigest>(1);
    mail.assert_queued_where::<ReminderDigest>(|sent| {
        sent.has_to("budi@example.test")
            && sent
                .html()
                .is_some_and(|html| html.contains("Sari Dewi") && html.contains("E-001") && html.contains("Maju Jaya"))
    });
}

#[laravel::test(app = create)]
async fn nobody_without_the_permission_is_written_to_and_it_goes_out_once_someone_may_act(app: Application) {
    app.freeze_time();
    let mail = mail::fake();
    budi_holds(&app, &[permission::EMPLOYEES_VIEW]).await;
    let sari = employee("E-001", "Sari Dewi", EmployeeStatus::Active).await;
    contract_ending(&sari, 10).await;

    app.command("hr:remind").await.assert_successful();
    mail.assert_nothing_sent();

    budi_holds(&app, &[permission::EMPLOYEES_UPDATE]).await;
    app.command("hr:remind").await.assert_successful();
    mail.assert_queued_times::<ReminderDigest>(1);
}

#[laravel::test(app = create)]
async fn each_step_before_the_end_is_sent_once_even_after_a_missed_day(app: Application) {
    app.freeze_time();
    let mail = mail::fake();
    budi_holds(&app, &[permission::EMPLOYEES_UPDATE]).await;
    let sari = employee("E-001", "Sari Dewi", EmployeeStatus::Active).await;
    // Twenty days left: the thirty day notice was missed and still goes out.
    contract_ending(&sari, 20).await;

    for (days_on, sent_so_far) in [(0, 1), (1, 1), (5, 2), (1, 2), (6, 3), (6, 4), (1, 4)] {
        app.travel(days_on.days());
        app.command("hr:remind").await.assert_successful();

        mail.assert_queued_times::<ReminderDigest>(sent_so_far);
    }
}

#[laravel::test(app = create)]
async fn contracts_far_off_replaced_or_of_someone_who_left_say_nothing(app: Application) {
    app.freeze_time();
    let mail = mail::fake();
    budi_holds(&app, &[permission::EMPLOYEES_UPDATE]).await;

    let far = employee("E-001", "Sari Dewi", EmployeeStatus::Active).await;
    contract_ending(&far, 91).await;
    let over = employee("E-002", "Andi Pratama", EmployeeStatus::Active).await;
    contract_ending(&over, -1).await;
    let left = employee("E-003", "Rina Marlina", EmployeeStatus::Terminated).await;
    contract_ending(&left, 10).await;
    let renewed = employee("E-004", "Dewa Putra", EmployeeStatus::Active).await;
    contract_ending(&renewed, 10).await;
    agreement(&renewed, EmploymentType::Permanent, in_days(0), None).await;

    app.command("hr:remind").await.assert_successful();

    mail.assert_nothing_sent();
}

#[laravel::test(app = create)]
async fn one_email_lists_everyone_who_is_due(app: Application) {
    app.freeze_time();
    let mail = mail::fake();
    budi_holds(&app, &[permission::EMPLOYEES_UPDATE]).await;
    let sari = employee("E-001", "Sari Dewi", EmployeeStatus::Active).await;
    contract_ending(&sari, 14).await;
    let andi = employee("E-002", "Andi Pratama", EmployeeStatus::Active).await;
    contract_ending(&andi, 7).await;

    app.command("hr:remind").await.assert_successful();

    mail.assert_queued_times::<ReminderDigest>(1);
    mail.assert_queued_where::<ReminderDigest>(|sent| {
        sent.html()
            .is_some_and(|html| html.contains("Sari Dewi") && html.contains("Andi Pratama"))
    });
}

#[laravel::test(app = create)]
async fn reminding_runs_every_day(app: Application) {
    app.command("schedule:list")
        .await
        .assert_successful()
        .assert_output_contains("hr:remind");
}

#[laravel::test(app = create)]
async fn a_birthday_is_reminded_like_anything_else_that_is_coming(app: Application) {
    app.freeze_time();
    let mail = mail::fake();
    budi_holds(&app, &[permission::EMPLOYEES_UPDATE]).await;
    let sari = employee("E-001", "Sari Dewi", EmployeeStatus::Active).await;
    // The same day and month, many years ago.
    let day = in_days(14);
    born(&sari, day.checked_sub(28.years()).unwrap()).await;
    let gone = employee("E-002", "Andi Pratama", EmployeeStatus::Resigned).await;
    born(&gone, day.checked_sub(28.years()).unwrap()).await;

    app.command("hr:remind").await.assert_successful();
    app.command("hr:remind").await.assert_successful();

    mail.assert_queued_times::<ReminderDigest>(1);
    mail.assert_queued_where::<ReminderDigest>(|sent| {
        sent.html().is_some_and(|html| {
            html.contains("Ulang tahun Sari Dewi") && html.contains("14 hari lagi") && !html.contains("Andi")
        })
    });
}

#[laravel::test(app = create)]
async fn the_last_week_also_reaches_those_who_manage_access(app: Application) {
    app.freeze_time();
    let mail = mail::fake();
    budi_holds(&app, &[permission::EMPLOYEES_UPDATE]).await;
    holds(&app, "sub-sari", &[permission::PERMISSIONS_MANAGE]).await;
    let sari = employee("E-001", "Sari Dewi", EmployeeStatus::Active).await;
    contract_ending(&sari, 14).await;

    app.command("hr:remind").await.assert_successful();
    mail.assert_queued_times::<ReminderDigest>(1);

    app.travel(7.days());
    app.command("hr:remind").await.assert_successful();

    mail.assert_queued_times::<ReminderDigest>(3);
    mail.assert_queued_where::<ReminderDigest>(|sent| sent.has_to("sari@example.test"));
}

#[laravel::test(app = create)]
async fn a_reminder_also_waits_in_the_bell_until_it_is_read(app: Application) {
    app.freeze_time();
    let _mail = mail::fake();
    let cookies = budi_holds(&app, &[permission::EMPLOYEES_UPDATE]).await;
    let sari = employee("E-001", "Sari Dewi", EmployeeStatus::Active).await;
    contract_ending(&sari, 30).await;

    app.command("hr:remind").await.assert_successful();
    app.command("hr:remind").await.assert_successful();

    let notices = common::in_tenant("maju-jaya", async || InAppNotification::query().get().await.unwrap()).await;
    assert_eq!(notices.len(), 1);
    assert!(notices[0].title.contains("Sari Dewi"));
    assert_eq!(
        notices[0].link.as_deref(),
        Some(format!("/employees/{}", sari.id).as_str())
    );
    assert!(notices[0].read_at.is_none());

    let page = app.get("/notifications").with_cookies_from(&cookies).await;
    page.assert_ok();
    page.assert_inertia()
        .satisfies("auth", |auth: Value| auth["unread"] == 1)
        .satisfies("notifications", |list: Value| {
            list["data"][0]["title"]
                .as_str()
                .is_some_and(|title| title.contains("Sari Dewi"))
        });
}

/// `manager` is the primary manager of `employee` from a month ago.
async fn reports_to(employee: &Employee, manager: &Employee) {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant().await;
        let actor = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        let line = NewLine {
            employee_id: employee.id,
            manager_id: Some(manager.id),
            kind: LineKind::Primary,
            effective_from: in_days(-30),
            reason: "Susunan tim".to_owned(),
        };
        manage_reporting::add_approved(&organization(), &tenant, &actor, "sub-lain", line)
            .await
            .unwrap()
            .unwrap();
    })
    .await;
}

/// The employee signs in with this person's account.
async fn linked(employee: &Employee, sub: &str) {
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
        update!(Employee::query().filter(Employee::id.eq(employee.id)) { user_id: Some(user.id) })
            .await
            .unwrap();
    })
    .await;
}

#[laravel::test(app = create)]
async fn agreements_are_reminded_from_ninety_days_and_birthdays_as_before(app: Application) {
    app.freeze_time();
    let mail = mail::fake();
    budi_holds(&app, &[permission::EMPLOYEES_UPDATE]).await;
    let sari = employee("E-001", "Sari Dewi", EmployeeStatus::Active).await;
    contract_ending(&sari, 90).await;
    let andi = employee("E-002", "Andi Pratama", EmployeeStatus::Active).await;
    agreement(&andi, EmploymentType::Probation, in_days(-30), Some(in_days(60))).await;
    born(&sari, in_days(60).checked_sub(28.years()).unwrap()).await;

    app.command("hr:remind").await.assert_successful();

    mail.assert_queued_where::<ReminderDigest>(|sent| {
        sent.html().is_some_and(|html| {
            html.contains("Kontrak Sari Dewi")
                && html.contains("Masa percobaan Andi Pratama")
                && !html.contains("Ulang tahun")
        })
    });

    // Sixty days before is a step of its own.
    app.travel(30.days());
    app.command("hr:remind").await.assert_successful();
    mail.assert_queued_times::<ReminderDigest>(2);
}

#[laravel::test(app = create)]
async fn a_manager_with_an_account_hears_about_their_own_people(app: Application) {
    app.freeze_time();
    let mail = mail::fake();
    budi_holds(&app, &[permission::EMPLOYEES_UPDATE]).await;
    holds(&app, "sub-sari", &[]).await;
    let manager = employee("E-001", "Bela Putri", EmployeeStatus::Active).await;
    linked(&manager, "sub-sari").await;
    let theirs = employee("E-002", "Dewa Putra", EmployeeStatus::Active).await;
    contract_ending(&theirs, 30).await;
    reports_to(&theirs, &manager).await;
    let other = employee("E-003", "Rina Marlina", EmployeeStatus::Active).await;
    contract_ending(&other, 30).await;

    app.command("hr:remind").await.assert_successful();
    app.command("hr:remind").await.assert_successful();

    mail.assert_queued_times::<ReminderDigest>(2);
    mail.assert_queued_where::<ReminderDigest>(|sent| {
        sent.has_to("sari@example.test")
            && sent
                .html()
                .is_some_and(|html| html.contains("Dewa Putra") && !html.contains("Rina"))
    });
    // They open their team, not a record they have no permission to read.
    let links: Vec<String> = common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        InAppNotification::query()
            .filter(InAppNotification::user_sub.eq(user.sub.clone()))
            .get()
            .await
            .unwrap()
            .into_iter()
            .filter_map(|notice| notice.link.clone())
            .collect()
    })
    .await;
    assert_eq!(links, ["/team"]);
}

#[laravel::test(app = create)]
async fn the_digest_is_not_mailed_to_someone_who_turned_email_off(app: Application) {
    app.freeze_time();
    let mail = mail::fake();
    budi_holds(&app, &[permission::EMPLOYEES_UPDATE]).await;
    common::in_tenant("maju-jaya", async || {
        notification_settings::choose_email(&local_tenant().await, "sub-budi", false)
            .await
            .unwrap();
    })
    .await;
    let sari = employee("E-001", "Sari Dewi", EmployeeStatus::Active).await;
    contract_ending(&sari, 30).await;

    app.command("hr:remind").await.assert_successful();

    mail.assert_queued_times::<ReminderDigest>(0);
    // It still waits in their bell.
    assert_eq!(told_to("sub-budi").await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_manager_who_may_not_sign_in_is_written_nothing(app: Application) {
    app.freeze_time();
    let mail = mail::fake();
    budi_holds(&app, &[permission::EMPLOYEES_UPDATE]).await;
    holds(&app, "sub-sari", &[]).await;
    let manager = employee("E-001", "Bela Putri", EmployeeStatus::Active).await;
    linked(&manager, "sub-sari").await;
    let theirs = employee("E-002", "Dewa Putra", EmployeeStatus::Active).await;
    contract_ending(&theirs, 30).await;
    reports_to(&theirs, &manager).await;
    suspends("sub-sari").await;

    app.command("hr:remind").await.assert_successful();

    mail.assert_queued_times::<ReminderDigest>(1);
    assert!(told_to("sub-sari").await.is_empty());
}

/// The links of what the account was told in Maju Jaya.
async fn links_of(sub: &str) -> Vec<Option<String>> {
    let sub = sub.to_owned();
    common::in_tenant("maju-jaya", async || {
        InAppNotification::query()
            .filter(InAppNotification::user_sub.eq(sub))
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|notice| notice.link)
            .collect()
    })
    .await
}

#[laravel::test(app = create)]
async fn hr_of_a_branch_is_reminded_of_their_branch_alone(app: Application) {
    app.freeze_time();
    let mail = mail::fake();
    budi_holds(&app, &[permission::EMPLOYEES_UPDATE]).await;
    let sari = holds(&app, "sub-sari", &[permission::PERMISSIONS_MANAGE]).await;
    let west = add_branch("maju-jaya", "MAJU", "Cabang Barat", false);
    let east = add_branch("maju-jaya", "MAJU", "Cabang Timur", false);
    let near = employee("E-001", "Wati Barat", EmployeeStatus::Active).await;
    works_at(near.id, west).await;
    contract_ending(&near, 30).await;
    let far = employee("E-002", "Tono Timur", EmployeeStatus::Active).await;
    works_at(far.id, east).await;
    contract_ending(&far, 30).await;
    let budi = common::in_tenant("maju-jaya", async || {
        User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap()
    })
    .await;
    let platform = platform();
    let _fake = platform.serve();
    app.put(format!("/people/{}/branches", budi.id))
        .with_cookies_from(&sari)
        .json(json!({ "tenant": tenant_id("maju-jaya"), "branch_ids": [west] }))
        .await
        .assert_redirect();

    app.command("hr:remind").await.assert_successful();

    mail.assert_queued_times::<ReminderDigest>(1);
    mail.assert_queued_where::<ReminderDigest>(|sent| {
        sent.has_to("budi@example.test")
            && sent
                .html()
                .is_some_and(|html| html.contains("Wati Barat") && !html.contains("Tono Timur"))
    });
    assert_eq!(links_of("sub-budi").await, [Some(format!("/employees/{}", near.id))]);
}

#[laravel::test(app = create)]
async fn one_who_only_gives_permissions_is_given_no_way_into_the_record(app: Application) {
    app.freeze_time();
    budi_holds(&app, &[permission::PERMISSIONS_MANAGE]).await;
    let sari = employee("E-001", "Sari Dewi", EmployeeStatus::Active).await;
    contract_ending(&sari, 5).await;

    app.command("hr:remind").await.assert_successful();

    assert_eq!(links_of("sub-budi").await, [None]);
}

/// Taken on, not yet started: there is no birthday at work or agreement to renew yet.
#[laravel::test(app = create)]
async fn someone_still_to_start_gets_no_birthday_or_contract_reminder(app: Application) {
    app.freeze_time();
    let mail = mail::fake();
    budi_holds(&app, &[permission::EMPLOYEES_UPDATE]).await;
    let coming = employee("E-001", "Sari Dewi", EmployeeStatus::Incoming).await;
    born(&coming, in_days(14).checked_sub(28.years()).unwrap()).await;
    agreement(&coming, EmploymentType::Contract, in_days(-1), Some(in_days(30))).await;

    app.command("hr:remind").await.assert_successful();

    mail.assert_queued_times::<ReminderDigest>(0);
    let attention = common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant().await;
        report_attention::run(&ports(), TenantScope::of(&tenant), crate::shared::tenancy::today())
            .await
            .unwrap()
    })
    .await;
    assert!(attention.contracts.is_empty());
}
