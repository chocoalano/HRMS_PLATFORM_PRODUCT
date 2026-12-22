//! Publication: fixing what the committee left, each person's look at their own result and their
//! acknowledgement of it, and what is handed to other domains.

use laravel::db;
use serde_json::json;

use super::calibrate_results;
use super::manage_participants::people;
use crate::domains::performance::application::ports::{Journal, Ports, Team};
use crate::domains::performance::domain::repositories::{CycleRepository, ResultRepository};
use crate::domains::performance::domain::{
    ApprovedResult, AuditAction, AuditEntry, Cycle, CycleStatus, RESULT_ACKNOWLEDGED, RESULTS_PUBLISHED, ResultRecord,
    ResultRefusal, policies,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, ResultRefusal>>;

/// Where a person reads their published result.
pub(super) const RESULT_LINK: &str = "/performance/my-result";

fn notice_key(cycle_id: u64, employee_id: u64) -> String {
    format!("performance:published:{cycle_id}:{employee_id}")
}

fn out(status: CycleStatus) -> bool {
    matches!(status, CycleStatus::Published | CycleStatus::Closed)
}

/// Fixes each result's box and day, and tells everyone. Call it in the transaction that publishes,
/// while it holds the cycle.
pub(super) async fn publish(ports: &impl Ports, tenant: &Tenant, actor: &User, cycle: &Cycle) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    Box::pin(calibrate_results::snapshot(ports, tenant, cycle)).await?;
    let results = ports.results().results(scope, cycle.id).await?;
    let today = tenancy::today();
    let people = people(ports, scope).await?;
    for one in &results {
        let box_number = policies::nine_box(one.final_score(), one.final_potential());
        ports.results().publish(scope, one.id, box_number, today).await?;
        let Some(account) = people
            .get(&one.employee_id)
            .filter(|person| person.here())
            .and_then(|person| person.user_id)
        else {
            continue;
        };
        let title = format!("Hasil kinerja {} sudah terbit. Baca dan akui.", cycle.details.name);
        let link = format!("{RESULT_LINK}?cycle={}", cycle.id);
        let key = notice_key(cycle.id, one.employee_id);
        ports.team().notify(tenant, account, &key, &title, Some(&link)).await?;
    }
    calibrate_results::settle(ports, tenant, cycle).await?;
    let subject = format!("performance_cycle:{}", cycle.id);
    let meta = json!({ "cycle_id": cycle.id, "results": results.len() });
    let entry = AuditEntry {
        action: AuditAction::ResultsPublished,
        subject: subject.clone(),
        meta: meta.clone(),
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;

    ports
        .journal()
        .publish(tenant, Some(actor), RESULTS_PUBLISHED, &subject, meta)
        .await
}

/// The published results of one employee, the newest cycle first. Nothing before publication.
pub async fn mine(
    ports: &impl Ports,
    scope: TenantScope,
    employee_id: u64,
) -> laravel::Result<Vec<(Cycle, ResultRecord)>> {
    let mut found = Vec::new();
    for cycle in ports.cycles().list(scope).await? {
        if !out(cycle.status) {
            continue;
        }
        if let Some(result) = ports.results().result(scope, cycle.id, employee_id).await? {
            found.push((cycle, result));
        }
    }

    Ok(found)
}

/// The person says they have read their result, with an answer if they like. Once.
pub async fn acknowledge(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    me: u64,
    cycle_id: u64,
    response: &str,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let response = response.trim();
    if response.chars().count() > policies::MAX_NOTE {
        return Ok(Err(ResultRefusal::LongResponse));
    }

    db::transaction(async |_| {
        ports.cycles().lock(scope, cycle_id).await?;
        let cycle = ports.cycles().find(scope, cycle_id).await?;
        let Some(cycle) = cycle.filter(|cycle| out(cycle.status)) else {
            return Ok(Err(ResultRefusal::Unknown));
        };
        let Some(result) = ports.results().result(scope, cycle_id, me).await? else {
            return Ok(Err(ResultRefusal::Unknown));
        };
        if result.acknowledged_on.is_some() {
            let same = result.response.as_deref().unwrap_or_default() == response;

            return Ok(if same { Ok(()) } else { Err(ResultRefusal::Acknowledged) });
        }
        let written = (!response.is_empty()).then_some(response);
        ports
            .results()
            .acknowledge(scope, result.id, tenancy::today(), written)
            .await?;
        ports.team().settle(tenant, &notice_key(cycle.id, me)).await?;
        let subject = format!("performance_cycle:{cycle_id}");
        let meta = json!({ "cycle_id": cycle_id, "employee_id": me });
        let entry = AuditEntry {
            action: AuditAction::ResultAcknowledged,
            subject: subject.clone(),
            meta: meta.clone(),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;
        ports
            .journal()
            .publish(tenant, Some(user), RESULT_ACKNOWLEDGED, &subject, meta)
            .await?;

        Ok(Ok(()))
    })
    .await
}

/// The scored results of a published or closed cycle; none before.
pub async fn approved(ports: &impl Ports, scope: TenantScope, cycle_id: u64) -> laravel::Result<Vec<ApprovedResult>> {
    let cycle = ports.cycles().find(scope, cycle_id).await?;
    if !cycle.is_some_and(|cycle| out(cycle.status)) {
        return Ok(Vec::new());
    }

    Ok(ports
        .results()
        .results(scope, cycle_id)
        .await?
        .into_iter()
        .filter_map(|one| {
            Some(ApprovedResult {
                cycle_id: one.cycle_id,
                employee_id: one.employee_id,
                score: one.final_score()?,
                box_number: one.box_number,
                version: one.revision + 1,
            })
        })
        .collect())
}
