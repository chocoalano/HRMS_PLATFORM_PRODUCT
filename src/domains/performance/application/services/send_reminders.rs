//! The reminders of a cycle, on its cadence: to send goals, to answer those sent and the peers
//! asked for, to record progress, and to send reviews; and, outside any cycle, those of the action
//! items of 1-on-1 meetings. Each period is said once, and nothing is chased for someone who left,
//! has not started or may not sign in.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use laravel::db;
use laravel::time::civil::Date;

use super::manage_action_items::notice_key;
use super::manage_meetings::link;
use super::manage_participants;
use super::manage_participants::{OWN_LINK, TEAM_LINK};
use super::manage_peers::PEERS_LINK;
use super::run_reviews::REVIEWS_LINK;
use crate::domains::organization::Person;
use crate::domains::performance::application::ports::{Ports, Team};
use crate::domains::performance::domain::repositories::{
    CheckinRepository, CycleRepository, GoalRepository, MeetingRepository, ReviewRepository,
};
use crate::domains::performance::domain::{Cycle, CycleStatus, Participant, PlanStatus, ProposalStatus, policies};
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

/// Someone who can be told something: working here, started, and able to sign in.
fn reachable(people: &HashMap<u64, Person>, employee_id: u64) -> Option<(&Person, u64)> {
    people
        .get(&employee_id)
        .filter(|person| person.here() && !person.suspended)
        .and_then(|person| person.user_id.map(|account| (person, account)))
}

/// What is to be said about one participant today, if anything.
struct Reminder {
    account: u64,
    key: String,
    title: String,
    link: String,
}

async fn of_participant(
    ports: &impl Ports,
    scope: TenantScope,
    cycle: &Cycle,
    participant: &Participant,
    people: &HashMap<u64, Person>,
    today: Date,
) -> laravel::Result<Option<Reminder>> {
    // Whoever is gone or has not started is asked for nothing, and nothing is asked about them.
    let Some(person) = people.get(&participant.employee_id).filter(|person| person.here()) else {
        return Ok(None);
    };
    let cadence = cycle.details.cadence;
    let (cycle_id, employee_id, name) = (cycle.id, participant.employee_id, &cycle.details.name);
    let own_link = format!("{OWN_LINK}?cycle={cycle_id}");
    let opened = cycle.opened_on.unwrap_or(today);

    match participant.plan.status {
        PlanStatus::Draft | PlanStatus::Returned => {
            let since = participant.plan.decided_on.unwrap_or(opened).max(opened);
            let period = policies::reminder_period(cadence, since, today);

            Ok(reachable(people, employee_id)
                .filter(|_| period > 0)
                .map(|(_, account)| Reminder {
                    account,
                    key: format!("performance:plan:{cycle_id}:{employee_id}:{since}:{period}"),
                    title: format!("Target Anda di {name} belum diajukan"),
                    link: own_link,
                }))
        }
        PlanStatus::Submitted => {
            let since = participant.plan.submitted_on.unwrap_or(opened);
            let period = policies::reminder_period(cadence, since, today);
            let manager = participant.manager_employee_id.and_then(|id| reachable(people, id));

            Ok(manager.filter(|_| period > 0).map(|(manager, account)| Reminder {
                account,
                key: format!(
                    "performance:decide:{cycle_id}:{employee_id}:{}:{since}:{period}",
                    manager.id
                ),
                title: format!("Target {} masih menunggu persetujuan Anda", person.name),
                link: format!("{TEAM_LINK}?cycle={cycle_id}&employee={employee_id}"),
            }))
        }
        PlanStatus::Approved if cycle.status == CycleStatus::InProgress => {
            let goals = ports.goals().of_employee(scope, cycle_id, employee_id).await?;
            let ids: Vec<u64> = goals.iter().map(|goal| goal.id).collect();
            let started = cycle.started_on.unwrap_or(today);
            let last = ports
                .checkins()
                .of_goals(scope, &ids)
                .await?
                .iter()
                .map(|one| one.checked_on)
                .max()
                .unwrap_or(started)
                .max(started);
            let period = policies::reminder_period(cadence, last, today);

            Ok(reachable(people, employee_id)
                .filter(|_| period > 0 && !ids.is_empty())
                .map(|(_, account)| Reminder {
                    account,
                    key: format!("performance:checkin:{cycle_id}:{employee_id}:{last}:{period}"),
                    title: format!("Waktunya check-in target di {name}"),
                    link: own_link,
                }))
        }
        PlanStatus::Approved => Ok(None),
    }
}

/// Those still owing a review, each told once a period how many they owe. Nobody is named, neither
/// whom the reviews are about.
async fn of_reviewers(
    ports: &impl Ports,
    scope: TenantScope,
    cycle: &Cycle,
    people: &HashMap<u64, Person>,
    today: Date,
) -> laravel::Result<Vec<Reminder>> {
    let opened = cycle.review_opened_on.unwrap_or(today);
    let period = policies::reminder_period(cycle.details.cadence, opened, today);
    if period == 0 {
        return Ok(Vec::new());
    }
    let mut owed: BTreeMap<u64, usize> = BTreeMap::new();
    for one in ports.reviews().assignments(scope, cycle.id).await? {
        if !one.submitted && people.get(&one.subject_employee_id).is_some_and(Person::here) {
            *owed.entry(one.reviewer_employee_id).or_default() += 1;
        }
    }

    Ok(owed
        .into_iter()
        .filter_map(|(reviewer, count)| {
            reachable(people, reviewer).map(|(_, account)| Reminder {
                account,
                key: format!("performance:review:{}:{reviewer}:{period}", cycle.id),
                title: format!(
                    "Anda punya {count} penilaian kinerja yang belum dikirim di {}",
                    cycle.details.name
                ),
                link: format!("{REVIEWS_LINK}?cycle={}", cycle.id),
            })
        })
        .collect())
}

/// Managers with peers still to be answered.
async fn of_proposals(
    ports: &impl Ports,
    scope: TenantScope,
    cycle: &Cycle,
    participants: &[Participant],
    people: &HashMap<u64, Person>,
    today: Date,
) -> laravel::Result<Vec<Reminder>> {
    let period = policies::reminder_period(cycle.details.cadence, cycle.opened_on.unwrap_or(today), today);
    if period == 0 {
        return Ok(Vec::new());
    }
    let waiting: HashSet<u64> = ports
        .reviews()
        .proposals(scope, cycle.id)
        .await?
        .into_iter()
        .filter(|one| one.status == ProposalStatus::Proposed)
        .map(|one| one.subject_employee_id)
        .collect();
    let managers: BTreeSet<u64> = participants
        .iter()
        .filter(|one| waiting.contains(&one.employee_id))
        .filter_map(|one| one.manager_employee_id)
        .collect();

    Ok(managers
        .into_iter()
        .filter_map(|manager| {
            reachable(people, manager).map(|(_, account)| Reminder {
                account,
                key: format!("performance:peer_reminder:{}:{manager}:{period}", cycle.id),
                title: format!("Usulan rekan penilai di {} menunggu tanggapan Anda", cycle.details.name),
                link: format!("{PEERS_LINK}?cycle={}", cycle.id),
            })
        })
        .collect())
}

/// Owners of action items due tomorrow or today, and each week they stay open past it. An item stands
/// until it is done or cancelled itself, whatever became of its meeting. The title carries the day
/// only, nothing of what is to be done.
async fn of_action_items(
    ports: &impl Ports,
    scope: TenantScope,
    people: &HashMap<u64, Person>,
    today: Date,
) -> laravel::Result<Vec<Reminder>> {
    let mut due = Vec::new();
    for item in ports.meetings().all_action_items(scope, true).await? {
        let Some(period) = policies::action_reminder(item.due_on, today) else {
            continue;
        };
        let Some((_, account)) = reachable(people, item.owner_employee_id) else {
            continue;
        };
        let day = policies::spoken_day(item.due_on);
        let title = if today > item.due_on {
            format!("Action item 1-on-1 Anda sudah lewat tenggat {day}")
        } else {
            format!("Action item 1-on-1 Anda jatuh tempo {day}")
        };
        due.push(Reminder {
            account,
            key: notice_key(&item, &period.to_string()),
            title,
            link: link(item.meeting_id),
        });
    }

    Ok(due)
}

async fn tell(ports: &impl Ports, tenant: &Tenant, reminder: &Reminder) -> laravel::Result<()> {
    db::transaction(async |_| {
        ports
            .team()
            .notify(
                tenant,
                reminder.account,
                &reminder.key,
                &reminder.title,
                Some(&reminder.link),
            )
            .await
    })
    .await
}

/// Reminds what the tenant's action items and running cycles are waiting for, and returns how many
/// notices were due. Managers are brought up to date first.
pub async fn remind(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<u64> {
    let scope = TenantScope::of(tenant);
    let today = tenancy::today();
    let running: Vec<Cycle> = ports
        .cycles()
        .list(scope)
        .await?
        .into_iter()
        .filter(|cycle| cycle.status.takes_goals() || cycle.status.takes_reviews())
        .collect();
    let people = manage_participants::people(ports, scope).await?;
    let mut said = 0;
    for reminder in &of_action_items(ports, scope, &people, today).await? {
        tell(ports, tenant, reminder).await?;
        said += 1;
    }
    for cycle in running {
        let participants = manage_participants::current(ports, tenant, &cycle).await?;
        let mut due = if cycle.status.takes_reviews() {
            of_reviewers(ports, scope, &cycle, &people, today).await?
        } else {
            of_proposals(ports, scope, &cycle, &participants, &people, today).await?
        };
        if cycle.status.takes_goals() {
            for participant in &participants {
                due.extend(of_participant(ports, scope, &cycle, participant, &people, today).await?);
            }
        }
        for reminder in &due {
            tell(ports, tenant, reminder).await?;
            said += 1;
        }
    }

    Ok(said)
}
