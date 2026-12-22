//! Whoever may decide a change is told it waits, and stops being asked once it is decided.

use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use sso_sas::testing::FakePlatform;

use super::common::Approver;
use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::{Employee, EmploymentChange};
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::notifications::InAppNotification;
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::workforce::{told_to, waits_at_most};
use crate::testing::fixtures::{self as common, create, platform, sign_in, sso_tenant, tenant_id};

async fn local_tenant() -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")),
        create!(Tenant { name: "maju-jaya", .. }),
    )
    .await
    .unwrap()
}

/// Budi, who asks: signed in to Maju Jaya with the right to change records.
async fn asker(app: &Application, platform: &FakePlatform) -> TestResponse {
    let budi = sign_in(app, platform, "sub-budi").await;
    app.get("/dashboard").with_cookies_from(&budi).await.assert_ok();
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        let permissions = [permission::EMPLOYEES_VIEW, permission::EMPLOYEES_UPDATE]
            .map(str::to_owned)
            .to_vec();
        access::sync_access(&user, &local_tenant().await, &[], &permissions)
            .await
            .unwrap();
    })
    .await;

    budi
}

async fn andi() -> Employee {
    common::in_tenant("maju-jaya", async || {
        create!(Employee {
            tenant_id: local_tenant().await.id,
            employee_number: "E-1",
            full_name: "Andi",
            status: EmployeeStatus::Active,
        })
        .await
        .unwrap()
    })
    .await
}

async fn ask(app: &Application, budi: &TestResponse, employee: &Employee) -> EmploymentChange {
    let today = crate::shared::tenancy::today().to_string();
    app.post(format!("/employees/{}/employment-changes", employee.id))
        .with_cookies_from(budi)
        .from(&format!("/employees/{}", employee.id))
        .form([
            ("tenant", tenant_id("maju-jaya")),
            ("movement", "promotion"),
            ("employment_type", "permanent"),
            ("position", "Manajer"),
            ("effective_date", today.as_str()),
            ("reason", "Promosi tahunan"),
        ])
        .await
        .assert_redirect();

    common::in_tenant("maju-jaya", async || {
        EmploymentChange::query()
            .order_by(EmploymentChange::id.desc())
            .first()
            .await
            .unwrap()
            .unwrap()
    })
    .await
}

async fn told(sub: &str) -> Vec<InAppNotification> {
    let sub = sub.to_owned();
    common::in_tenant("maju-jaya", async || {
        InAppNotification::query()
            .filter(InAppNotification::user_sub.eq(sub))
            .get()
            .await
            .unwrap()
    })
    .await
}

#[laravel::test(app = create)]
async fn whoever_may_decide_is_told_of_a_change_waiting(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let budi = asker(&app, &platform).await;
    let _sari = Approver::sign_in(&app, &platform).await;

    ask(&app, &budi, &andi().await).await;

    let hers = told("sub-sari").await;
    assert_eq!(hers.len(), 1);
    assert!(hers[0].title.contains("Andi (E-1)"), "{}", hers[0].title);
    assert_eq!(hers[0].link.as_deref(), Some("/employment-approvals"));
    assert!(hers[0].read_at.is_none());
    // Whoever asked can't decide it, so is not asked to.
    assert!(told("sub-budi").await.is_empty());
}

#[laravel::test(app = create)]
async fn someone_who_may_not_decide_is_not_told(app: Application) {
    let platform = platform();
    platform
        .person("sub-dewi", "Dewi Lestari", "dewi@example.test")
        .grant("sub-dewi", vec![sso_tenant("maju-jaya", "user")]);
    let _fake = platform.serve();
    let budi = asker(&app, &platform).await;
    // Dewi works here only as an employee. Sari administers the application.
    let dewi = sign_in(&app, &platform, "sub-dewi").await;
    app.get("/dashboard").with_cookies_from(&dewi).await.assert_ok();
    let sari = sign_in(&app, &platform, "sub-sari").await;
    app.post("/workspace")
        .with_cookies_from(&sari)
        .form([("tenant", tenant_id("maju-jaya"))])
        .await
        .assert_redirect();
    app.get("/dashboard").with_cookies_from(&sari).await.assert_ok();

    ask(&app, &budi, &andi().await).await;

    assert!(told("sub-dewi").await.is_empty());
    // Nobody holds the permission to decide, so who manages access is told where to give it.
    let hers = told("sub-sari").await;
    assert_eq!(hers.len(), 1);
    assert!(
        hers[0].title.starts_with("Belum ada yang bisa memutuskan"),
        "{}",
        hers[0].title
    );
    assert_eq!(hers[0].link.as_deref(), Some("/people"));
}

#[laravel::test(app = create)]
async fn the_person_the_change_is_about_is_not_told(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let budi = asker(&app, &platform).await;
    let _sari = Approver::sign_in(&app, &platform).await;
    let andi = andi().await;
    let id = andi.id;
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        update!(Employee::query().filter(Employee::id.eq(id)) {
            user_id: Some(user.id),
        })
        .await
        .unwrap();
    })
    .await;

    ask(&app, &budi, &andi).await;

    assert!(told("sub-sari").await.is_empty());
}

#[laravel::test(app = create)]
async fn a_change_decided_or_called_off_is_no_longer_waiting_in_the_bell(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let budi = asker(&app, &platform).await;
    let sari = Approver::sign_in(&app, &platform).await;
    let andi = andi().await;

    let decided = ask(&app, &budi, &andi).await;
    sari.decide(&app, decided.id, "reject").await.assert_redirect();
    assert!(told("sub-sari").await.iter().all(|notice| notice.read_at.is_some()));

    let withdrawn = ask(&app, &budi, &andi).await;
    assert_eq!(
        told("sub-sari")
            .await
            .iter()
            .filter(|notice| notice.read_at.is_none())
            .count(),
        1
    );
    app.delete(format!("/employees/{}/employment-changes/{}", andi.id, withdrawn.id))
        .with_cookies_from(&budi)
        .from(&format!("/employees/{}", andi.id))
        .form([("tenant", tenant_id("maju-jaya")), ("reason", "Salah ketik")])
        .await
        .assert_redirect();
    assert!(told("sub-sari").await.iter().all(|notice| notice.read_at.is_some()));
}

#[laravel::test(app = create)]
async fn an_employment_change_left_too_long_is_brought_up_again(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _approver = Approver::sign_in(&app, &platform).await;
    let budi = asker(&app, &platform).await;
    let andi = andi().await;
    waits_at_most("employment", 1).await;
    ask(&app, &budi, &andi).await;

    app.travel(2.hours());
    app.command("employees:chase").await.assert_successful();

    let told = told_to("sub-sari").await;
    assert!(
        told.iter().any(|(title, _)| title.starts_with("Lewat batas waktu:")),
        "{told:?}"
    );
}
