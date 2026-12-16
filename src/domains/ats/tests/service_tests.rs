//! The use cases against a tenant database, with the real approvals and organization.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use sso_sas::testing::FakePlatform;

use crate::domains::approvals::{Actor, Reply, State, Subject, run_approvals};
use crate::domains::ats::manage_requisitions::{self, Refused};
use crate::domains::ats::{
    Details, Drafting, HiringReason, Move, Ports as _, Reach, Requisition, RequisitionRefusal, RequisitionStatus, ports,
};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::events::OutboxEvent;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, reports_to, tenant};
use crate::testing::fixtures::{create, in_tenant, platform};

struct Office {
    tenant: Tenant,
    budi: User,
    budi_id: u64,
    andi: User,
    andi_id: u64,
}

/// Monday 14 December 2026. Budi, who asks, reports to Andi.
async fn office(app: &Application, platform: &FakePlatform) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-andi", "Andi Pratama");
    // Drawing the reporting line takes someone in HR who has signed in.
    Person::with(app, platform, "sub-sari", &SELF).await;
    Person::with(app, platform, "sub-budi", &SELF).await;
    Person::with(app, platform, "sub-andi", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    reports_to(budi_id, andi_id).await;
    let tenant = tenant().await;
    let (budi, andi) = in_tenant("maju-jaya", async || {
        let user = async |sub: &str| User::first_where(User::sub.eq(sub.to_owned())).await.unwrap().unwrap();
        (user("sub-budi").await, user("sub-andi").await)
    })
    .await;

    Office {
        tenant,
        budi,
        budi_id,
        andi,
        andi_id,
    }
}

fn details(headcount: u32) -> Details {
    Details {
        title: "Tambahan kasir".to_owned(),
        department_id: None,
        position_title: "Kasir".to_owned(),
        headcount,
        reason: HiringReason::Expansion,
        reason_note: String::new(),
        salary_min: 5_000_000,
        salary_max: 6_000_000,
        target_date: "2027-02-01".parse().unwrap(),
    }
}

fn drafting(headcount: u32, key: &str) -> Drafting {
    Drafting {
        details: details(headcount),
        client_key: Some(key.to_owned()),
    }
}

fn actor(user: &User, employee_id: u64, manages: bool) -> Actor {
    Actor {
        employee_id: Some(employee_id),
        sub: user.sub.clone(),
        manages: if manages {
            vec![Subject::Requisition]
        } else {
            Vec::new()
        },
        finance: false,
    }
}

const YES: Reply<'static> = Reply {
    level: 1,
    approved: true,
    note: None,
};

async fn made(office: &Office, headcount: u32, key: &str) -> Requisition {
    manage_requisitions::create_draft(&ports(), &office.tenant, &office.budi, drafting(headcount, key))
        .await
        .unwrap()
        .expect("made")
}

async fn now_is(office: &Office, id: u64) -> Requisition {
    manage_requisitions::show(&ports(), TenantScope::of(&office.tenant), &Reach::Everything, id)
        .await
        .unwrap()
        .expect("there")
}

async fn approved(office: &Office, headcount: u32) -> u64 {
    let id = made(office, headcount, "k-approved").await.id;
    manage_requisitions::submit(&ports(), &office.tenant, &office.budi, id)
        .await
        .unwrap()
        .unwrap();
    manage_requisitions::decide(
        &ports(),
        &office.tenant,
        &office.andi,
        &actor(&office.andi, office.andi_id, false),
        id,
        YES,
    )
    .await
    .unwrap()
    .unwrap();

    id
}

async fn advance(office: &Office, id: u64, asked: Move) -> Result<(), RequisitionRefusal> {
    manage_requisitions::advance(
        &ports(),
        &office.tenant,
        &office.budi,
        &actor(&office.budi, office.budi_id, false),
        id,
        asked,
    )
    .await
    .unwrap()
}

#[laravel::test(app = create)]
async fn a_requisition_runs_from_draft_to_closed_leaving_audit_and_events(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    in_tenant("maju-jaya", async || {
        let id = approved(&office, 2).await;
        let found = now_is(&office, id).await;
        assert_eq!(found.status, RequisitionStatus::Approved);
        assert_eq!(found.number, "REQ-2026-0001");
        assert_eq!(found.decided_by_sub.as_deref(), Some("sub-andi"));
        assert!(found.decided_at.is_some());

        advance(&office, id, Move::Open).await.unwrap();
        advance(&office, id, Move::Hold).await.unwrap();
        advance(&office, id, Move::Resume).await.unwrap();
        assert_eq!(
            advance(
                &office,
                id,
                Move::Close {
                    reason: "  ".to_owned()
                }
            )
            .await,
            Err(RequisitionRefusal::NeedsReason)
        );
        let close = Move::Close {
            reason: "Anggaran ditunda".to_owned(),
        };
        advance(&office, id, close.clone()).await.unwrap();
        // Doing it again changes nothing.
        advance(&office, id, close).await.unwrap();
        assert_eq!(
            advance(&office, id, Move::Open).await,
            Err(RequisitionRefusal::BadStatus)
        );
        let found = now_is(&office, id).await;
        assert_eq!(found.status, RequisitionStatus::Closed);
        assert_eq!(found.close_reason.as_deref(), Some("Anggaran ditunda"));

        let audited: Vec<String> = AuditEvent::query()
            .order_by(AuditEvent::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|event| event.action)
            .filter(|action| action.starts_with("ats."))
            .collect();
        assert_eq!(
            audited,
            [
                "ats.requisition_created",
                "ats.requisition_submitted",
                "ats.requisition_approved",
                "ats.requisition_opened",
                "ats.requisition_held",
                "ats.requisition_resumed",
                "ats.requisition_closed",
            ]
        );
        let told: Vec<String> = OutboxEvent::query()
            .order_by(OutboxEvent::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|event| event.name)
            .filter(|name| name.starts_with("hrms.ats."))
            .collect();
        assert_eq!(
            told,
            [
                "hrms.ats.requisition_created.v1",
                "hrms.ats.requisition_submitted.v1",
                "hrms.ats.requisition_approved.v1",
                "hrms.ats.requisition_opened.v1",
                "hrms.ats.requisition_held.v1",
                "hrms.ats.requisition_resumed.v1",
                "hrms.ats.requisition_closed.v1",
            ]
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn sending_twice_makes_one_requisition_and_one_request_to_approve(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    in_tenant("maju-jaya", async || {
        let first = made(&office, 2, "same").await;
        let again = made(&office, 2, "same").await;
        assert_eq!(first.id, again.id);
        for _ in 0..2 {
            manage_requisitions::submit(&ports(), &office.tenant, &office.budi, first.id)
                .await
                .unwrap()
                .unwrap();
        }
        let ports = ports();
        let scope = TenantScope::of(&office.tenant);
        let requests = run_approvals::of(ports.approvals(), scope, Subject::Requisition, &[first.id])
            .await
            .unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].state, State::Pending);
        assert_eq!(requests[0].steps[0].approver_id, Some(office.andi_id));
        assert_eq!(
            manage_requisitions::list(&ports, scope, &Reach::Everything, None)
                .await
                .unwrap()
                .len(),
            1
        );
        let submitted = AuditEvent::query()
            .filter(AuditEvent::action.eq("ats.requisition_submitted"))
            .get()
            .await
            .unwrap();
        assert_eq!(submitted.len(), 1);
    })
    .await;
}

#[laravel::test(app = create)]
async fn whoever_asked_may_not_approve_even_when_they_keep_recruitment(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    in_tenant("maju-jaya", async || {
        let id = made(&office, 1, "k").await.id;
        manage_requisitions::submit(&ports(), &office.tenant, &office.budi, id)
            .await
            .unwrap()
            .unwrap();
        let answered = manage_requisitions::decide(
            &ports(),
            &office.tenant,
            &office.budi,
            &actor(&office.budi, office.budi_id, true),
            id,
            YES,
        )
        .await
        .unwrap();
        assert_eq!(answered, Err(Refused::Requisition(RequisitionRefusal::OwnRequest)));
        assert_eq!(now_is(&office, id).await.status, RequisitionStatus::Pending);
    })
    .await;
}

#[laravel::test(app = create)]
async fn only_whoever_asked_edits_submits_or_takes_back(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    in_tenant("maju-jaya", async || {
        let id = made(&office, 1, "k").await.id;
        let edited = manage_requisitions::update_draft(&ports(), &office.tenant, &office.andi, id, details(3))
            .await
            .unwrap();
        assert_eq!(edited, Err(RequisitionRefusal::NotTheirs));
        let sent = manage_requisitions::submit(&ports(), &office.tenant, &office.andi, id)
            .await
            .unwrap();
        assert_eq!(sent, Err(RequisitionRefusal::NotTheirs));
        manage_requisitions::submit(&ports(), &office.tenant, &office.budi, id)
            .await
            .unwrap()
            .unwrap();
        let taken = manage_requisitions::advance(
            &ports(),
            &office.tenant,
            &office.andi,
            &actor(&office.andi, office.andi_id, true),
            id,
            Move::Cancel,
        )
        .await
        .unwrap();
        assert_eq!(taken, Err(RequisitionRefusal::NotTheirs));

        advance(&office, id, Move::Cancel).await.unwrap();
        advance(&office, id, Move::Cancel).await.unwrap();
        assert_eq!(now_is(&office, id).await.status, RequisitionStatus::Cancelled);
        let ports = ports();
        let requests = run_approvals::of(
            ports.approvals(),
            TenantScope::of(&office.tenant),
            Subject::Requisition,
            &[id],
        )
        .await
        .unwrap();
        assert_eq!(requests[0].state, State::Cancelled);
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_headcount_may_shrink_but_never_below_the_hired_nor_grow(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    in_tenant("maju-jaya", async || {
        let id = approved(&office, 3).await;
        advance(&office, id, Move::Open).await.unwrap();
        let hire = async || {
            manage_requisitions::register_hire(&ports(), &office.tenant, &office.andi, id)
                .await
                .unwrap()
        };
        hire().await.unwrap();
        hire().await.unwrap();
        let resize = |headcount| advance(&office, id, Move::Headcount { headcount });

        assert_eq!(resize(1).await, Err(RequisitionRefusal::BelowHired));
        assert_eq!(resize(0).await, Err(RequisitionRefusal::BadHeadcount));
        assert_eq!(resize(4).await, Err(RequisitionRefusal::AboveApproved));
        resize(3).await.unwrap();
        assert_eq!(now_is(&office, id).await.status, RequisitionStatus::Open);

        // As many as were hired: nobody is left to recruit.
        resize(2).await.unwrap();
        let found = now_is(&office, id).await;
        assert_eq!(
            (found.status, found.details.headcount, found.hired_count),
            (RequisitionStatus::Filled, 2, 2)
        );
        assert_eq!(hire().await, Err(RequisitionRefusal::OverHeadcount));
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_last_hire_fills_it_and_nobody_is_hired_past_the_number(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    in_tenant("maju-jaya", async || {
        let id = approved(&office, 1).await;
        let hire = async || {
            manage_requisitions::register_hire(&ports(), &office.tenant, &office.andi, id)
                .await
                .unwrap()
        };
        // Not yet open.
        assert_eq!(hire().await, Err(RequisitionRefusal::BadStatus));
        advance(&office, id, Move::Open).await.unwrap();
        hire().await.unwrap();
        assert_eq!(now_is(&office, id).await.status, RequisitionStatus::Filled);
        assert_eq!(hire().await, Err(RequisitionRefusal::OverHeadcount));
    })
    .await;
}
