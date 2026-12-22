//! Calibration: the committee of a cycle, the figures kept when reviews close, the potential a
//! manager gives before that, and each change the committee makes with its reason.
//!
//! A member sees and changes only the departments they were given, never their own result, and only
//! while the cycle is being calibrated. To anyone else there is nothing there.

use std::collections::HashMap;

use laravel::db;
use laravel::str;
use serde_json::json;

use super::manage_participants;
use super::manage_participants::people;
use super::score_reviews;
use crate::domains::organization::Person;
use crate::domains::performance::application::commands::{Adjusting, Appointing};
use crate::domains::performance::application::ports::{Journal, Ports, Team};
use crate::domains::performance::domain::repositories::{CycleRepository, ResultRepository};
use crate::domains::performance::domain::{
    AuditAction, AuditEntry, Calibration, CalibrationRefusal, CommitteeMember, Cycle, CycleStatus, Level,
    NewCalibration, NewResult, RESULT_CALIBRATED, ResultRecord, policies,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, CalibrationRefusal>>;

/// Where a committee member works.
pub(super) const CALIBRATION_LINK: &str = "/performance/calibration";

fn notice_key(cycle_id: u64, member: u64) -> String {
    format!("performance:committee:{cycle_id}:{member}")
}

async fn tell(
    ports: &impl Ports,
    tenant: &Tenant,
    cycle: &Cycle,
    member: u64,
    people: &HashMap<u64, Person>,
) -> laravel::Result<()> {
    let Some(account) = people
        .get(&member)
        .filter(|person| person.here())
        .and_then(|person| person.user_id)
    else {
        return Ok(());
    };
    let title = format!("Kalibrasi {} menunggu komite", cycle.details.name);
    let link = format!("{CALIBRATION_LINK}?cycle={}", cycle.id);
    // A key of its own each time: someone put back on the committee is told again.
    let key = format!("{}:{}", notice_key(cycle.id, member), str::uuid());
    ports.team().notify(tenant, account, &key, &title, Some(&link)).await
}

/// Tells the committee there is something to calibrate.
pub(super) async fn announce(ports: &impl Ports, tenant: &Tenant, cycle: &Cycle) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let people = people(ports, scope).await?;
    for member in ports.results().committee(scope, cycle.id).await? {
        tell(ports, tenant, cycle, member.employee_id, &people).await?;
    }

    Ok(())
}

/// Nothing waits for the committee any more.
pub(super) async fn settle(ports: &impl Ports, tenant: &Tenant, cycle: &Cycle) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    for member in ports.results().committee(scope, cycle.id).await? {
        ports
            .team()
            .settle_under(tenant, &notice_key(cycle.id, member.employee_id))
            .await?;
    }

    Ok(())
}

pub async fn committee(ports: &impl Ports, scope: TenantScope, cycle_id: u64) -> laravel::Result<Vec<CommitteeMember>> {
    ports.results().committee(scope, cycle_id).await
}

fn tidy(departments: Option<Vec<String>>) -> Result<Option<Vec<String>>, CalibrationRefusal> {
    let Some(named) = departments else {
        return Ok(None);
    };
    let mut named: Vec<String> = named
        .into_iter()
        .map(|one| one.trim().to_owned())
        .filter(|one| !one.is_empty())
        .collect();
    named.sort();
    named.dedup();
    if named.is_empty() {
        return Err(CalibrationRefusal::BadDepartments);
    }

    Ok(Some(named))
}

fn open_for_members(cycle: &Cycle) -> bool {
    !matches!(cycle.status, CycleStatus::Published | CycleStatus::Closed)
}

/// Puts someone on the committee, or changes what they cover. The same again changes nothing.
pub async fn appoint(ports: &impl Ports, tenant: &Tenant, actor: &User, cycle_id: u64, asked: Appointing) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let departments = match tidy(asked.departments) {
        Ok(departments) => departments,
        Err(refusal) => return Ok(Err(refusal)),
    };

    db::transaction(async |_| {
        ports.cycles().lock(scope, cycle_id).await?;
        let Some(cycle) = ports.cycles().find(scope, cycle_id).await? else {
            return Ok(Err(CalibrationRefusal::Unknown));
        };
        if !open_for_members(&cycle) {
            return Ok(Err(CalibrationRefusal::Frozen));
        }
        let people = people(ports, scope).await?;
        let account = people
            .get(&asked.employee_id)
            .filter(|person| person.here())
            .and_then(|person| person.user_id);
        let Some(account) = account else {
            return Ok(Err(CalibrationRefusal::BadMember));
        };
        let Some(member_sub) = ports.team().account_sub(account).await? else {
            return Ok(Err(CalibrationRefusal::BadMember));
        };
        let member = CommitteeMember {
            cycle_id,
            employee_id: asked.employee_id,
            member_sub,
            departments,
        };
        let members = ports.results().committee(scope, cycle_id).await?;
        if members.contains(&member) {
            return Ok(Ok(()));
        }
        ports.results().save_member(scope, &member).await?;
        let newcomer = !members.iter().any(|one| one.employee_id == member.employee_id);
        if newcomer && cycle.status == CycleStatus::Calibration {
            tell(ports, tenant, &cycle, member.employee_id, &people).await?;
        }
        let entry = AuditEntry {
            action: AuditAction::CommitteeAppointed,
            subject: format!("performance_cycle:{cycle_id}"),
            meta: json!({
                "cycle_id": cycle_id,
                "employee_id": member.employee_id,
                "departments": member.departments,
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

pub async fn dismiss(ports: &impl Ports, tenant: &Tenant, actor: &User, cycle_id: u64, employee_id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.cycles().lock(scope, cycle_id).await?;
        let Some(cycle) = ports.cycles().find(scope, cycle_id).await? else {
            return Ok(Err(CalibrationRefusal::Unknown));
        };
        if !open_for_members(&cycle) {
            return Ok(Err(CalibrationRefusal::Frozen));
        }
        let members = ports.results().committee(scope, cycle_id).await?;
        if !members.iter().any(|one| one.employee_id == employee_id) {
            return Ok(Err(CalibrationRefusal::Unknown));
        }
        ports.results().remove_member(scope, cycle_id, employee_id).await?;
        ports
            .team()
            .settle_under(tenant, &notice_key(cycle_id, employee_id))
            .await?;
        let entry = AuditEntry {
            action: AuditAction::CommitteeDismissed,
            subject: format!("performance_cycle:{cycle_id}"),
            meta: json!({ "cycle_id": cycle_id, "employee_id": employee_id }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Keeps every participant's figures as they stand, unless already kept. Call it once reviews have
/// closed, in a transaction holding the cycle.
pub(super) async fn snapshot(ports: &impl Ports, tenant: &Tenant, cycle: &Cycle) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    if !ports.results().results(scope, cycle.id).await?.is_empty() {
        return Ok(());
    }
    for (participant, score, sheet) in score_reviews::full(ports, tenant, cycle).await? {
        let new = NewResult {
            employee_id: participant.employee_id,
            department: participant.department,
            plan_version: participant.plan.version,
            kpi: score.kpi,
            competency: score.competency,
            raw: score.final_score,
            potential: participant.potential,
            sheet,
        };
        ports.results().add_result(scope, cycle.id, new).await?;
    }

    Ok(())
}

/// The same on its own, for a cycle whose reviews closed before figures were kept.
pub async fn ensure(ports: &impl Ports, tenant: &Tenant, cycle: &Cycle) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    if !cycle.status.reviews_closed() || !ports.results().results(scope, cycle.id).await?.is_empty() {
        return Ok(());
    }

    db::transaction(async |_| {
        ports.cycles().lock(scope, cycle.id).await?;

        Box::pin(snapshot(ports, tenant, cycle)).await
    })
    .await
}

/// The member's place on a cycle's committee. It takes both the record and the account appointed.
async fn membership(
    ports: &impl Ports,
    scope: TenantScope,
    cycle_id: u64,
    user: &User,
    me: u64,
) -> laravel::Result<Option<CommitteeMember>> {
    Ok(ports
        .results()
        .committee(scope, cycle_id)
        .await?
        .into_iter()
        .find(|one| one.employee_id == me && one.member_sub == user.sub))
}

/// The cycles being calibrated on whose committee this person sits, the newest first.
pub async fn cycles_for(ports: &impl Ports, scope: TenantScope, user: &User, me: u64) -> laravel::Result<Vec<Cycle>> {
    let mine: Vec<u64> = ports
        .results()
        .committees_of(scope, me)
        .await?
        .into_iter()
        .filter(|one| one.member_sub == user.sub)
        .map(|one| one.cycle_id)
        .collect();

    Ok(ports
        .cycles()
        .list(scope)
        .await?
        .into_iter()
        .filter(|cycle| cycle.status == CycleStatus::Calibration && mine.contains(&cycle.id))
        .collect())
}

/// What one member calibrates.
pub struct Board {
    pub cycle: Cycle,
    /// `None` is every department.
    pub departments: Option<Vec<String>>,
    pub rows: Vec<ResultRecord>,
}

/// The cycle and the member, when this person may calibrate it now.
async fn seated(
    ports: &impl Ports,
    scope: TenantScope,
    cycle_id: u64,
    user: &User,
    me: u64,
) -> laravel::Result<Option<(Cycle, CommitteeMember)>> {
    let Some(cycle) = ports
        .cycles()
        .find(scope, cycle_id)
        .await?
        .filter(|cycle| cycle.status == CycleStatus::Calibration)
    else {
        return Ok(None);
    };

    Ok(membership(ports, scope, cycle_id, user, me)
        .await?
        .map(|member| (cycle, member)))
}

/// Whether the member may look at and change this result.
fn theirs(member: &CommitteeMember, me: u64, result: &ResultRecord) -> bool {
    result.employee_id != me && policies::covers(member, result.department.as_deref())
}

pub async fn board(ports: &impl Ports, tenant: &Tenant, user: &User, me: u64, cycle_id: u64) -> Done<Board> {
    let scope = TenantScope::of(tenant);
    let Some((cycle, member)) = seated(ports, scope, cycle_id, user, me).await? else {
        return Ok(Err(CalibrationRefusal::Unknown));
    };
    ensure(ports, tenant, &cycle).await?;
    let rows = ports
        .results()
        .results(scope, cycle_id)
        .await?
        .into_iter()
        .filter(|one| theirs(&member, me, one))
        .collect();

    Ok(Ok(Board {
        cycle,
        departments: member.departments,
        rows,
    }))
}

/// One person of the member's departments with the changes made so far. Each look is audited.
pub async fn detail(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    me: u64,
    cycle_id: u64,
    employee_id: u64,
) -> Done<(ResultRecord, Vec<Calibration>)> {
    let scope = TenantScope::of(tenant);
    let Some((cycle, member)) = seated(ports, scope, cycle_id, user, me).await? else {
        return Ok(Err(CalibrationRefusal::Unknown));
    };
    ensure(ports, tenant, &cycle).await?;
    let Some(result) = ports
        .results()
        .result(scope, cycle_id, employee_id)
        .await?
        .filter(|result| theirs(&member, me, result))
    else {
        return Ok(Err(CalibrationRefusal::Unknown));
    };
    let history = ports.results().calibrations(scope, cycle_id, employee_id).await?;
    let entry = AuditEntry {
        action: AuditAction::CalibrationViewed,
        subject: format!("employee:{employee_id}"),
        meta: json!({ "cycle_id": cycle_id }),
    };
    ports.journal().audit(tenant, Some(user), entry).await?;

    Ok(Ok((result, history)))
}

/// Sets what the committee decides of one person, with why. What was computed stays as it was;
/// the same figures again change nothing.
pub async fn calibrate(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    me: u64,
    cycle_id: u64,
    asked: Adjusting,
) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        // Calibrating and publishing take turns: nothing changes once results are out.
        ports.cycles().lock(scope, cycle_id).await?;
        let Some((cycle, member)) = seated(ports, scope, cycle_id, user, me).await? else {
            return Ok(Err(CalibrationRefusal::Unknown));
        };
        Box::pin(snapshot(ports, tenant, &cycle)).await?;
        let Some(result) = ports
            .results()
            .result(scope, cycle_id, asked.employee_id)
            .await?
            .filter(|result| theirs(&member, me, result))
        else {
            return Ok(Err(CalibrationRefusal::Unknown));
        };
        if let Err(refusal) = policies::validate_calibration(asked.score, &asked.reason) {
            return Ok(Err(refusal));
        }
        if result.calibrated_score == asked.score && result.calibrated_potential == asked.potential {
            return Ok(Ok(()));
        }
        if result.revision != asked.revision {
            return Ok(Err(CalibrationRefusal::Stale));
        }
        ports
            .results()
            .calibrate(scope, result.id, asked.score, asked.potential, result.revision + 1)
            .await?;
        let change = NewCalibration {
            employee_id: result.employee_id,
            by_employee_id: me,
            by_sub: user.sub.clone(),
            score_before: result.final_score(),
            score_after: asked.score.or(result.raw),
            potential_before: result.final_potential(),
            potential_after: asked.potential.or(result.potential),
            reason: asked.reason.trim().to_owned(),
            made_on: tenancy::today(),
        };
        ports.results().add_calibration(scope, cycle_id, change).await?;
        let subject = format!("performance_cycle:{cycle_id}");
        let meta = json!({ "cycle_id": cycle_id, "employee_id": result.employee_id });
        let entry = AuditEntry {
            action: AuditAction::ResultCalibrated,
            subject: subject.clone(),
            meta: meta.clone(),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;
        ports
            .journal()
            .publish(tenant, Some(user), RESULT_CALIBRATED, &subject, meta)
            .await?;

        Ok(Ok(()))
    })
    .await
}

/// A manager's view of a report's potential, given while reviews are open. After that only the
/// committee changes it, so that the manager learns nothing of calibration from this.
pub async fn rate_potential(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    me: u64,
    cycle_id: u64,
    employee_id: u64,
    potential: Option<Level>,
) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.cycles().lock(scope, cycle_id).await?;
        let Some(cycle) = ports.cycles().find(scope, cycle_id).await? else {
            return Ok(Err(CalibrationRefusal::Unknown));
        };
        let participant = manage_participants::current_one(ports, tenant, &cycle, employee_id).await?;
        let Some(participant) = participant.filter(|one| one.manager_employee_id == Some(me) && employee_id != me)
        else {
            return Ok(Err(CalibrationRefusal::Unknown));
        };
        if cycle.status != CycleStatus::Review {
            return Ok(Err(CalibrationRefusal::PotentialClosed));
        }
        if participant.potential == potential && participant.potential_by_sub.as_deref() == Some(user.sub.as_str()) {
            return Ok(Ok(()));
        }
        ports
            .cycles()
            .set_potential(scope, participant.id, potential, &user.sub)
            .await?;
        let entry = AuditEntry {
            action: AuditAction::PotentialRated,
            subject: format!("performance_cycle:{cycle_id}"),
            meta: json!({ "cycle_id": cycle_id, "employee_id": employee_id }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;

        Ok(Ok(()))
    })
    .await
}
