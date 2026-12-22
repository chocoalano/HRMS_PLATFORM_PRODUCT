//! Check-ins: where each measure stands, a note, and a file that shows it.

use std::collections::HashSet;

use laravel::db;
use serde_json::json;

use super::manage_participants;
use crate::domains::performance::application::commands::{Recording, Upload};
use crate::domains::performance::application::ports::{Journal, Ports, Vault};
use crate::domains::performance::domain::repositories::{CheckinRepository, CycleRepository, GoalRepository};
use crate::domains::performance::domain::{
    AuditAction, AuditEntry, CHECKIN_RECORDED, CheckinRefusal, CheckinValue, CycleStatus, Decimal, Direction, Evidence,
    FileType, Goal, NewCheckin, Viewer, policies,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

/// The largest evidence file that is kept.
pub const MAX_EVIDENCE_BYTES: usize = 5 * 1024 * 1024;

type Done<T> = laravel::Result<Result<T, CheckinRefusal>>;

fn evidence_type(upload: &Upload) -> Result<FileType, CheckinRefusal> {
    if upload.contents.len() > MAX_EVIDENCE_BYTES {
        return Err(CheckinRefusal::FileTooLarge);
    }

    policies::file_type(&upload.contents).ok_or(CheckinRefusal::BadFile)
}

fn digest(contents: &[u8]) -> String {
    use sha2::Digest;

    sha2::Sha256::digest(contents)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Whether the person may record progress on the goal now.
async fn may_record(ports: &impl Ports, tenant: &Tenant, viewer: &Viewer, goal: &Goal) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let Some(cycle) = ports.cycles().find(scope, goal.cycle_id).await? else {
        return Ok(Err(CheckinRefusal::Unknown));
    };
    match goal.employee_id {
        Some(employee) => {
            let Some(participant) = manage_participants::current_one(ports, tenant, &cycle, employee).await? else {
                return Ok(Err(CheckinRefusal::Unknown));
            };
            if !policies::may_edit(viewer, &participant) {
                return Ok(Err(if policies::may_see(viewer, &participant) {
                    CheckinRefusal::NotTheirs
                } else {
                    CheckinRefusal::Unknown
                }));
            }
            if cycle.status != CycleStatus::InProgress {
                return Ok(Err(CheckinRefusal::NotRunning));
            }
            // A set changed after its approval waits again, without stopping the work on it.
            if participant.plan.version == 0 {
                return Ok(Err(CheckinRefusal::NotApproved));
            }
        }
        None => {
            if !viewer.manages {
                return Ok(Err(CheckinRefusal::NotTheirs));
            }
            if cycle.status != CycleStatus::InProgress {
                return Ok(Err(CheckinRefusal::NotRunning));
            }
        }
    }

    Ok(Ok(()))
}

/// What the values sent say of the goal's measures as they are now.
fn measured(goal: &Goal, sent: &[(u64, Decimal)]) -> Result<Vec<CheckinValue>, CheckinRefusal> {
    let mut seen = HashSet::new();
    let mut values = Vec::with_capacity(sent.len());
    for (measure_id, value) in sent {
        let Some(measure) = goal.measures.iter().find(|one| one.id == *measure_id) else {
            return Err(CheckinRefusal::BadValue);
        };
        if !seen.insert(*measure_id) || !policies::accepts(measure.direction, *value) {
            return Err(CheckinRefusal::BadValue);
        }
        values.push(CheckinValue {
            measure_id: measure.id,
            title: measure.title.clone(),
            unit: measure.unit.clone(),
            binary: measure.direction == Direction::Binary,
            value: value.raw(),
        });
    }

    Ok(values)
}

/// Records progress. The same form sent twice records once.
pub async fn record(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    viewer: &Viewer,
    goal_id: u64,
    recording: Recording,
) -> Done<u64> {
    let scope = TenantScope::of(tenant);
    let Some(goal) = ports.goals().find(scope, goal_id).await? else {
        return Ok(Err(CheckinRefusal::Unknown));
    };
    if let Err(refusal) = may_record(ports, tenant, viewer, &goal).await? {
        return Ok(Err(refusal));
    }
    if let Some(key) = &recording.client_key
        && let Some(made) = ports.checkins().by_client_key(scope, &user.sub, key).await?
    {
        return Ok(Ok(made));
    }
    let note = recording.note.trim().to_owned();
    if note.chars().count() > policies::MAX_NOTE {
        return Ok(Err(CheckinRefusal::LongNote));
    }
    let values = match measured(&goal, &recording.values) {
        Ok(values) => values,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if values.is_empty() && note.is_empty() {
        return Ok(Err(CheckinRefusal::Empty));
    }
    let evidence = match recording.evidence {
        Some(upload) => {
            let kind = match evidence_type(&upload) {
                Ok(kind) => kind,
                Err(refusal) => return Ok(Err(refusal)),
            };
            Some(Evidence {
                path: ports.vault().put(tenant, &upload.contents).await?,
                name: policies::download_name(&upload.name, kind),
                mime: kind.mime().to_owned(),
                sha256: digest(&upload.contents),
            })
        }
        None => None,
    };
    let path = evidence.as_ref().map(|file| file.path.clone());
    let today = tenancy::today();

    let done = db::transaction(async |_| {
        ports.cycles().lock(scope, goal.cycle_id).await?;
        if let Some(key) = &recording.client_key
            && let Some(made) = ports.checkins().by_client_key(scope, &user.sub, key).await?
        {
            return Ok(Ok((made, false)));
        }
        // Asked again now that the cycle is held: the stage, the approval or the goal may have
        // changed since, above all while a file was being kept.
        let Some(goal) = ports.goals().find(scope, goal_id).await? else {
            return Ok(Err(CheckinRefusal::Unknown));
        };
        if let Err(refusal) = may_record(ports, tenant, viewer, &goal).await? {
            return Ok(Err(refusal));
        }
        let values = match measured(&goal, &recording.values) {
            Ok(values) => values,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let id = ports
            .checkins()
            .add(
                scope,
                NewCheckin {
                    cycle_id: goal.cycle_id,
                    goal_id: goal.id,
                    author_sub: user.sub.clone(),
                    author_employee_id: viewer.employee_id,
                    checked_on: today,
                    note: note.clone(),
                    values: values.clone(),
                    evidence: evidence.clone(),
                    client_key: recording.client_key.clone(),
                },
            )
            .await?;
        for one in &values {
            ports.goals().record(scope, one.measure_id, one.number(), today).await?;
        }
        let subject = format!("performance_goal:{}", goal.id);
        let meta = json!({
            "checkin_id": id,
            "goal_id": goal.id,
            "cycle_id": goal.cycle_id,
            "employee_id": goal.employee_id,
        });
        let entry = AuditEntry {
            action: AuditAction::CheckinRecorded,
            subject: subject.clone(),
            meta: meta.clone(),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;
        ports
            .journal()
            .publish(tenant, Some(user), CHECKIN_RECORDED, &subject, meta)
            .await?;

        Ok::<_, laravel::Error>(Ok((id, true)))
    })
    .await;

    // Nothing points at the file when no row was written.
    if !matches!(done, Ok(Ok((_, true))))
        && let Some(path) = path
    {
        ports.vault().remove(&path).await?;
    }
    match done {
        Ok(written) => Ok(written.map(|(id, _)| id)),
        // The same form at the same moment.
        Err(error) if db::is_unique_violation(&error) => {
            let made = match &recording.client_key {
                Some(key) => ports.checkins().by_client_key(scope, &user.sub, key).await?,
                None => None,
            };
            made.map_or(Err(error), |id| Ok(Ok(id)))
        }
        Err(error) => Err(error),
    }
}

/// The evidence of a check-in, noted in the trail each time it is read: the person's, for whoever
/// may see their goals; a company's or department's, for whoever takes part in the cycle.
pub async fn evidence(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    viewer: &Viewer,
    checkin_id: u64,
) -> Done<(Evidence, Vec<u8>)> {
    let scope = TenantScope::of(tenant);
    let Some(checkin) = ports.checkins().find(scope, checkin_id).await? else {
        return Ok(Err(CheckinRefusal::Unknown));
    };
    let Some(goal) = ports.goals().find(scope, checkin.goal_id).await? else {
        return Ok(Err(CheckinRefusal::Unknown));
    };
    let Some(cycle) = ports.cycles().find(scope, goal.cycle_id).await? else {
        return Ok(Err(CheckinRefusal::Unknown));
    };
    let allowed = match goal.employee_id {
        Some(employee) => manage_participants::current_one(ports, tenant, &cycle, employee)
            .await?
            .is_some_and(|participant| policies::may_see(viewer, &participant)),
        None => match viewer.employee_id {
            _ if viewer.manages => true,
            Some(own) => ports.cycles().participant(scope, cycle.id, own).await?.is_some(),
            None => false,
        },
    };
    let Some(file) = checkin.evidence.filter(|_| allowed) else {
        return Ok(Err(CheckinRefusal::Unknown));
    };
    let contents = ports.vault().get(&file.path).await?;
    let entry = AuditEntry {
        action: AuditAction::EvidenceViewed,
        subject: format!("performance_goal:{}", goal.id),
        meta: json!({ "checkin_id": checkin_id, "goal_id": goal.id, "employee_id": goal.employee_id }),
    };
    ports.journal().audit(tenant, Some(user), entry).await?;

    Ok(Ok((file, contents)))
}
