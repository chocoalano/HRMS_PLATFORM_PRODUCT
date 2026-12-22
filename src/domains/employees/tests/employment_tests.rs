//! Changes to someone's employment: each with the day it takes effect and why, kept for good, and
//! reaching the record when its day comes.

use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::civil::Date;
use serde_json::Value;
use sso_sas::testing::FakePlatform;

use super::common::Approver;
use crate::domains::employees::records::{Employee, EmploymentChange};
use crate::domains::employees::{EmployeeStatus, OrgPeople};
use crate::domains::organization::People as _;
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::events::OutboxEvent;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::{self as common, create, platform, sign_in, tenant_id};

const HR: [&str; 2] = [permission::EMPLOYEES_VIEW, permission::EMPLOYEES_UPDATE];

/// Budi, working in Maju Jaya with exactly these permissions.
struct Hr {
    cookies: TestResponse,
}

impl Hr {
    async fn with(app: &Application, platform: &FakePlatform, permissions: &[&str]) -> Self {
        let cookies = sign_in(app, platform, "sub-budi").await;
        app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();

        common::in_tenant("maju-jaya", async || {
            let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
            let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
            access::sync_access(&user, &local_tenant("maju-jaya").await, &[], &permissions)
                .await
                .unwrap();
        })
        .await;

        Self { cookies }
    }

    fn page(&self, app: &Application, employee: &Employee) -> TestRequest {
        app.get(format!("/employees/{}", employee.id))
            .with_cookies_from(&self.cookies)
    }

    /// Records a change on the employee. `tenant` is filled in.
    fn record(&self, app: &Application, employee: &Employee, fields: &[(&str, &str)]) -> TestRequest {
        app.post(format!("/employees/{}/employment-changes", employee.id))
            .with_cookies_from(&self.cookies)
            .from(&format!("/employees/{}", employee.id))
            .form(body(&with_movement(fields)))
    }

    fn cancel(&self, app: &Application, change: &EmploymentChange, reason: &str) -> TestRequest {
        app.delete(format!(
            "/employees/{}/employment-changes/{}",
            change.employee_id, change.id
        ))
        .with_cookies_from(&self.cookies)
        .from(&format!("/employees/{}", change.employee_id))
        .form(body(&[("reason", reason)]))
    }
}

/// The fields, naming a kind of movement when they don't.
fn with_movement<'a>(fields: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let named = fields.iter().any(|(key, _)| *key == "movement");

    (!named)
        .then_some(("movement", "correction"))
        .into_iter()
        .chain(fields.iter().copied())
        .collect()
}

fn body(fields: &[(&str, &str)]) -> Vec<(String, String)> {
    std::iter::once(("tenant", tenant_id("maju-jaya")))
        .chain(fields.iter().copied())
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

async fn local_tenant(slug: &str) -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id(slug)),
        create!(Tenant { name: slug, .. }),
    )
    .await
    .unwrap()
}

async fn employee() -> Employee {
    common::in_tenant("maju-jaya", async || {
        create!(Employee {
            tenant_id: local_tenant("maju-jaya").await.id,
            employee_number: "E-001",
            full_name: "Sari Dewi",
            position: "Staf",
            department: "Operasional",
            status: EmployeeStatus::Active,
        })
        .await
        .unwrap()
    })
    .await
}

async fn reloaded(employee: &Employee) -> Employee {
    common::in_tenant("maju-jaya", async || Employee::find_or_fail(employee.id).await.unwrap()).await
}

async fn changes() -> Vec<EmploymentChange> {
    common::in_tenant("maju-jaya", async || {
        EmploymentChange::query()
            .order_by(EmploymentChange::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

async fn entries(action: &str) -> Vec<AuditEvent> {
    common::in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq(action))
            .get()
            .await
            .unwrap()
    })
    .await
}

async fn events() -> usize {
    common::in_tenant("maju-jaya", async || OutboxEvent::query().get().await.unwrap().len()).await
}

/// Days from today, as a form sends a date.
fn day(from_today: i64) -> String {
    let today: Date = crate::shared::tenancy::today();

    today.checked_add(from_today.days()).unwrap().to_string()
}

#[laravel::test(app = create)]
async fn a_change_already_in_force_updates_the_record_and_is_kept(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = employee().await;
    let (today, end) = (day(0), day(365));

    hr.record(
        &app,
        &sari,
        &[
            ("employment_type", "contract"),
            ("position", "Analis"),
            ("department", "Keuangan"),
            ("effective_date", &today),
            ("contract_end", &end),
            ("reason", "Perpanjangan kontrak"),
        ],
    )
    .await
    .assert_redirect_to(format!("/employees/{}", sari.id));
    Approver::sign_in(&app, &platform).await.approve_all(&app).await;

    let now = reloaded(&sari).await;
    assert_eq!(
        (now.position.as_deref(), now.department.as_deref()),
        (Some("Analis"), Some("Keuangan"))
    );
    let kept = changes().await.remove(0);
    assert!(kept.applied_at.is_some());
    assert_eq!(kept.reason, "Perpanjangan kontrak");
    assert_eq!(entries("employee.employment_recorded").await.len(), 1);
    let updated = entries("employee.updated").await.remove(0);
    assert!(updated.before_hash.is_some() && updated.after_hash != updated.before_hash);
    // The movement approved, and the record it changed.
    assert_eq!(events().await, 2);

    hr.page(&app, &sari)
        .await
        .assert_inertia()
        .equals("employment.current.employment_type", "contract")
        .equals("employment.current.contract_end", end.as_str())
        .satisfies("employment.history", |rows: Vec<Value>| rows.len() == 1);
}

#[laravel::test(app = create)]
async fn a_change_for_later_waits_for_its_day_and_is_applied_once(app: Application) {
    app.freeze_time();
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = employee().await;
    let later = day(10);

    hr.record(
        &app,
        &sari,
        &[
            ("employment_type", "permanent"),
            ("position", "Manajer"),
            ("effective_date", &later),
            ("reason", "Promosi"),
        ],
    )
    .await
    .assert_redirect_to(format!("/employees/{}", sari.id));
    Approver::sign_in(&app, &platform).await.approve_all(&app).await;
    let told = events().await;

    app.command("employment:apply").await.assert_successful();
    assert_eq!(reloaded(&sari).await.position.as_deref(), Some("Staf"));
    assert!(changes().await[0].applied_at.is_none());

    app.travel(10.days());
    app.command("employment:apply").await.assert_successful();
    app.command("employment:apply").await.assert_successful();

    let now = reloaded(&sari).await;
    assert_eq!(now.position.as_deref(), Some("Manajer"));
    // What the change did not name stays as it was.
    assert_eq!(now.department.as_deref(), Some("Operasional"));
    assert!(changes().await[0].applied_at.is_some());
    assert_eq!(entries("employee.updated").await.len(), 1);
    assert_eq!(events().await, told + 1);
}

#[laravel::test(app = create)]
async fn a_backdated_change_does_not_undo_a_newer_one(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = employee().await;

    for (position, effective) in [("Manajer", day(0)), ("Asisten", day(-90))] {
        hr.record(
            &app,
            &sari,
            &[
                ("employment_type", "permanent"),
                ("position", position),
                ("effective_date", &effective),
                ("reason", "Catatan"),
            ],
        )
        .await
        .assert_redirect_to(format!("/employees/{}", sari.id));
    }
    Approver::sign_in(&app, &platform).await.approve_all(&app).await;

    assert_eq!(reloaded(&sari).await.position.as_deref(), Some("Manajer"));
    assert_eq!(changes().await.len(), 2);
}

#[laravel::test(app = create)]
async fn the_contract_end_follows_the_type_and_a_reason_is_required(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = employee().await;
    let (today, past, end) = (day(0), day(-1), day(90));
    let cases: [(&[(&str, &str)], &str); 5] = [
        (
            &[
                ("employment_type", "contract"),
                ("effective_date", &today),
                ("reason", "x"),
            ],
            "contract_end",
        ),
        (
            &[
                ("employment_type", "probation"),
                ("effective_date", &today),
                ("reason", "x"),
            ],
            "contract_end",
        ),
        (
            &[
                ("employment_type", "permanent"),
                ("effective_date", &today),
                ("contract_end", &end),
                ("reason", "x"),
            ],
            "contract_end",
        ),
        (
            &[
                ("employment_type", "contract"),
                ("effective_date", &today),
                ("contract_end", &past),
                ("reason", "x"),
            ],
            "contract_end",
        ),
        (
            &[("employment_type", "permanent"), ("effective_date", &today)],
            "reason",
        ),
    ];

    for (fields, wrong) in cases {
        hr.record(&app, &sari, fields)
            .await
            .assert_redirect_back_with_errors(&[wrong]);
    }

    assert!(changes().await.is_empty());
}

#[laravel::test(app = create)]
async fn only_a_change_still_waiting_can_be_cancelled(app: Application) {
    app.freeze_time();
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = employee().await;
    for (position, effective) in [("Analis", day(0)), ("Manajer", day(5))] {
        hr.record(
            &app,
            &sari,
            &[
                ("employment_type", "permanent"),
                ("position", position),
                ("effective_date", &effective),
                ("reason", "Catatan"),
            ],
        )
        .await
        .assert_redirect_to(format!("/employees/{}", sari.id));
    }
    Approver::sign_in(&app, &platform).await.approve_all(&app).await;
    let both = changes().await;

    hr.cancel(&app, &both[0], "Salah")
        .await
        .assert_redirect_back_with_errors(&["change"]);
    hr.cancel(&app, &both[1], "")
        .await
        .assert_redirect_back_with_errors(&["reason"]);
    hr.cancel(&app, &both[1], "Ditunda")
        .await
        .assert_redirect_to(format!("/employees/{}", sari.id));

    app.travel(5.days());
    app.command("employment:apply").await.assert_successful();

    assert_eq!(reloaded(&sari).await.position.as_deref(), Some("Analis"));
    let cancelled = changes().await.remove(1);
    assert!(cancelled.cancelled_at.is_some() && cancelled.applied_at.is_none());
    assert_eq!(cancelled.cancel_reason.as_deref(), Some("Ditunda"));
    assert_eq!(entries("employee.employment_change_cancelled").await.len(), 1);
}

#[laravel::test(app = create)]
async fn changing_employment_needs_the_permission_and_the_tenant_on_screen(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let viewer = Hr::with(&app, &platform, &[permission::EMPLOYEES_VIEW]).await;
    let sari = employee().await;
    let today = day(0);
    let fields = [
        ("movement", "correction"),
        ("employment_type", "permanent"),
        ("effective_date", today.as_str()),
        ("reason", "x"),
    ];

    viewer.record(&app, &sari, &fields).await.assert_forbidden();

    let hr = Hr::with(&app, &platform, &HR).await;
    let mut stale = body(&fields);
    stale[0].1 = tenant_id("sentosa").to_owned();
    app.post(format!("/employees/{}/employment-changes", sari.id))
        .with_cookies_from(&hr.cookies)
        .form(stale)
        .await
        .assert_status(409);
    app.post("/employees/999999/employment-changes")
        .with_cookies_from(&hr.cookies)
        .form(body(&fields))
        .await
        .assert_not_found();

    assert!(changes().await.is_empty());
}

#[laravel::test(app = create)]
async fn applying_runs_every_day(app: Application) {
    app.command("schedule:list")
        .await
        .assert_successful()
        .assert_output_contains("employment:apply");
}

async fn record_termination(app: &Application, hr: &Hr, sari: &Employee, effective: &str) {
    hr.record(
        app,
        sari,
        &[
            ("movement", "termination"),
            ("employment_type", "permanent"),
            ("effective_date", effective),
            ("reason", "Kontrak selesai"),
        ],
    )
    .await
    .assert_redirect_to(format!("/employees/{}", sari.id));
}

#[laravel::test(app = create)]
async fn an_approved_dismissal_is_not_undone_by_whoever_recorded_it(app: Application) {
    app.freeze_time();
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = employee().await;
    record_termination(&app, &hr, &sari, &day(5)).await;
    Approver::sign_in(&app, &platform).await.approve_all(&app).await;

    hr.cancel(&app, &changes().await[0], "Berubah pikiran")
        .await
        .assert_redirect_back_with_errors(&["change"]);

    assert!(changes().await[0].cancelled_at.is_none());
}

#[laravel::test(app = create)]
async fn someone_taken_on_again_by_a_direct_edit_has_not_left(app: Application) {
    app.freeze_time();
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let sari = employee().await;
    record_termination(&app, &hr, &sari, &day(0)).await;
    Approver::sign_in(&app, &platform).await.approve_all(&app).await;
    app.command("employment:apply").await.assert_successful();
    assert_eq!(reloaded(&sari).await.status, EmployeeStatus::Terminated);

    common::in_tenant("maju-jaya", async || {
        update!(Employee::query().filter(Employee::id.eq(sari.id)) {
            status: EmployeeStatus::Active,
        })
        .await
        .unwrap();

        let scope = TenantScope::of(&local_tenant("maju-jaya").await);
        let people = OrgPeople.all(scope).await.unwrap();
        assert_eq!(people[0].left_on, None);
    })
    .await;
}
