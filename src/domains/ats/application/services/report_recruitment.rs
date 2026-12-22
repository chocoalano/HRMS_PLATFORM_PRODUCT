//! The recruitment reports, counted from what is kept. Requisitions and stages are named; no
//! candidate or employee is.

use std::collections::{HashMap, HashSet};

use laravel::time::civil::Date;
use serde_json::json;

use super::manage_onboarding;
use crate::domains::ats::application::ports::{Journal, Ports};
use crate::domains::ats::domain::report::{
    self, Entered, FirstDay, FunnelStage, Hire, LateLine, OfferCounts, Offered, OpeningAge, SourceLine, StageAge, Step,
    TaskFact, TimeToHire, Visit,
};
use crate::domains::ats::domain::repositories::{
    CandidateRepository, OfferRepository, OnboardingRepository, PipelineRepository, RequisitionRepository,
    SourcingRepository,
};
use crate::domains::ats::domain::{
    AuditAction, AuditEntry, CandidateSource, Reach, Readiness, RequisitionStatus, SourceCost, TaskKind,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{self, Tenant, TenantScope};

/// The days a report looks at, both included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Period {
    pub from: Date,
    pub to: Date,
}

/// Where applications got to, and what each source brought.
pub struct Funnel {
    /// Applications made in the period.
    pub applications: usize,
    pub stages: Vec<FunnelStage>,
}

/// Everything the report page shows.
pub struct Report {
    pub time_to_hire: TimeToHire,
    pub sources: Vec<SourceLine>,
    pub stage_ages: Vec<StageAge>,
    pub opening_ages: Vec<OpeningAge>,
    /// Offers sent in the period, the latest version of each application.
    pub offers: OfferCounts,
    pub late_tasks: Vec<LateLine>,
    /// Those whose first day is in the period or still to come.
    pub first_day: FirstDay,
}

/// The applications made in the period, with what the reports need of each.
async fn entered(ports: &impl Ports, scope: TenantScope, period: Period) -> laravel::Result<Vec<Entered>> {
    Ok(ports
        .pipeline()
        .applications(scope)
        .await?
        .into_iter()
        .map(|one| Entered {
            id: one.id,
            requisition_id: one.requisition_id,
            candidate_id: one.candidate_id,
            status: one.status,
            stage_id: one.stage_id,
            applied_on: tenancy::date_of(one.created_at),
            changed_on: tenancy::date_of(one.changed_at),
        })
        .filter(|one| (period.from..=period.to).contains(&one.applied_on))
        .collect())
}

async fn steps(ports: &impl Ports, scope: TenantScope, requisition_ids: &[u64]) -> laravel::Result<Vec<Step>> {
    Ok(ports
        .pipeline()
        .stages(scope, requisition_ids)
        .await?
        .into_iter()
        .map(|stage| Step {
            id: stage.id,
            name: stage.name,
            position: stage.position,
            kind: stage.kind,
        })
        .collect())
}

pub async fn funnel(ports: &impl Ports, scope: TenantScope, period: Period) -> laravel::Result<Funnel> {
    let applications = entered(ports, scope, period).await?;
    let requisitions: Vec<u64> = applications.iter().map(|one| one.requisition_id).collect();
    let stages = steps(ports, scope, &requisitions).await?;
    let ids: Vec<u64> = applications.iter().map(|one| one.id).collect();
    let visits: Vec<Visit> = ports
        .pipeline()
        .histories(scope, &ids)
        .await?
        .into_iter()
        .map(|change| Visit {
            application_id: change.application_id,
            stage_id: change.to_stage_id,
            stage_name: change.to_stage_name,
        })
        .collect();

    Ok(Funnel {
        applications: applications.len(),
        stages: report::funnel(&applications, &stages, &visits),
    })
}

/// The costs written down, the newest first, for those who keep them.
pub async fn costs(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<SourceCost>> {
    ports.sourcing().costs(scope).await
}

pub async fn overview(ports: &impl Ports, scope: TenantScope, period: Period) -> laravel::Result<Report> {
    let today = tenancy::today();
    let inside = |day: Date| (period.from..=period.to).contains(&day);
    let every = Period {
        from: Date::MIN,
        to: Date::MAX,
    };
    let all = entered(ports, scope, every).await?;
    let made: Vec<Entered> = all.iter().filter(|one| inside(one.applied_on)).copied().collect();

    let requisitions = ports.requisitions().list(scope, &Reach::Everything, None).await?;
    let opened: HashMap<u64, (String, String, Option<Date>)> = requisitions
        .iter()
        .map(|one| {
            let on = one.opened_at.map(tenancy::date_of);
            (one.id, (one.number.clone(), one.details.title.clone(), on))
        })
        .collect();
    let conversions = ports.onboarding().conversions(scope).await?;
    let hires: Vec<Hire> = conversions
        .iter()
        .map(|one| Hire {
            application_id: one.application_id,
            requisition_id: one.requisition_id,
            hired_on: tenancy::date_of(one.created_at),
        })
        .filter(|one| inside(one.hired_on))
        .collect();

    let ids: Vec<u64> = made.iter().map(|one| one.candidate_id).collect();
    let sources: HashMap<u64, CandidateSource> = ports
        .candidates()
        .by_ids(scope, &ids)
        .await?
        .into_iter()
        .map(|one| (one.id, one.details.source))
        .collect();
    let hired: HashSet<u64> = conversions.iter().map(|one| one.application_id).collect();
    let spent: Vec<(CandidateSource, i64)> = ports
        .sourcing()
        .costs(scope)
        .await?
        .into_iter()
        .filter(|one| inside(one.spent_on))
        .map(|one| (one.source, one.amount))
        .collect();

    let requisition_ids: Vec<u64> = requisitions.iter().map(|one| one.id).collect();
    let stages = steps(ports, scope, &requisition_ids).await?;
    let open: Vec<(u64, String, String, Date)> = requisitions
        .iter()
        .filter(|one| matches!(one.status, RequisitionStatus::Open | RequisitionStatus::OnHold))
        .filter_map(|one| {
            let on = tenancy::date_of(one.opened_at?);
            Some((one.id, one.number.clone(), one.details.title.clone(), on))
        })
        .collect();

    let application_ids: Vec<u64> = all.iter().map(|one| one.id).collect();
    // Of an application's versions, the latest that was sent says how it went.
    let mut sent: HashMap<u64, (u32, Offered)> = HashMap::new();
    for offer in ports.offers().of_applications(scope, &application_ids).await? {
        let Some(at) = offer.sent_at else {
            continue;
        };
        let offered = Offered {
            status: offer.status,
            sent_on: tenancy::date_of(at),
        };
        let latest = sent.entry(offer.application_id).or_insert((offer.version, offered));
        if offer.version >= latest.0 {
            *latest = (offer.version, offered);
        }
    }
    let offers: Vec<Offered> = sent
        .into_values()
        .map(|one| one.1)
        .filter(|one| inside(one.sent_on))
        .collect();

    let mut board = manage_onboarding::board(ports, scope).await?;
    // Someone who has left has no first day to be ready for, and no task that is late.
    board.retain(|one| !one.employee.status.has_left());
    let conversion_ids: Vec<u64> = board.iter().map(|one| one.conversion.id).collect();
    let tasks: Vec<TaskFact> = ports
        .onboarding()
        .tasks_of(scope, &conversion_ids)
        .await?
        .into_iter()
        .map(|one| TaskFact {
            conversion_id: one.conversion_id,
            group: one.group,
            kind: one.kind,
            status: one.status,
            due_on: one.due_on,
        })
        .collect();
    let starting: Vec<(u64, Date)> = board
        .iter()
        .filter(|one| one.conversion.start_date >= period.from)
        .map(|one| (one.conversion.id, one.conversion.start_date))
        .collect();
    let ready: HashMap<u64, [Readiness; 5]> = board
        .iter()
        .map(|one| {
            let states = [one.email, one.laptop, one.access_card, one.documents, one.orientation];
            (one.conversion.id, states)
        })
        .collect();
    let readiness = |conversion: u64, kind: TaskKind| {
        report::FIRST_DAY
            .iter()
            .position(|one| *one == kind)
            .zip(ready.get(&conversion))
            .map_or(Readiness::Missing, |(at, states)| states[at])
    };

    Ok(Report {
        time_to_hire: report::time_to_hire(&hires, &all, &opened),
        sources: report::sources(&made, &sources, &hired, &spent),
        stage_ages: report::stage_ages(&all, &stages, today),
        opening_ages: report::opening_ages(&open, &all, today),
        offers: report::offer_counts(&offers),
        late_tasks: report::late_tasks(&tasks, today),
        first_day: report::first_day(&starting, &tasks, readiness),
    })
}

/// Notes who took a report away.
pub async fn exported(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    section: &str,
    period: Period,
) -> laravel::Result<()> {
    let entry = AuditEntry {
        action: AuditAction::ReportExported,
        subject: format!("ats_report:{section}"),
        meta: json!({ "section": section, "from": period.from.to_string(), "to": period.to.to_string() }),
    };

    ports.journal().audit(tenant, Some(user), entry).await
}
