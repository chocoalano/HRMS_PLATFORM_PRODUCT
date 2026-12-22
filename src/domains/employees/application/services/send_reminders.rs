//! Tells those who may act about what is coming: agreements and papers running out, and birthdays.
//! Each gets one email listing theirs, and each thing also waits in their bell.

use std::collections::{BTreeMap, HashSet};

use laravel::time::civil::Date;

use crate::domains::employees::application::ports::{Notices, Ports};
use crate::domains::employees::domain::repositories::{
    AccountDirectory, DocumentRepository, EmployeeRepository, EmploymentRepository, PermissionRepository,
    ReminderRepository,
};
use crate::domains::employees::domain::{
    AGREEMENT_STEPS, Account, ESCALATE_FROM, EmployeeCriteria, EmployeeStatus, EmploymentChange, EmploymentType,
    Reminder, ReminderLine, STEPS, step,
};
use crate::domains::organization::{People as _, Ports as _, manage_reporting, manager_on};
use crate::shared::auth::access::permission;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

const CONTRACT: &str = "contract";
const DOCUMENT: &str = "document";
const BIRTHDAY: &str = "birthday";

/// Something of an employee's with a day to be ready for.
struct Ending {
    kind: &'static str,
    subject_id: u64,
    employee_id: u64,
    what: &'static str,
    on: Date,
}

/// Sends what has come due since the last run to those who may change records, in the last week of
/// an agreement or a paper also to those who manage access, and an agreement's end to the manager
/// who may still sign in. Nothing is noted as sent while nobody who may act is there to tell. Says how
/// many things were told.
pub async fn run(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let due = due(ports, scope, tenancy::today()).await?;
    if due.is_empty() {
        return Ok(0);
    }
    let permissions = ports.permissions();
    let editors = permissions
        .holding_anywhere(tenant, permission::EMPLOYEES_UPDATE)
        .await?;
    let managers = permissions.holding(tenant, permission::PERMISSIONS_MANAGE).await?;
    let viewers = permissions.holding(tenant, permission::EMPLOYEES_VIEW).await?;
    let manages = |sub: &str| managers.iter().any(|manager| manager.sub == sub);

    // Who gets what: an editor what they may see, a manager of access what has grown urgent.
    let mut recipients: Vec<(&Account, Vec<usize>, bool)> = Vec::new();
    for (person, sees) in &editors {
        let mine = (0..due.len()).filter(|at| {
            let within = sees.as_ref().is_none_or(|sees| sees.contains(&due[*at].1.employee_id));

            within || (manages(&person.sub) && escalated(&due[*at].0))
        });
        recipients.push((person, mine.collect(), true));
    }
    for manager in &managers {
        if editors.iter().all(|(editor, _)| editor.sub != manager.sub) {
            let mine = (0..due.len()).filter(|at| escalated(&due[*at].0));
            let opens = viewers.iter().any(|viewer| viewer.sub == manager.sub);
            recipients.push((manager, mine.collect(), opens));
        }
    }

    let mut told = HashSet::new();
    for (person, mine, opens) in &recipients {
        // No way in to a record for one who could not open it.
        let mine: Vec<(usize, Option<String>)> = mine
            .iter()
            .map(|at| (*at, opens.then(|| format!("/employees/{}", due[*at].1.employee_id))))
            .collect();
        tell(ports, tenant, person, &due, &mine).await?;
        told.extend(mine.iter().map(|(at, _)| *at));
    }
    for (manager, theirs) in managers_of(ports, scope, &due, &told).await? {
        // One who has had it already is not written to twice.
        let mine: Vec<(usize, Option<String>)> = theirs
            .into_iter()
            .filter(|at| {
                !recipients
                    .iter()
                    .any(|(person, mine, _)| person.sub == manager.sub && mine.contains(at))
            })
            // Their team page, since the record itself may be closed to them.
            .map(|at| (at, Some("/team".to_owned())))
            .collect();
        tell(ports, tenant, &manager, &due, &mine).await?;
    }
    for at in &told {
        ports.reminders().mark_sent(scope, &due[*at].0).await?;
    }

    Ok(told.len())
}

/// One email with these lines, and each of them in the person's bell with its link. Nothing when
/// there are none.
async fn tell(
    ports: &impl Ports,
    tenant: &Tenant,
    person: &Account,
    due: &[(Reminder, ReminderLine)],
    mine: &[(usize, Option<String>)],
) -> laravel::Result<()> {
    if mine.is_empty() {
        return Ok(());
    }
    let lines: Vec<ReminderLine> = mine.iter().map(|(at, _)| due[*at].1.clone()).collect();
    ports.notices().reminder_digest(tenant, person, &lines).await?;
    for (at, link) in mine {
        let (reminder, line) = &due[*at];
        let key = format!(
            "{}:{}:{}:{}",
            reminder.kind, reminder.subject_id, reminder.due_on, reminder.step
        );
        ports
            .notices()
            .in_app(tenant, &person.sub, &key, &line.sentence, link.as_deref())
            .await?;
    }

    Ok(())
}

/// The agreements among `told`, by the account of the primary manager of each, for those who have
/// one and are still let in.
async fn managers_of(
    ports: &impl Ports,
    scope: TenantScope,
    due: &[(Reminder, ReminderLine)],
    told: &HashSet<usize>,
) -> laravel::Result<Vec<(Account, Vec<usize>)>> {
    let mut agreements: Vec<usize> = told.iter().copied().filter(|at| due[*at].0.kind == CONTRACT).collect();
    if agreements.is_empty() {
        return Ok(Vec::new());
    }
    agreements.sort_unstable();
    let organization = ports.organization();
    let lines = manage_reporting::lines(organization, scope).await?;
    let people = organization.people().all(scope).await?;
    let today = tenancy::today();

    let mut by_account: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    for at in agreements {
        let account = manager_on(&lines, due[at].1.employee_id, today)
            .and_then(|manager| people.iter().find(|person| person.id == manager && person.here()))
            .and_then(|manager| manager.user_id);
        if let Some(account) = account {
            by_account.entry(account).or_default().push(at);
        }
    }

    let mut managers = Vec::new();
    for (user_id, theirs) in by_account {
        if ports.accounts().may_be_told(scope, user_id).await?
            && let Some(account) = ports.accounts().find(user_id).await?
        {
            managers.push((account, theirs));
        }
    }

    Ok(managers)
}

fn escalated(reminder: &Reminder) -> bool {
    reminder.kind != BIRTHDAY && reminder.step <= ESCALATE_FROM
}

/// What is coming due and has not been told yet, the soonest first.
async fn due(ports: &impl Ports, scope: TenantScope, today: Date) -> laravel::Result<Vec<(Reminder, ReminderLine)>> {
    let mut endings = contracts(ports, scope).await?;
    endings.extend(documents(ports, scope).await?);
    endings.extend(birthdays(ports, scope, today).await?);
    endings.sort_by_key(|ending| ending.on);

    let mut due = Vec::new();
    for ending in endings {
        let days_left = i64::from((ending.on - today).get_days());
        let steps: &[i64] = if ending.kind == CONTRACT {
            &AGREEMENT_STEPS
        } else {
            &STEPS
        };
        let Some(step) = step(steps, days_left) else {
            continue;
        };
        let notice = Reminder {
            kind: ending.kind,
            subject_id: ending.subject_id,
            due_on: ending.on,
            step,
        };
        let Some(employee) = ports.employees().find(scope, ending.employee_id).await? else {
            continue;
        };
        // Before the first day there is no birthday at work and no agreement running out. A paper
        // of theirs does expire, and may be what keeps them from starting.
        let not_yet = employee.status == EmployeeStatus::Incoming && notice.kind != DOCUMENT;
        if employee.status.has_left() || not_yet || ports.reminders().was_sent(scope, &notice).await? {
            continue;
        }
        let who = format!("{} ({})", employee.full_name, employee.employee_number);
        let day = ending.on.strftime("%d-%m-%Y");
        let when = match days_left {
            0 => "hari ini".to_owned(),
            days => format!("{days} hari lagi"),
        };
        let what = ending.what;
        let line = ReminderLine {
            employee_id: employee.id,
            sentence: match ending.kind {
                BIRTHDAY => format!("{what} {who} pada {day}, {when}."),
                _ => format!("{what} {who} berakhir {day}, {when}."),
            },
        };
        due.push((notice, line));
    }

    Ok(due)
}

/// The next birthday of everyone still here whose birth date is known.
async fn birthdays(ports: &impl Ports, scope: TenantScope, today: Date) -> laravel::Result<Vec<Ending>> {
    let employees = ports.employees().matching(scope, &EmployeeCriteria::default()).await?;

    Ok(employees
        .into_iter()
        .filter(|employee| !employee.status.has_left())
        .filter_map(|employee| {
            let on = next_birthday(employee.birth_date?, today)?;

            Some(Ending {
                kind: BIRTHDAY,
                subject_id: employee.id,
                employee_id: employee.id,
                what: "Ulang tahun",
                on,
            })
        })
        .collect())
}

/// The first time the day of birth comes round from `today` on. Born on 29 February, it is the 28th
/// in other years.
fn next_birthday(born: Date, today: Date) -> Option<Date> {
    let in_year = |year| {
        Date::new(year, born.month(), born.day())
            .or_else(|_| Date::new(year, born.month(), born.day() - 1))
            .ok()
    };
    let this_year = in_year(today.year())?;

    if this_year >= today {
        Some(this_year)
    } else {
        in_year(today.year() + 1)
    }
}

/// The end of each agreement in force.
async fn contracts(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Ending>> {
    let mut by_employee: BTreeMap<u64, Vec<EmploymentChange>> = BTreeMap::new();
    for change in ports.employments().applied(scope).await? {
        by_employee.entry(change.employee_id).or_default().push(change);
    }

    Ok(by_employee
        .into_iter()
        .filter_map(|(employee_id, changes)| {
            let change = EmploymentChange::in_force(&changes)?;

            Some(Ending {
                kind: CONTRACT,
                subject_id: change.id,
                employee_id,
                what: match change.terms.employment_type {
                    EmploymentType::Probation => "Masa percobaan",
                    EmploymentType::Intern => "Masa magang",
                    _ => "Kontrak",
                },
                on: change.terms.contract_end?,
            })
        })
        .collect())
}

/// The last day of each kind of paper someone holds: a renewed one silences what it replaced.
async fn documents(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Ending>> {
    let mut latest = BTreeMap::new();
    for document in ports.documents().expiring(scope).await? {
        let Some(on) = document.details.expires_on else {
            continue;
        };
        let held = latest
            .entry((document.employee_id, document.details.kind))
            .or_insert((on, document.id));
        *held = (*held).max((on, document.id));
    }

    Ok(latest
        .into_iter()
        .map(|((employee_id, kind), (on, id))| Ending {
            kind: DOCUMENT,
            subject_id: id,
            employee_id,
            what: kind.label(),
            on,
        })
        .collect())
}
