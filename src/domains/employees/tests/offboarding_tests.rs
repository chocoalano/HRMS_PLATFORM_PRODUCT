//! Someone who leaves is followed until what they held is back, their access is gone and the rest
//! is ticked off.

use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::Value;
use sso_sas::testing::FakePlatform;

use super::common::Approver;
use crate::domains::employees::records::{Employee, EmployeeAccess, EmployeeAsset};
use crate::domains::employees::{AccessStatus, AssetKind, EmployeeStatus, RevokeAccess};
use crate::domains::organization::{manage_reporting, ports as organization};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::{self as common, create, platform, sign_in, tenant_id};

const KEYS: [&str; 6] = ["assets", "access", "reports", "payroll", "handover", "retention"];

fn today() -> String {
    crate::shared::tenancy::today().to_string()
}

async fn local_tenant() -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")),
        create!(Tenant { name: "maju-jaya", .. }),
    )
    .await
    .unwrap()
}

/// Budi asks and ticks, Sari decides.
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

    fn post(&self, app: &Application, employee: &Employee, path: &str, fields: &[(&str, &str)]) -> TestRequest {
        app.post(format!("/employees/{}/{path}", employee.id))
            .with_cookies_from(&self.budi)
            .from(&format!("/employees/{}", employee.id))
            .form(body(fields))
    }

    async fn ask_and_approve(&self, app: &Application, employee: &Employee, fields: &[(&str, &str)]) {
        let today = today();
        let mut fields = fields.to_vec();
        fields.extend([
            ("employment_type", "permanent"),
            ("effective_date", today.as_str()),
            ("reason", "Surat resmi"),
        ]);
        self.post(app, employee, "employment-changes", &fields)
            .await
            .assert_redirect();
        self.sari.approve_all(app).await;
    }

    async fn show(&self, app: &Application, employee: &Employee) -> TestResponse {
        app.get(format!("/employees/{}", employee.id))
            .with_cookies_from(&self.budi)
            .await
    }

    async fn line(&self, app: &Application, employee: &Employee, key: &str) -> Value {
        let page = self.show(app, employee).await;
        let at = KEYS.iter().position(|kept| *kept == key).unwrap();

        page.assert_inertia()
            .prop(&format!("offboarding.{at}"))
            .cloned()
            .unwrap_or(Value::Null)
    }
}

fn body(fields: &[(&str, &str)]) -> Vec<(String, String)> {
    std::iter::once(("tenant", tenant_id("maju-jaya")))
        .chain(fields.iter().copied())
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

async fn employee(number: &str, name: &str) -> Employee {
    common::in_tenant("maju-jaya", async || {
        create!(Employee {
            tenant_id: local_tenant().await.id,
            employee_number: number,
            full_name: name,
            email: Some(format!("{}@example.test", name.to_lowercase())),
            status: EmployeeStatus::Active,
        })
        .await
        .unwrap()
    })
    .await
}

async fn laptop(holder: &Employee) -> EmployeeAsset {
    let employee_id = holder.id;
    common::in_tenant("maju-jaya", async || {
        create!(EmployeeAsset {
            tenant_id: local_tenant().await.id,
            employee_id: employee_id,
            kind: AssetKind::Laptop,
            name: "MacBook Air",
            handed_over_on: crate::shared::tenancy::today(),
            recorded_by_sub: "sub-budi",
        })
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

#[laravel::test(app = create)]
async fn someone_who_left_has_a_list_that_follows_the_records(app: Application) {
    let queued = queue::fake();
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let andi = employee("E-1", "Andi").await;
    let bela = employee("E-2", "Bela").await;
    let asset = laptop(&andi).await;
    let manager = andi.id.to_string();
    office
        .ask_and_approve(&app, &bela, &[("movement", "mutation"), ("manager_id", &manager)])
        .await;
    office
        .show(&app, &andi)
        .await
        .assert_inertia()
        .equals("offboarding", Value::Null);

    // An approved resignation takes access away by itself.
    office
        .ask_and_approve(&app, &andi, &[("movement", "resignation")])
        .await;
    queued.assert_pushed::<RevokeAccess>();

    let page = office.show(&app, &andi).await;
    page.assert_inertia().has_count("offboarding", 6);
    for key in KEYS {
        let line = office.line(&app, &andi, key).await;
        assert_eq!(line["key"], key);
        assert_eq!(line["done"], false, "{key}");
    }

    // What is returned, taken away and handed to someone else is done without being ticked.
    common::in_tenant("maju-jaya", async || {
        update!(EmployeeAsset::query().filter(EmployeeAsset::id.eq(asset.id)) {
            returned_on: Some(crate::shared::tenancy::today()),
        })
        .await
        .unwrap();
        update!(EmployeeAccess::query().filter(EmployeeAccess::employee_id.eq(andi.id)) {
            status: AccessStatus::Revoked,
        })
        .await
        .unwrap();
    })
    .await;
    app.post("/organization/reporting-lines")
        .with_cookies_from(&office.budi)
        .from("/organization")
        .form(body(&[
            ("employee_id", &bela.id.to_string()),
            ("manager_id", ""),
            ("kind", "primary"),
            ("effective_from", &today()),
            ("reason", "Atasan berhenti"),
        ]))
        .await
        .assert_redirect();
    // The line that still counts until someone else decides.
    assert_eq!(office.line(&app, &andi, "reports").await["done"], false);
    let waiting = common::in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&local_tenant().await);
        manage_reporting::pending(&organization(), scope).await.unwrap()[0].id
    })
    .await;
    app.put(format!("/organization/reporting-line-decisions/{waiting}"))
        .with_cookies_from(office.sari.cookies())
        .from("/organization")
        .form(body(&[("decision", "approve")]))
        .await
        .assert_redirect();
    for key in ["assets", "access", "reports"] {
        assert_eq!(office.line(&app, &andi, key).await["done"], true, "{key}");
    }

    office
        .post(&app, &andi, "offboarding/payroll", &[])
        .await
        .assert_redirect();
    let ticked = office.line(&app, &andi, "payroll").await;
    let budi = common::in_tenant("maju-jaya", async || {
        User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap()
    })
    .await;
    assert_eq!(ticked["done"], true);
    assert_eq!(ticked["ticked_by"], budi.name);
    assert!(ticked["ticked_at"].is_string());
    assert_eq!(entries("employee.offboarding_ticked").await, 1);

    app.delete(format!("/employees/{}/offboarding/payroll", andi.id))
        .with_cookies_from(&office.budi)
        .from(&format!("/employees/{}", andi.id))
        .form(body(&[]))
        .await
        .assert_redirect();
    assert_eq!(office.line(&app, &andi, "payroll").await["done"], false);
    assert_eq!(entries("employee.offboarding_unticked").await, 1);

    // Coming back starts the next list from nothing.
    office
        .post(&app, &andi, "offboarding/handover", &[])
        .await
        .assert_redirect();
    for status in ["active", "resigned"] {
        app.put(format!("/employees/{}", andi.id))
            .with_cookies_from(&office.budi)
            .from(&format!("/employees/{}/edit", andi.id))
            .form(body(&[
                ("employee_number", "E-1"),
                ("full_name", "Andi"),
                ("email", "andi@example.test"),
                ("status", status),
                ("reason", "Koreksi status"),
            ]))
            .await
            .assert_redirect_to(format!("/employees/{}", andi.id));
    }
    assert_eq!(office.line(&app, &andi, "handover").await["done"], false);
}

#[laravel::test(app = create)]
async fn only_what_a_person_must_confirm_can_be_ticked_and_only_once_they_left(app: Application) {
    let _queued = queue::fake();
    let platform = platform();
    let _fake = platform.serve();
    let office = Office::open(&app, &platform).await;
    let andi = employee("E-1", "Andi").await;

    office
        .post(&app, &andi, "offboarding/payroll", &[])
        .await
        .assert_status(404);
    office
        .ask_and_approve(&app, &andi, &[("movement", "termination")])
        .await;
    for item in ["assets", "access", "reports", "nonsense"] {
        office
            .post(&app, &andi, &format!("offboarding/{item}"), &[])
            .await
            .assert_status(404);
    }
    assert_eq!(entries("employee.offboarding_ticked").await, 0);

    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        let only_view = vec![permission::EMPLOYEES_VIEW.to_owned()];
        access::sync_access(&user, &local_tenant().await, &[], &only_view)
            .await
            .unwrap();
    })
    .await;
    office
        .post(&app, &andi, "offboarding/payroll", &[])
        .await
        .assert_status(403);
}
