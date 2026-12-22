//! What recruitment gives those who count the workforce: the requisitions, and where each application
//! got to, with the day it was made, the day its candidate became an employee, and how its offer went.
//! Nothing says who applied: no candidate, no name, no way to reach them, no pay offered. The stages
//! are the funnel report's own, from the same history.

use std::collections::{HashMap, HashSet};

use laravel::time::civil::Date;

use crate::domains::ats::application::ports::Ports;
use crate::domains::ats::domain::report::{self, Step, Visit};
use crate::domains::ats::domain::repositories::{
    OfferRepository, OnboardingRepository, PipelineRepository, RequisitionRepository,
};
use crate::domains::ats::domain::{ApplicationStatus, OfferStatus, Reach};
use crate::domains::organization::manage_structure;
use crate::shared::tenancy::{self, TenantScope};

/// One requisition that was opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequisitionRow {
    pub requisition_id: u64,
    pub number: String,
    pub title: String,
    pub department: Option<String>,
    pub status: &'static str,
    pub headcount: u32,
    pub hired: u32,
    pub opened_on: Date,
    pub closed_on: Option<Date>,
    pub target_on: Date,
}

/// One stage of the way of one application; an application that has no history has one row, with no stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PipelineRow {
    pub application_id: u64,
    pub requisition_id: u64,
    pub requisition_number: String,
    pub department: Option<String>,
    pub status: &'static str,
    pub applied_on: Date,
    /// The day they became an employee.
    pub hired_on: Option<Date>,
    pub opened_on: Option<Date>,
    pub stage: Option<String>,
    pub stage_position: Option<u32>,
    /// Whether the application ended on this stage, or still stands there.
    pub ended_here: bool,
    /// How the latest offer that was sent stands.
    pub offer_status: Option<&'static str>,
    pub offer_sent_on: Option<Date>,
}

const fn application_status(status: ApplicationStatus) -> &'static str {
    match status {
        ApplicationStatus::Active => "active",
        ApplicationStatus::Hired => "hired",
        ApplicationStatus::Rejected => "rejected",
        ApplicationStatus::Withdrawn => "withdrawn",
    }
}

const fn offer_status(status: OfferStatus) -> &'static str {
    match status {
        OfferStatus::Draft => "draft",
        OfferStatus::PendingApproval => "pending_approval",
        OfferStatus::Approved => "approved",
        OfferStatus::Sent => "sent",
        OfferStatus::Accepted => "accepted",
        OfferStatus::Declined => "declined",
        OfferStatus::Expired => "expired",
        OfferStatus::Withdrawn => "withdrawn",
        OfferStatus::NoResponse => "no_response",
    }
}

async fn department_names(ports: &impl Ports, scope: TenantScope) -> laravel::Result<HashMap<u64, String>> {
    Ok(manage_structure::departments(ports.organization(), scope)
        .await?
        .into_iter()
        .map(|one| (one.id, one.name))
        .collect())
}

/// The requisitions that were open at some time from `from` to `to`.
pub async fn requisitions(
    ports: &impl Ports,
    scope: TenantScope,
    from: Date,
    to: Date,
) -> laravel::Result<Vec<RequisitionRow>> {
    let departments = department_names(ports, scope).await?;

    Ok(ports
        .requisitions()
        .list(scope, &Reach::Everything, None)
        .await?
        .into_iter()
        .filter_map(|one| {
            let opened_on = tenancy::date_of(one.opened_at?);
            let closed_on = one.closed_at.map(tenancy::date_of);
            if opened_on > to || closed_on.is_some_and(|closed| closed < from) {
                return None;
            }

            Some(RequisitionRow {
                requisition_id: one.id,
                number: one.number,
                title: one.details.title,
                department: one.details.department_id.and_then(|id| departments.get(&id).cloned()),
                status: one.status.as_str(),
                headcount: one.details.headcount,
                hired: one.hired_count,
                opened_on,
                closed_on,
                target_on: one.details.target_date,
            })
        })
        .collect())
}

/// The applications made, hired or offered something from `from` to `to`, by the stage of their way.
pub async fn pipeline(
    ports: &impl Ports,
    scope: TenantScope,
    from: Date,
    to: Date,
) -> laravel::Result<Vec<PipelineRow>> {
    let inside = |day: Date| (from..=to).contains(&day);
    let applications = ports.pipeline().applications(scope).await?;
    let requisitions = ports.requisitions().list(scope, &Reach::Everything, None).await?;
    let departments = department_names(ports, scope).await?;
    let requisition_ids: Vec<u64> = requisitions.iter().map(|one| one.id).collect();
    let steps: Vec<Step> = ports
        .pipeline()
        .stages(scope, &requisition_ids)
        .await?
        .into_iter()
        .map(|stage| Step {
            id: stage.id,
            name: stage.name,
            position: stage.position,
            kind: stage.kind,
        })
        .collect();
    let by_id: HashMap<u64, &Step> = steps.iter().map(|step| (step.id, step)).collect();
    let application_ids: Vec<u64> = applications.iter().map(|one| one.id).collect();
    let visits: Vec<Visit> = ports
        .pipeline()
        .histories(scope, &application_ids)
        .await?
        .into_iter()
        .map(|change| Visit {
            application_id: change.application_id,
            stage_id: change.to_stage_id,
            stage_name: change.to_stage_name,
        })
        .collect();
    let mut history: HashMap<u64, Vec<&Visit>> = HashMap::new();
    for visit in &visits {
        history.entry(visit.application_id).or_default().push(visit);
    }
    let hired: HashMap<u64, Date> = ports
        .onboarding()
        .conversions(scope)
        .await?
        .into_iter()
        .map(|one| (one.application_id, tenancy::date_of(one.created_at)))
        .collect();
    // Of an application's versions, the latest that was sent says how it went.
    let mut sent: HashMap<u64, (u32, &'static str, Date)> = HashMap::new();
    for offer in ports.offers().of_applications(scope, &application_ids).await? {
        let Some(at) = offer.sent_at else {
            continue;
        };
        let latest = sent.entry(offer.application_id).or_insert((
            offer.version,
            offer_status(offer.status),
            tenancy::date_of(at),
        ));
        if offer.version >= latest.0 {
            *latest = (offer.version, offer_status(offer.status), tenancy::date_of(at));
        }
    }

    let mut rows = Vec::new();
    for application in applications {
        let applied_on = tenancy::date_of(application.created_at);
        let hired_on = hired.get(&application.id).copied();
        let offer = sent.get(&application.id).copied();
        if ![Some(applied_on), hired_on, offer.map(|one| one.2)]
            .into_iter()
            .flatten()
            .any(inside)
        {
            continue;
        }
        let Some(requisition) = requisitions.iter().find(|one| one.id == application.requisition_id) else {
            continue;
        };
        let template = PipelineRow {
            application_id: application.id,
            requisition_id: requisition.id,
            requisition_number: requisition.number.clone(),
            department: requisition
                .details
                .department_id
                .and_then(|id| departments.get(&id).cloned()),
            status: application_status(application.status),
            applied_on,
            hired_on,
            opened_on: requisition.opened_at.map(tenancy::date_of),
            stage: None,
            stage_position: None,
            ended_here: false,
            offer_status: offer.map(|one| one.1),
            offer_sent_on: offer.map(|one| one.2),
        };
        let path = report::way(
            history.get(&application.id).map(Vec::as_slice).unwrap_or_default(),
            &by_id,
        );
        if path.is_empty() {
            rows.push(template);
            continue;
        }
        let last = path.last().map(|one| one.0.clone());
        let mut seen = HashSet::new();
        for (key, name, position) in path {
            if !seen.insert(key.clone()) {
                continue;
            }
            rows.push(PipelineRow {
                ended_here: last.as_deref() == Some(key.as_str()),
                stage: Some(name),
                stage_position: Some(position),
                ..template.clone()
            });
        }
    }

    Ok(rows)
}
