//! A change to someone's employment is asked for by one person and decided by another, and reaches
//! the record only once approved.

use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::ToSpan;
use laravel::time::civil::{Date, date};
use serde_json::Value;
use sso_sas::testing::FakePlatform;

use super::common::Approver;
use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::{Employee, EmploymentChange};
use crate::domains::organization::{Approval, ReportingLine, manage_reporting, manager_on, ports as organization};
use crate::domains::payroll::{self, run_payroll};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::events::OutboxEvent;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::{self as common, create, platform, sign_in, tenant_id};

fn day(from_today: i64) -> String {
    let today: Date = crate::shared::tenancy::today();

    today.checked_add(from_today.days()).unwrap().to_string()
}

async fn local_tenant() -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")),
        create!(Tenant { name: "maju-jaya", .. }),
    )
    .await
    .unwrap()
}

/// Budi asks, Sari decides.
struct Office {
    budi: TestResponse,
    sari: Approver,
}

impl Office {
    async fn open(app: &Application, platform: &FakePlatform) -> Self {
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
        let sari = Approver::sign_in(app, platform).await;

        Self { budi, sari }
    }

    fn ask(&self, app: &Application, employee: &Employee, fields: &[(&str, &str)]) -> TestRequest {
        let body: Vec<(String, String)> = std::iter::once(("tenant", tenant_id("maju-jaya")))
            .chain(fields.iter().copied())
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect();

        app.post(format!("/employees/{}/employment-changes", employee.id))
            .with_cookies_from(&self.budi)
            .from(&format!("/employees/{}", employee.id))
            .form(body)
    }
}

async fn employee(number: &str, name: &str) -> Employee {
    common::in_tenant("maju-jaya", async || {
        create!(Employee {
            tenant_id: local_tenant().await.id,
            employee_number: number,
            full_name: name,
            position: "Staf",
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

async fn entries(action: &str) -> usize {
    common::in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq(action))
            .get()
            .await
            .unwrap()
            .len()
    })
    .await
}

async fn events(name: &str) -> Vec<Value> {
    common::in_tenant("maju-jaya", async || {
        OutboxEvent::query()
            .filter(OutboxEvent::name.eq(name))
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|event| serde_json::to_value(event.payload).unwrap())
            .collect()
    })
    .await
}

fn promotion(effective: &str) -> [(&str, &str); 5] {
    [
        ("movement", "promotion"),
        ("employment_type", "permanent"),
        ("position", "Manajer"),
        ("effective_date", effective),
        ("reason", "Promosi tahunan"),
    ]
}

#[laravel::test(app = create)]
async fn nothing_changes_until_a_second_person_approves(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let andi = employee("E-1", "Andi").await;

    office.ask(&app, &andi, &promotion(&day(0))).await.assert_redirect();
    assert_eq!(reloaded(&andi).await.position.as_deref(), Some("Staf"));
    let asked = changes().await.remove(0);
    assert_eq!(asked.approval, Approval::Pending);
    assert!(asked.applied_at.is_none());
    app.command("employment:apply").await.assert_successful();
    assert_eq!(reloaded(&andi).await.position.as_deref(), Some("Staf"));
    assert_eq!(events("hrms.employee.movement.v1").await.len(), 0);

    // Whoever asked can't decide it.
    app.put(format!("/employment-approvals/{}", asked.id))
        .with_cookies_from(&office.budi)
        .from("/employment-approvals")
        .form([("tenant", tenant_id("maju-jaya")), ("decision", "approve")])
        .await
        .assert_redirect_back_with_errors(&["decision"]);

    office.sari.decide(&app, asked.id, "approve").await.assert_redirect();
    assert_eq!(reloaded(&andi).await.position.as_deref(), Some("Manajer"));
    assert_eq!(entries("employee.employment_approved").await, 1);
    let told = events("hrms.employee.movement.v1").await;
    assert_eq!(told[0]["movement"], "promotion");
    assert_eq!(told[0]["effective_date"], day(0));

    // Once decided it stays decided.
    office
        .sari
        .decide(&app, asked.id, "reject")
        .await
        .assert_redirect_back_with_errors(&["decision"]);
}

#[laravel::test(app = create)]
async fn a_rejected_change_is_never_applied(app: Application) {
    app.freeze_time();
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let andi = employee("E-1", "Andi").await;

    office.ask(&app, &andi, &promotion(&day(2))).await.assert_redirect();
    office
        .sari
        .decide(&app, changes().await[0].id, "reject")
        .await
        .assert_redirect();
    app.travel(3.days());
    app.command("employment:apply").await.assert_successful();

    assert_eq!(reloaded(&andi).await.position.as_deref(), Some("Staf"));
    assert_eq!(entries("employee.employment_rejected").await, 1);
}

#[laravel::test(app = create)]
async fn an_approved_change_for_later_waits_for_its_day(app: Application) {
    app.freeze_time();
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let andi = employee("E-1", "Andi").await;

    office.ask(&app, &andi, &promotion(&day(2))).await.assert_redirect();
    office
        .sari
        .decide(&app, changes().await[0].id, "approve")
        .await
        .assert_redirect();
    assert_eq!(reloaded(&andi).await.position.as_deref(), Some("Staf"));

    app.travel(2.days());
    app.command("employment:apply").await.assert_successful();
    assert_eq!(reloaded(&andi).await.position.as_deref(), Some("Manajer"));
}

#[laravel::test(app = create)]
async fn leaving_ends_the_record_and_a_new_manager_becomes_a_line(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let andi = employee("E-1", "Andi").await;
    let bela = employee("E-2", "Bela").await;
    let manager = bela.id.to_string();

    office
        .ask(
            &app,
            &andi,
            &[
                ("movement", "mutation"),
                ("employment_type", "permanent"),
                ("manager_id", &manager),
                ("effective_date", &day(0)),
                ("reason", "Pindah tim"),
            ],
        )
        .await
        .assert_redirect();
    office.sari.approve_all(&app).await;

    let lines = common::in_tenant("maju-jaya", async || {
        manage_reporting::lines(&organization(), TenantScope::of(&local_tenant().await))
            .await
            .unwrap()
    })
    .await;
    assert_eq!(lines[0].manager_id, Some(bela.id));
    assert_eq!(lines[0].approval, Approval::Approved);
    let kept = changes().await.remove(0);
    let route: Value = serde_json::from_str(kept.route_snapshot.as_deref().unwrap()).unwrap();
    assert_eq!(route["steps"][0]["employee_id"], bela.id);

    office
        .ask(
            &app,
            &andi,
            &[
                ("movement", "resignation"),
                ("employment_type", "permanent"),
                ("effective_date", &day(0)),
                ("reason", "Surat pengunduran diri"),
            ],
        )
        .await
        .assert_redirect();
    office.sari.approve_all(&app).await;

    assert_eq!(reloaded(&andi).await.status, EmployeeStatus::Resigned);
    assert_eq!(events("hrms.employee.terminated.v1").await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_change_names_only_what_is_there(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let andi = employee("E-1", "Andi").await;
    let own = andi.id.to_string();
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant().await.id;
        create!(crate::domains::organization::records::Department {
            tenant_id: tenant,
            code: "OPS",
            name: "Operasional",
        })
        .await
        .unwrap();
    })
    .await;
    let today = day(0);
    for (field, value) in [
        ("department", "Keuangan"),
        ("branch_id", "999"),
        ("manager_id", "999"),
        ("manager_id", own.as_str()),
    ] {
        office
            .ask(
                &app,
                &andi,
                &[
                    ("movement", "mutation"),
                    ("employment_type", "permanent"),
                    (field, value),
                    ("effective_date", &today),
                    ("reason", "x"),
                ],
            )
            .await
            .assert_redirect_back_with_errors(&[field]);
    }

    assert!(changes().await.is_empty());
}

#[laravel::test(app = create)]
async fn a_person_decides_nothing_about_themselves(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let sari = employee("E-1", "Sari").await;
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        let row = Employee::id.eq(sari.id);
        update!(Employee::query().filter(row) {
            user_id: Some(user.id),
        })
        .await
        .unwrap();
    })
    .await;

    office.ask(&app, &sari, &promotion(&day(0))).await.assert_redirect();
    office
        .sari
        .decide(&app, changes().await[0].id, "approve")
        .await
        .assert_redirect_back_with_errors(&["decision"]);
    assert_eq!(reloaded(&sari).await.position.as_deref(), Some("Staf"));
}

/// Asks for a change of `kind` with a permanent agreement, and has Sari approve it.
async fn approved(app: &Application, office: &Office, employee: &Employee, fields: &[(&str, &str)]) {
    let mut fields = fields.to_vec();
    fields.extend([("employment_type", "permanent"), ("reason", "Surat resmi")]);
    office.ask(app, employee, &fields).await.assert_redirect();
    office.sari.approve_all(app).await;
}

async fn lines() -> Vec<ReportingLine> {
    common::in_tenant("maju-jaya", async || {
        manage_reporting::lines(&organization(), TenantScope::of(&local_tenant().await))
            .await
            .unwrap()
    })
    .await
}

#[laravel::test(app = create)]
async fn leaving_takes_effect_even_when_a_later_dated_change_is_already_in(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let andi = employee("E-1", "Andi").await;

    approved(
        &app,
        &office,
        &andi,
        &[("movement", "renewal"), ("effective_date", &day(0))],
    )
    .await;
    approved(
        &app,
        &office,
        &andi,
        &[("movement", "resignation"), ("effective_date", &day(-1))],
    )
    .await;

    assert_eq!(reloaded(&andi).await.status, EmployeeStatus::Resigned);
}

#[laravel::test(app = create)]
async fn a_deleted_employee_is_nobodys_manager(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let andi = employee("E-1", "Andi").await;
    let bela = employee("E-2", "Bela").await;
    common::in_tenant("maju-jaya", async || {
        update!(Employee::query().filter(Employee::id.eq(bela.id)) {
            deleted_at: Some(laravel::now().timestamp()),
        })
        .await
        .unwrap();
    })
    .await;

    office
        .ask(
            &app,
            &andi,
            &[
                ("movement", "mutation"),
                ("employment_type", "permanent"),
                ("manager_id", &bela.id.to_string()),
                ("effective_date", &day(0)),
                ("reason", "Pindah tim"),
            ],
        )
        .await
        .assert_redirect_back_with_errors(&["manager_id"]);
}

#[laravel::test(app = create)]
async fn cancelling_an_approved_change_takes_its_manager_back_too(app: Application) {
    app.freeze_time();
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let andi = employee("E-1", "Andi").await;
    let bela = employee("E-2", "Bela").await;
    let citra = employee("E-3", "Citra").await;
    let old = citra.id.to_string();
    let new = bela.id.to_string();
    approved(
        &app,
        &office,
        &andi,
        &[
            ("movement", "mutation"),
            ("manager_id", &old),
            ("effective_date", &day(-30)),
        ],
    )
    .await;
    approved(
        &app,
        &office,
        &andi,
        &[
            ("movement", "mutation"),
            ("manager_id", &new),
            ("effective_date", &day(5)),
        ],
    )
    .await;
    let manager_later = async || {
        let later: Date = day(10).parse().unwrap();

        manager_on(&lines().await, andi.id, later)
    };
    assert_eq!(manager_later().await, Some(bela.id));
    let change = changes().await[1].id;

    app.delete(format!("/employees/{}/employment-changes/{change}", andi.id))
        .with_cookies_from(&office.budi)
        .from(&format!("/employees/{}", andi.id))
        .form([("tenant", tenant_id("maju-jaya")), ("reason", "Batal pindah")])
        .await
        .assert_redirect();

    assert!(changes().await[1].cancelled_at.is_some());
    assert_eq!(manager_later().await, Some(citra.id));
    let told = events("hrms.employee.movement.v1").await;
    assert_eq!(told.len(), 3);
    assert_eq!(told[2]["cancelled"], true);
}

#[laravel::test(app = create)]
async fn a_cancellation_that_would_close_a_circle_is_refused_whole(app: Application) {
    app.freeze_time();
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let andi = employee("E-1", "Andi").await;
    let bela = employee("E-2", "Bela").await;
    let citra = employee("E-3", "Citra").await;
    for (who, manager, day_in) in [(&andi, &citra, -30), (&andi, &bela, 5), (&citra, &andi, 6)] {
        let manager = manager.id.to_string();
        let fields = [
            ("movement", "mutation"),
            ("manager_id", &manager),
            ("effective_date", &day(day_in)),
        ];
        approved(&app, &office, who, &fields).await;
    }
    let change = changes().await[1].id;

    app.delete(format!("/employees/{}/employment-changes/{change}", andi.id))
        .with_cookies_from(&office.budi)
        .from(&format!("/employees/{}", andi.id))
        .form([("tenant", tenant_id("maju-jaya")), ("reason", "Batal pindah")])
        .await
        .assert_redirect_back_with_errors(&["change"]);

    assert!(changes().await[1].cancelled_at.is_none());
    assert_eq!(
        manager_on(&lines().await, andi.id, day(5).parse().unwrap()),
        Some(bela.id)
    );
    assert_eq!(events("hrms.employee.movement.v1").await.len(), 3);
}

#[laravel::test(app = create)]
async fn after_a_refusal_an_import_still_needs_a_second_person(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let andi = employee("E-1", "Andi").await;
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        let permissions = [
            permission::EMPLOYEES_VIEW,
            permission::EMPLOYEES_UPDATE,
            permission::EMPLOYEES_IMPORT,
        ]
        .map(str::to_owned)
        .to_vec();
        access::sync_access(&user, &local_tenant().await, &[], &permissions)
            .await
            .unwrap();
    })
    .await;
    office.ask(&app, &andi, &promotion(&day(0))).await.assert_redirect();
    office
        .sari
        .decide(&app, changes().await[0].id, "reject")
        .await
        .assert_redirect();
    let file = "employee_number,full_name,email,phone,birth_date,gender,department,position,hire_date,status,address,\
                employment_type,contract_end\n\
                E-1,Andi,andi@example.test,,,,,Staf,,active,,permanent,\n";

    app.post("/employee-imports")
        .with_cookies_from(&office.budi)
        .from("/employee-imports/create")
        .attach(
            "file",
            laravel::http::client::Attachment::from_data(file.as_bytes().to_vec(), "karyawan.csv"),
        )
        .form([("tenant", tenant_id("maju-jaya"))])
        .await
        .assert_redirect();

    assert_eq!(changes().await[1].approval, Approval::Pending);
}

#[laravel::test(app = create)]
async fn after_leaving_the_agreement_is_still_the_one_that_was_held(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let andi = employee("E-1", "Andi").await;
    let ends = day(30);
    office
        .ask(
            &app,
            &andi,
            &[
                ("movement", "renewal"),
                ("employment_type", "contract"),
                ("contract_end", &ends),
                ("effective_date", &day(-1)),
                ("reason", "Kontrak"),
            ],
        )
        .await
        .assert_redirect();
    office.sari.approve_all(&app).await;
    approved(
        &app,
        &office,
        &andi,
        &[("movement", "termination"), ("effective_date", &day(0))],
    )
    .await;

    // What an export writes, and so what an import compares with.
    app.get(format!("/employees/{}", andi.id))
        .with_cookies_from(&office.budi)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("employment.current.contract_end", ends);
}

#[laravel::test(app = create)]
async fn mid_period_is_told_by_the_payroll_cut_off(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let andi = employee("E-1", "Andi").await;
    let dewi = employee("E-2", "Dewi").await;
    common::in_tenant("maju-jaya", async || {
        let budi = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        run_payroll::save_cutoff(&payroll::ports(), &local_tenant().await, &budi, Some(25))
            .await
            .unwrap()
            .unwrap();
    })
    .await;
    // Periods run from the 26th to the 25th.
    let month = crate::shared::tenancy::today()
        .first_of_month()
        .checked_add(1.month())
        .unwrap();
    let first = month.to_string();
    let opening = date(month.year(), month.month(), 26).to_string();

    approved(
        &app,
        &office,
        &andi,
        &[
            ("movement", "promotion"),
            ("position", "Manajer"),
            ("effective_date", &first),
        ],
    )
    .await;
    approved(
        &app,
        &office,
        &dewi,
        &[
            ("movement", "promotion"),
            ("position", "Manajer"),
            ("effective_date", &opening),
        ],
    )
    .await;

    let told = events("hrms.employee.movement.v1").await;
    let prorated = |day: &str| told.iter().find(|one| one["effective_date"] == day).unwrap()["prorate"].clone();
    assert_eq!(prorated(&first), true);
    assert_eq!(prorated(&opening), false);
}

#[laravel::test(app = create)]
async fn someone_who_never_came_and_was_never_taken_on_by_recruitment_is_let_go_without_trouble(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let andi = employee("E-1", "Andi").await;

    office
        .ask(
            &app,
            &andi,
            &[
                ("movement", "termination"),
                ("employment_type", "permanent"),
                ("effective_date", &day(0)),
                ("reason", "Tidak pernah datang"),
                ("never_started", "true"),
            ],
        )
        .await
        .assert_redirect();
    office.sari.approve_all(&app).await;

    assert_eq!(reloaded(&andi).await.status, EmployeeStatus::Terminated);
    let kept = changes().await.remove(0);
    assert!(kept.never_started);
}

#[laravel::test(app = create)]
async fn the_mark_is_kept_only_on_a_change_that_ends_the_employment(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let andi = employee("E-1", "Andi").await;

    let today = day(0);
    let mut fields = promotion(&today).to_vec();
    fields.push(("never_started", "true"));
    office.ask(&app, &andi, &fields).await.assert_redirect();

    assert!(!changes().await.remove(0).never_started);
}
