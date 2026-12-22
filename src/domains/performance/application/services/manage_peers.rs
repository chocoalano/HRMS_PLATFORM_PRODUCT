//! The peers a person asks to be reviewed by, and their manager's answers. The list is fixed the
//! moment reviews open: nothing here changes it after.

use std::collections::HashMap;

use laravel::db;
use laravel::str;
use serde_json::json;

use super::manage_participants;
use super::manage_participants::people;
use crate::domains::organization::{Person, ReportingLine, manage_reporting, manager_on};
use crate::domains::performance::application::ports::{Journal, Ports, Team};
use crate::domains::performance::domain::repositories::{CycleRepository, ReviewRepository};
use crate::domains::performance::domain::{
    AuditAction, AuditEntry, Cycle, PEER_DECIDED, PEERS_PROPOSED, Participant, PeerProposal, ProposalRefusal,
    ProposalStatus, Viewer, policies,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, ProposalRefusal>>;

/// Where proposals are made and answered.
pub(super) const PEERS_LINK: &str = "/performance/peer-proposals";

/// Those whose manager today is this person.
pub(super) fn reports_of<'a>(
    lines: &[ReportingLine],
    people: &'a HashMap<u64, Person>,
    manager_id: u64,
) -> Vec<&'a Person> {
    let today = tenancy::today();
    let mut reports: Vec<&Person> = people
        .values()
        .filter(|person| manager_on(lines, person.id, today) == Some(manager_id))
        .collect();
    reports.sort_by_key(|person| person.id);

    reports
}

/// Whether peers may still be asked for and answered.
pub fn open_for_peers(cycle: &Cycle) -> bool {
    cycle.status.takes_goals() && cycle.details.settings.relation_weights.peer > 0
}

/// One person's proposals, and whom they may still ask for.
pub struct Mine {
    pub proposals: Vec<PeerProposal>,
    pub candidates: Vec<Person>,
}

/// The person's proposals in a cycle they take part in, or `None` when they do not.
pub async fn mine(ports: &impl Ports, tenant: &Tenant, cycle: &Cycle, me: u64) -> laravel::Result<Option<Mine>> {
    let scope = TenantScope::of(tenant);
    let Some(participant) = manage_participants::current_one(ports, tenant, cycle, me).await? else {
        return Ok(None);
    };
    let proposals: Vec<PeerProposal> = ports
        .reviews()
        .proposals(scope, cycle.id)
        .await?
        .into_iter()
        .filter(|one| one.subject_employee_id == me)
        .collect();
    let mut candidates = Vec::new();
    if open_for_peers(cycle) {
        let people = people(ports, scope).await?;
        let lines = manage_reporting::lines(ports.organization(), scope).await?;
        let reports: Vec<u64> = reports_of(&lines, &people, me).iter().map(|one| one.id).collect();
        candidates = people
            .values()
            .filter(|person| policies::may_be_peer(person, me, participant.manager_employee_id, &reports))
            .filter(|person| !proposals.iter().any(|one| one.peer_employee_id == person.id))
            .cloned()
            .collect();
        candidates.sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));
    }

    Ok(Some(Mine { proposals, candidates }))
}

/// The proposals this person may answer, each with their participant: those of the people who answer
/// to them, or of everyone for whoever keeps performance. Never their own.
pub async fn team(
    ports: &impl Ports,
    tenant: &Tenant,
    cycle: &Cycle,
    viewer: &Viewer,
) -> laravel::Result<Vec<(Participant, Vec<PeerProposal>)>> {
    let scope = TenantScope::of(tenant);
    let participants = manage_participants::current(ports, tenant, cycle).await?;
    let proposals = ports.reviews().proposals(scope, cycle.id).await?;

    Ok(participants
        .into_iter()
        .filter(|one| viewer.employee_id != Some(one.employee_id))
        .filter(|one| viewer.manages || (viewer.employee_id.is_some() && one.manager_employee_id == viewer.employee_id))
        .filter_map(|participant| {
            let theirs: Vec<PeerProposal> = proposals
                .iter()
                .filter(|one| one.subject_employee_id == participant.employee_id)
                .cloned()
                .collect();
            (!theirs.is_empty()).then_some((participant, theirs))
        })
        .collect())
}

/// Asks for these peers, leaving those already asked for, and says how many were added.
pub async fn propose(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    viewer: &Viewer,
    cycle_id: u64,
    peer_ids: Vec<u64>,
) -> Done<usize> {
    let scope = TenantScope::of(tenant);
    let Some(me) = viewer.employee_id else {
        return Ok(Err(ProposalRefusal::Unknown));
    };

    db::transaction(async |_| {
        ports.cycles().lock(scope, cycle_id).await?;
        let Some(cycle) = ports.cycles().find(scope, cycle_id).await? else {
            return Ok(Err(ProposalRefusal::Unknown));
        };
        let Some(participant) = manage_participants::current_one(ports, tenant, &cycle, me).await? else {
            return Ok(Err(ProposalRefusal::Unknown));
        };
        if !cycle.status.takes_goals() {
            return Ok(Err(ProposalRefusal::Closed));
        }
        if cycle.details.settings.relation_weights.peer == 0 {
            return Ok(Err(ProposalRefusal::NotUsed));
        }
        let people = people(ports, scope).await?;
        let lines = manage_reporting::lines(ports.organization(), scope).await?;
        let reports: Vec<u64> = reports_of(&lines, &people, me).iter().map(|one| one.id).collect();
        let held: Vec<PeerProposal> = ports
            .reviews()
            .proposals(scope, cycle_id)
            .await?
            .into_iter()
            .filter(|one| one.subject_employee_id == me)
            .collect();
        let mut new: Vec<u64> = peer_ids
            .into_iter()
            .filter(|id| !held.iter().any(|one| one.peer_employee_id == *id))
            .collect();
        new.sort_unstable();
        new.dedup();
        let eligible = new.iter().all(|id| {
            people
                .get(id)
                .is_some_and(|peer| policies::may_be_peer(peer, me, participant.manager_employee_id, &reports))
        });
        if !eligible {
            return Ok(Err(ProposalRefusal::NotEligible));
        }
        let counted = held.iter().filter(|one| one.status != ProposalStatus::Rejected).count();
        if counted + new.len() > policies::MAX_PEERS {
            return Ok(Err(ProposalRefusal::TooMany));
        }
        if new.is_empty() {
            return Ok(Ok(0));
        }
        for peer in &new {
            ports.reviews().add_proposal(scope, cycle_id, me, *peer).await?;
        }
        let subject = format!("performance_cycle:{cycle_id}");
        let meta = json!({ "cycle_id": cycle_id, "employee_id": me, "peers": new });
        let entry = AuditEntry {
            action: AuditAction::PeersProposed,
            subject: subject.clone(),
            meta,
        };
        ports.journal().audit(tenant, Some(user), entry).await?;
        ports
            .journal()
            .publish(
                tenant,
                Some(user),
                PEERS_PROPOSED,
                &subject,
                json!({ "cycle_id": cycle_id, "employee_id": me }),
            )
            .await?;
        if let Some(account) = participant
            .manager_employee_id
            .and_then(|id| people.get(&id))
            .and_then(|manager| manager.user_id)
        {
            let name = people.get(&me).map(|one| one.name.as_str()).unwrap_or_default();
            // A list proposed again, however long it is, is new to the manager.
            let asked = format!("performance:peers:{cycle_id}:{me}");
            let title = format!("{name} mengusulkan rekan penilai. Tinjau usulannya.");
            let link = format!("{PEERS_LINK}?cycle={cycle_id}");
            ports.team().settle_under(tenant, &asked).await?;
            let key = format!("{asked}:{}", str::uuid());
            ports.team().notify(tenant, account, &key, &title, Some(&link)).await?;
        }

        Ok::<_, laravel::Error>(Ok(new.len()))
    })
    .await
}

/// Takes back what was asked of the manager about this person's peers, when they stop being theirs.
pub(super) async fn let_go(ports: &impl Ports, tenant: &Tenant, participant: &Participant) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let (cycle, employee) = (participant.cycle_id, participant.employee_id);
    ports
        .team()
        .settle_under(tenant, &format!("performance:peers:{cycle}:{employee}"))
        .await?;
    let Some(manager) = participant.manager_employee_id else {
        return Ok(());
    };
    // Their reminder is one for everyone they have to answer, so it stays while anyone else waits.
    let others: Vec<u64> = ports
        .cycles()
        .participants(scope, cycle)
        .await?
        .into_iter()
        .filter(|one| one.manager_employee_id == Some(manager) && one.employee_id != employee)
        .map(|one| one.employee_id)
        .collect();
    let waiting = ports
        .reviews()
        .proposals(scope, cycle)
        .await?
        .iter()
        .any(|one| one.status == ProposalStatus::Proposed && others.contains(&one.subject_employee_id));
    if !waiting {
        ports
            .team()
            .settle_under(tenant, &format!("performance:peer_reminder:{cycle}:{manager}"))
            .await?;
    }

    Ok(())
}

/// The manager, or whoever keeps performance, takes a proposal or turns it down; never the person it
/// is for. To anyone else there is nothing there.
pub async fn decide(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    viewer: &Viewer,
    proposal_id: u64,
    approved: bool,
) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        let Some(found) = ports.reviews().proposal(scope, proposal_id).await? else {
            return Ok(Err(ProposalRefusal::Unknown));
        };
        ports.cycles().lock(scope, found.cycle_id).await?;
        let (Some(proposal), Some(cycle)) = (
            ports.reviews().proposal(scope, proposal_id).await?,
            ports.cycles().find(scope, found.cycle_id).await?,
        ) else {
            return Ok(Err(ProposalRefusal::Unknown));
        };
        let Some(participant) =
            manage_participants::current_one(ports, tenant, &cycle, proposal.subject_employee_id).await?
        else {
            return Ok(Err(ProposalRefusal::Unknown));
        };
        if viewer.employee_id == Some(participant.employee_id) {
            return Ok(Err(ProposalRefusal::OwnRequest));
        }
        let manages_them = viewer.employee_id.is_some() && viewer.employee_id == participant.manager_employee_id;
        if !viewer.manages && !manages_them {
            return Ok(Err(ProposalRefusal::Unknown));
        }
        if !cycle.status.takes_goals() {
            return Ok(Err(ProposalRefusal::Closed));
        }
        let status = if approved {
            ProposalStatus::Approved
        } else {
            ProposalStatus::Rejected
        };
        if proposal.status == status {
            return Ok(Ok(()));
        }
        // One turned down has left the count, so taking it back after all must fit again.
        if approved && proposal.status == ProposalStatus::Rejected {
            let counted = ports
                .reviews()
                .proposals(scope, cycle.id)
                .await?
                .iter()
                .filter(|one| one.subject_employee_id == participant.employee_id)
                .filter(|one| one.status != ProposalStatus::Rejected)
                .count();
            if counted >= policies::MAX_PEERS {
                return Ok(Err(ProposalRefusal::TooMany));
            }
        }
        let people = people(ports, scope).await?;
        if approved {
            let lines = manage_reporting::lines(ports.organization(), scope).await?;
            let reports: Vec<u64> = reports_of(&lines, &people, participant.employee_id)
                .iter()
                .map(|one| one.id)
                .collect();
            let still = people.get(&proposal.peer_employee_id).is_some_and(|peer| {
                policies::may_be_peer(peer, participant.employee_id, participant.manager_employee_id, &reports)
            });
            if !still {
                return Ok(Err(ProposalRefusal::NotEligible));
            }
        }
        ports
            .reviews()
            .set_proposal(scope, proposal.id, status, &user.sub)
            .await?;
        let subject = format!("performance_cycle:{}", cycle.id);
        let meta = json!({
            "cycle_id": cycle.id,
            "employee_id": participant.employee_id,
            "peer_employee_id": proposal.peer_employee_id,
        });
        let entry = AuditEntry {
            action: if approved {
                AuditAction::PeerApproved
            } else {
                AuditAction::PeerRejected
            },
            subject: subject.clone(),
            meta,
        };
        ports.journal().audit(tenant, Some(user), entry).await?;
        ports
            .journal()
            .publish(
                tenant,
                Some(user),
                PEER_DECIDED,
                &subject,
                json!({ "cycle_id": cycle.id, "employee_id": participant.employee_id, "approved": approved }),
            )
            .await?;
        if let Some(account) = people.get(&participant.employee_id).and_then(|one| one.user_id) {
            let answered = format!("performance:peer_decided:{}", proposal.id);
            let title = format!("Usulan rekan penilai Anda di {} sudah ditanggapi", cycle.details.name);
            let link = format!("{PEERS_LINK}?cycle={}", cycle.id);
            ports.team().settle_under(tenant, &answered).await?;
            // An answer changed back is a new answer.
            let key = format!("{answered}:{}", str::uuid());
            ports.team().notify(tenant, account, &key, &title, Some(&link)).await?;
        }

        Ok::<_, laravel::Error>(Ok(()))
    })
    .await
}

/// The person takes back a proposal of their own while the list is still open.
pub async fn withdraw(ports: &impl Ports, tenant: &Tenant, user: &User, viewer: &Viewer, proposal_id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        let Some(found) = ports.reviews().proposal(scope, proposal_id).await? else {
            return Ok(Err(ProposalRefusal::Unknown));
        };
        if viewer.employee_id != Some(found.subject_employee_id) {
            return Ok(Err(ProposalRefusal::Unknown));
        }
        ports.cycles().lock(scope, found.cycle_id).await?;
        let Some(cycle) = ports.cycles().find(scope, found.cycle_id).await? else {
            return Ok(Err(ProposalRefusal::Unknown));
        };
        if !cycle.status.takes_goals() {
            return Ok(Err(ProposalRefusal::Closed));
        }
        ports.reviews().remove_proposal(scope, proposal_id).await?;
        let entry = AuditEntry {
            action: AuditAction::PeerWithdrawn,
            subject: format!("performance_cycle:{}", cycle.id),
            meta: json!({
                "cycle_id": cycle.id,
                "employee_id": found.subject_employee_id,
                "peer_employee_id": found.peer_employee_id,
            }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;

        Ok(Ok(()))
    })
    .await
}
