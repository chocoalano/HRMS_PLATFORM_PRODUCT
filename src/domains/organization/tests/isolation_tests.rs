//! One company's structure is never shown to another, nor written through another's page: neither
//! rows kept in another tenant's database, nor rows of another tenant in this one.

use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

use super::common::{HR, Person, local_tenant};
use crate::domains::employees::records::Employee;
use crate::domains::organization::records::{ApprovalDelegation, Department, Position, ReportingLine};
use crate::domains::organization::{Approval, LineKind};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{self as common, create, platform, tenant_id};

/// No tenant has this local id.
const FOREIGN: u64 = 999;

/// The ids of what was written under `tenant` in the database of `slug`.
struct Kept {
    department: u64,
    line: u64,
    delegation: u64,
}

async fn keep(slug: &str, tenant: Option<u64>) -> Kept {
    common::in_tenant(slug, async || {
        let tenant = match tenant {
            Some(tenant) => tenant,
            None => {
                Tenant::first_or_create(
                    Tenant::sso_tenant_id.eq(tenant_id(slug)),
                    create!(Tenant { name: slug, .. }),
                )
                .await
                .unwrap()
                .id
            }
        };
        let today = crate::shared::tenancy::today();
        let department = create!(Department {
            tenant_id: tenant,
            code: "RHS",
            name: "Rahasia",
        })
        .await
        .unwrap()
        .id;
        create!(Position {
            tenant_id: tenant,
            code: "RHS",
            title: "Jabatan rahasia",
            level: 1,
        })
        .await
        .unwrap();
        let mut people = Vec::new();
        for number in ["X-1", "X-2"] {
            let person = create!(Employee {
                tenant_id: tenant,
                employee_number: number,
                full_name: "Orang lain",
            })
            .await
            .unwrap();
            people.push(person.id);
        }
        let line = create!(ReportingLine {
            tenant_id: tenant,
            employee_id: people[0],
            manager_id: Some(people[1]),
            kind: LineKind::Primary,
            effective_from: today,
            reason: "Milik tenant lain",
            recorded_by_sub: "sub-lain",
            approval: Approval::Pending,
            prorate: false,
        })
        .await
        .unwrap()
        .id;
        let delegation = create!(ApprovalDelegation {
            tenant_id: tenant,
            manager_id: people[0],
            delegate_id: people[1],
            starts_on: today,
            ends_on: today,
            reason: "Milik tenant lain",
            created_by_sub: "sub-lain",
        })
        .await
        .unwrap()
        .id;

        Kept {
            department,
            line,
            delegation,
        }
    })
    .await
}

/// Whether the rows are still as `keep` left them.
async fn untouched(slug: &str, kept: &Kept) {
    common::in_tenant(slug, async || {
        let department = Department::find_or_fail(kept.department).await.unwrap();
        assert_eq!((department.name.as_str(), department.archived_at), ("Rahasia", None));
        assert_eq!(
            ReportingLine::find_or_fail(kept.line).await.unwrap().approval,
            Approval::Pending
        );
        assert!(
            ApprovalDelegation::find_or_fail(kept.delegation)
                .await
                .unwrap()
                .revoked_at
                .is_none()
        );
    })
    .await;
}

async fn pages_show_nothing(app: &Application, hr: &Person) {
    for (path, prop) in [
        ("/organization", "departments"),
        ("/organization", "positions"),
        ("/organization/chart", "people"),
        ("/organization/chart", "pending"),
        ("/organization/chart", "delegations"),
        ("/organization/reports", "positions"),
        ("/organization/reports", "exceptions"),
        ("/employment-approvals", "lines"),
    ] {
        hr.get(app, path)
            .await
            .assert_inertia()
            .satisfies(prop, |listed: Vec<Value>| listed.is_empty());
    }
}

async fn writes_reach_nothing(app: &Application, hr: &Person, kept: &Kept) {
    hr.put(
        app,
        &format!("/organization/departments/{}", kept.department),
        &[("code", "RHS"), ("name", "Diubah")],
    )
    .await
    .assert_status(404);
    hr.delete(app, &format!("/organization/departments/{}", kept.department))
        .await
        .assert_status(404);
    hr.put(
        app,
        &format!("/organization/reporting-line-decisions/{}", kept.line),
        &[("decision", "approve")],
    )
    .await
    .assert_status(404);
    hr.delete(app, &format!("/organization/delegations/{}", kept.delegation))
        .await
        .assert_status(404);
}

#[laravel::test(app = create)]
async fn nothing_in_another_tenants_database_is_shown_or_written(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let budi = Person::with(&app, &platform, "sub-budi", &[HR[0], HR[1], permission::SELF_VIEW]).await;
    let theirs = keep("sentosa", None).await;

    pages_show_nothing(&app, &budi).await;
    writes_reach_nothing(&app, &budi, &theirs).await;

    untouched("sentosa", &theirs).await;
}

#[laravel::test(app = create)]
async fn a_row_of_another_tenant_in_this_database_is_shown_to_no_one(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let budi = Person::with(&app, &platform, "sub-budi", &HR).await;
    let theirs = keep("maju-jaya", Some(FOREIGN)).await;

    pages_show_nothing(&app, &budi).await;
    writes_reach_nothing(&app, &budi, &theirs).await;

    untouched("maju-jaya", &theirs).await;
    // Nor can one of their people be named in a line of this company.
    let person = common::in_tenant("maju-jaya", async || {
        let person = create!(Employee {
            tenant_id: local_tenant().await.id,
            employee_number: "E-1",
            full_name: "Andi",
        })
        .await
        .unwrap();
        let foreign = Employee::query()
            .filter(Employee::tenant_id.eq(FOREIGN))
            .first()
            .await
            .unwrap()
            .unwrap();

        (person.id, foreign.id)
    })
    .await;
    budi.post(
        &app,
        "/organization/reporting-lines",
        &[
            ("employee_id", &person.0.to_string()),
            ("manager_id", &person.1.to_string()),
            ("kind", "primary"),
            ("effective_from", &crate::shared::tenancy::today().to_string()),
            ("reason", "Coba"),
        ],
    )
    .await
    .assert_redirect_back_with_errors(&["manager_id"]);
    common::in_tenant("maju-jaya", async || {
        let own = ReportingLine::query()
            .filter(ReportingLine::tenant_id.ne(FOREIGN))
            .count()
            .await
            .unwrap();
        assert_eq!(own, 0);
    })
    .await;
}
